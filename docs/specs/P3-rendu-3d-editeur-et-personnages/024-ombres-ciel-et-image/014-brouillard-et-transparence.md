# Ombres, ciel et image — 3.46 à 3.57 Le brouillard et la transparence (partie 6/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Modules `fog_volume` (crate `t3dd_fog_volume`) et `transparency` (crate `t3dd_transparency`). Sources
propres : spec `001` §4.7, §4.8 ; étude `005-…-brouillard-et-transparence.md` ; étude de `015`
(`007-…` §2.11, §2.13) ; Hillaire, Frostbite 2015 ([S44], titre seulement) ; Enshrouded, GPC 2025
([S19]) ; *RDR2* ([W3], [W4]) ; McGuire et Bavoil, « Weighted Blended Order-Independent Transparency »,
JCGT 2013 (cité par `015` §2.11) ; Apple, « Implementing order-independent transparency with image
blocks » ([S37]).

### 3.46 Ce que le brouillard et la transparence font mieux

| Unreal fait (`001` §4.7, §4.8) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| brouillard de hauteur en passe plein écran sur les opaques ; chaque translucide calcule le sien **par sommet** par défaut | un seul voile, lu par pixel par tous | plus de brouillard par sommet sur le verre | `B-oci-8`, mire `glass-in-fog` |
| volume de froxels de 240 × 135 × 128 à 8 px, recalculé en entier à chaque image, 3 à 5 volumes d'environ 33 Mo chacun (`001` §7) | 160 × 90 × 64 au niveau `haut`, gel après convergence, colonnes sales seules | environ 7,4 Mo par volume au lieu de 33 (calcul, étude `005` §3.2) ; zéro calcul à l'arrêt | `B-oci-8`, `B-oci-1` |
| historique de poids 0,9, bruit qui change ; Epic reconnaît que la reprojection du brouillard « cause des erreurs visibles » ([S20]) | à l'arrêt, plus de reprojection : le volume se fige ; en mouvement, boîte min et max | aucun scintillement à l'arrêt | `B-oci-8` (part qui scintille) |
| rayons de lumière par flou radial à l'écran, faux quand le soleil sort de l'écran (`IMG-F18`) | rayons = diffusion du volume | rayons justes hors de l'écran | mire `sun-behind-camera` |
| transparence triée par objet ; tri par pixel éteint au niveau du projet (`001` §4.8) | ordre exact en mémoire de tuile là où elle existe, WBOIT ailleurs, actif d'office | plus de verre mal trié | `B-oci-9` |
| translucides éclairés par un volume grossier à deux cascades (cellules d'environ un mètre), sans profondeur ni vitesse | éclairés par pixel par la grille de lumières et la visibilité unique ; couche transparente et vitesse données à l'agrandisseur | ombres nettes sur le verre ; moins de fantômes | `B-oci-9`, mire `ghost-resolve` de `032` |

### 3.47 Un seul voile : le proche et le lointain (Q-8, EX-10, DEC-326 Q-8)

Le voile d'un pixel à la distance `d` se compose de deux morceaux qui décrivent **le même milieu**
(§3.23) :

| Morceau | Portée | Porté par | Ombres et lumières locales |
|---------|--------|-----------|----------------------------|
| voile proche | `[0 ; D_f]`, `D_f = fog.volume.far_m` | volume de froxels (`fog_volume`) | oui : visibilité unique, grille de lumières |
| voile lointain | `[D_f ; d]` | table du voile lointain (`sky`, §3.26) | non : stratifié, sans ombre volumétrique |

Le raccord est la formule de §3.26 : rien n'est compté deux fois. Sans `fog_volume`, `D_f = 0` : la table
donne tout le voile, brouillard de hauteur compris. C'est le « brouillard de hauteur analytique » des
niveaux bas (`015` §2.13, point 4) : sans passe plein écran à part, une lecture de table par pixel, dans la
passe de composition. **Gain sur Unreal** : un réglage de moins (le facteur de contribution manuel,
`CL-8`), et aucune bande de transition (`B-oci-14` mesure l'écart à une intégration par pixel de
référence).

### 3.48 Le volume de froxels (EX-12)

**La grille.** Un froxel est une cellule en tronc de pyramide alignée sur la caméra (étude `005` §1). La
grille suit l'écran en largeur et en hauteur, la profondeur en tranches réparties de façon exponentielle
entre le plan proche et `fog.volume.far_m`, avec le facteur `fog.volume.distribution`.

| Niveau | Grille (largeur × hauteur × tranches) | `fog.volume.far_m` | Source de l'ordre de grandeur |
|--------|----------------------------------------|--------------------|-------------------------------|
| `minimal`, `bas` | aucun volume (voile de la table) | — | `015` §2.13 point 4 |
| `moyen` | 128 × 72 × 48 | 96 m | inférence |
| `haut` | 160 × 90 × 64 | 128 m | Enshrouded, exemple de diapositive 160 × 90 × 64 ([S19]) ; *RDR2* 160 × 88 × 64 sur moins de 160 m ([W4], source secondaire) |
| `sans plafond` | 240 × 135 × 128 | 200 m | taille d'Unreal à 8 px en 1080p (`001` §4.7) |

La grille ne dépend **pas** de la définition de l'écran : elle est fixée par le niveau, et rapportée à
l'écran par la projection. Un écran plus grand ne coûte rien de plus au volume.

**Les trois volumes.**

| Volume | Format | Rôle |
|--------|--------|------|
| milieu | RGBA16F : diffusion RGB, extinction A | injection : couches du milieu, volumes locaux (§3.49), brume de pluie (§3.44), particules voxélisées de `026` (demande `R-OCI-15`) |
| lumière | RGBA16F, historique du graphe à deux couches | lumière diffusée vers la caméra par froxel : soleil et lune (visibilité unique, drapeau `VOLUME` ; nuages compris), lumières locales de la grille de `015`, ambiance (harmoniques du ciel, §3.30), éclairs |
| intégré | RGBA16F : lumière RGB, transmittance A | intégration le long des tranches, de l'avant vers l'arrière |

**La diffusion multiple du brouillard dense.** Option `fog.volume.octaves` (0 à 2 selon le niveau) : les
mêmes octaves que les nuages (§3.35), appliquées au froxel. Unreal 5.8 ajoute à ses volumes une
« diffusion sous la surface rapide » dont la méthode n'est pas publiée ([S21]) ; les octaves la
rivalisent sans table de plus (**inférence**, étude `005` §3.6 ; à mesurer `B-oci-8`).

**La lecture.** La composition lit le volume intégré en **trilinéaire** à la profondeur du pixel. Aucune
étape n'agrandit la grille vers une grille plus fine avant de produire l'image.

**Brevets de Sony ([P6], [P7], demandes publiées le 2026-02-04).** Leur revendication 1 échantillonne un
effet volumétrique sur une grille 3D, **agrandit une partie des résultats par interpolation** (ou par un
modèle appris) vers une résolution plus haute, puis produit l'image. Notre voie : aucune grille
intermédiaire plus fine ; la lecture filtrée d'une texture 3D au pixel, usage ordinaire, reste la seule
lecture (étude `005` §3.7). Le conseil relit (DEC-199).

### 3.49 Les volumes locaux

Un volume local est un composant `FogVolume` : forme (`box`, `ellipsoid`, `density_texture`), densité,
albédo, phase (g), fondu des bords, couleur d'émission facultative. Une passe de calcul range les volumes
visibles par colonne de froxels (au plus `fog.local.max_per_column`, 32) ; l'injection ne lit que la
liste de sa colonne. Le volume local vit dans le même milieu que le reste : il assombrit l'ombre qui le
traverse, il reçoit la lumière des lampes. Unreal plafonne la densité d'un volume local à 0,01 dans son
brouillard volumétrique et le place soit dans le volume, soit dans la passe de hauteur (`001` §4.7) :
ici, un seul chemin.

### 3.50 Le gel, les colonnes sales et l'historique (D16, DEC-163)

**Converger, puis geler.** Pendant qu'il converge, le volume décale ses échantillons en profondeur d'une
image à l'autre (suite de Halton) et accumule. Quand **rien** n'a bougé pendant
`fog.volume.freeze_after_images` images (caméra, lumières dans la portée du volume, volumes locaux,
milieu, fenêtre météo, pas du soleil, couverture des nuages), le fait `fog_converged` coupe les trois
passes : la composition relit le volume intégré gardé. Même règle que « converger puis geler » de
`032` (§3.19).

**Les colonnes sales.** Caméra immobile, une lampe qui bouge ou un volume qui change ne salit que les
colonnes de froxels que sa boîte touche. Le processeur connaît la boîte (la lampe et le volume sont des
composants) ; il écrit la liste des colonnes, et les trois passes ne tournent que sur elles (dispatch
indirect). L'intégration se refait sur ces colonnes seulement.

**La caméra qui bouge.** Tout le volume se refait ; l'historique de lumière se reprojette, borné par la
boîte min et max de son voisinage de 3 × 3 × 3. **Aucun** rejet par moyenne ± écart-type (DEC-163,
T-NON-5) : une thèse propose l'écrêtage par variance dans les froxels ([S30]), nous ne le prenons pas tant
que le conseil n'a pas dit si le brevet US 10,116,916 s'y étend (étude `005` §3.4).

**Les coupures de `032`** (R-U7). Un changement de fraction de rendu ne touche pas la grille (elle ne
dépend pas de la définition). `upscale.history_cut` coupe l'historique de lumière.

### 3.51 Les rayons de lumière et les vues multiples (EX-12, IMG-F18)

Les rayons de lumière **sont** la lumière diffusée du volume, ombrée par la visibilité unique. Ils restent
justes quand le soleil est derrière la caméra ou hors de l'écran. Au-delà de `D_f`, le voile lointain
n'est pas ombré : les rayons s'arrêtent à `D_f` (limite dite ; `fog.volume.far_m` monte au niveau
`sans plafond`). Unreal garde un flou radial à l'écran activé par défaut (`001` §4.7).

Le volume est **par vue** (DEC-326 Q-5 : « ciel, brouillard et exposition par vue »). Deux vues d'une paire
stéréo partagent la grille de la première œil (inférence : leurs troncs se recouvrent presque ; à mesurer).

### 3.52 La transparence : trois méthodes réelles (Q-9, EX-13, T-RND-17, DEC-199)

| Méthode | Ce qu'elle fait | Où | Défaut |
|---------|-----------------|----|--------|
| `tile_exact` | jusqu'à `transparency.tile_exact.layers` couches (4) triées par pixel dans la mémoire de la tuile, résolues sans quitter la tuile ; au-delà, les couches les plus lointaines se fondent en une | cartes à mémoire de tuile et ordre de tramage : blocs d'image et groupes d'ordre de tramage de Metal ([S37]) ; Vulkan avec lecture locale et verrou de fragment, si la capacité est lue (à lire, `gpu.md`) | choisie par `auto` là où la capacité est lue |
| `weighted` | WBOIT : somme pondérée par la profondeur en une passe, puis une résolution | partout | choisie par `auto` ailleurs ; repli prêt dès le départ (DEC-199, T-NON-34) |
| `sorted` | ordre par objet sur la carte (tri par base de 32 bits, noyaux de `333`), éventuellement les triangles d'une instance dans un ordre précalculé par direction ; réfraction | partout | pour les matières de classe `hero_glass` (pare-brise, vitrine) : `015` §2.11 recommande le tri et la réfraction pour la netteté |
| `adaptive_voxels` | transparence à extinction en voxels adaptatifs | — | **bloquée et dite** jusqu'à l'avis du conseil sur le brevet d'Activision (T-NON-34, DEC-199) |

**Le choix.** `transparency.method = auto` : `tile_exact` si la capacité est lue, sinon `weighted`.
Une matière déclare sa classe de transparence dans la table de `015` (`default`, `hero_glass`, `effect`).
Les effets de `026` passent par **les mêmes** méthodes (T-EFX-6). Chaque refus est dit
(`transparency.method_refused`, avec la raison).

**Pourquoi `tile_exact` d'abord.** Il donne l'ordre exact sans mémoire globale : aucune liste par pixel
(530 à 754 Mo en 4K selon Activision, `015` §2.11), aucun poids à régler. Son coût et son nombre de
couches utile ne sont pas mesurés (« conçu sans être mesuré », `015` §2.11) : `B-oci-9` le compare à
WBOIT et au tri, en millisecondes, en mémoire et en erreur FLIP contre une image triée par pixel (mode de
référence de `014`).

**Les poids de WBOIT.** La fonction de poids de McGuire et Bavoil (JCGT 2013), avec `transparency.weighted.depth_scale`
réglable ; une surface proche doit peser lourd (`015` §2.11).

**Autres voies écartées.** Transparence en trame par pointillés (brevet US 8,633,948, T-NON-6) ;
transparence stochastique accélérée ([S38], affiche sans chiffres lus) : non retenue sans banc.

### 3.53 Coût nul sans transparent (EX-13)

La section `Translucent` ne déclare **aucune** passe si la scène n'a aucune instance transparente (compte
connu de `SceneIntake`). Si la scène en a mais que la dernière liste visible relue (une image de retard)
était vide et que ni la caméra ni la scène n'ont bougé, la section reste éteinte ; sinon elle tourne
(règle prudente du fait `transparent_visible`, §3.6). Les cibles de WBOIT sont des transitoires du graphe,
recouvertes par d'autres quand la section ne tourne pas. Essai `no_transparent_no_pass`.

### 3.54 La couche transparente pour l'agrandisseur (EX-13, `032` §3.5)

**Le format.** RGBA16F, couleur **prémultipliée** et **pré-exposée**, transmittance dans A, à la définition
de rendu : exactement l'entrée « couche transparente » du contrat de `032`.

**La composition.** Selon le mode de `032` (`upscale.translucency.mode`) : `separate`, la couche reste à
part et `032` l'accumule à sa façon ; `merged`, ou sans `032`, la passe `translucent_merge` la compose
sur la couleur de scène avant `Resolve`.

**Le mouvement.** Là où la couche dominante a une opacité d'au moins `transparency.velocity_alpha_min`
(0,5), sa vitesse est écrite dans une texture RG16F « vitesse de la couche transparente » (mêmes
conventions que la vitesse de `014` : vers la position d'avant, sans gigue). `032` peut la lire (demande
`R-OCI-12`) ; elle complète la réactivité qu'il tire de la couche (T-EFX-7).

### 3.55 L'éclairage et le voile des translucides, par pixel (EX-14)

| Terme | Pour un translucide | Unreal (`001` §4.8) |
|-------|---------------------|----------------------|
| lumières | la grille de lumières de `015`, par pixel | volume à deux cascades, cellules d'environ un mètre |
| ombres | la visibilité unique, drapeau `TRANSLUCENT`, pleine qualité du barreau de la lumière | celles de la grille, sauf la lumière « avant » |
| voile proche | une lecture du volume intégré à la profondeur du pixel | une lecture par sommet par défaut |
| voile lointain | la table du voile lointain | volume de la caméra |
| nuages | composés **avant** le translucide : vus à travers lui | absents sauf mode plein (`CL-9`) |
| reflets | cube filtré de la lumière du ciel, et ce que `lumiere-indirecte` offre | captures et lumière du ciel |

L'évaluation de la matière est celle de `015` ; ce design fournit les fonctions de visibilité, de voile et
de nuage, et l'ordre de composition.

### 3.56 La réfraction et la copie de la scène (T-EFX-8)

Si une matière `hero_glass` ou une distorsion d'effet (`026`) est visible, la section `Translucent` copie
une fois la couleur de la scène opaque (après `Atmosphere`) avec ses niveaux de réduction (définition
`transparency.refraction.copy_scale`, ½ par défaut). Le verre trié s'y réfracte : décalage selon la
normale, l'épaisseur de la matière et le niveau de réduction choisi par la rugosité. La distorsion des
effets (T-EFX-8) lit la **même** copie : une copie par image au plus. Sans verre ni distorsion visibles,
aucune copie.

### 3.57 Ce que ce design laisse, et ce qu'il garantit

| Sujet | Où | Garantie de ce design |
|-------|----|-----------------------|
| transparence à voxels adaptatifs unifiée avec le brouillard local (recommandation de `015` §2.11) | après l'avis du conseil (T-NON-34) | la méthode a sa place dans l'énumération, bloquée et dite ; le volume de froxels est déjà le « voile partagé » qu'elle lirait |
| fumée et feu en volume | `026` | la fumée s'injecte dans le volume milieu (`R-OCI-15`) ; elle reçoit ombres et lumières comme le brouillard |
| eau à couche unique, océan, rivières | P6 (T-RND-26) | la surface d'eau est un translucide `sorted` qui lit le voile par pixel |
| cheveux translucides | P3, chantier des personnages | lisent la visibilité unique |
