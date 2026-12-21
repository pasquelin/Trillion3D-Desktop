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
| translucides éclairés par un volume grossier à deux cascades (cellules d'environ un mètre), sans profondeur ni vitesse | éclairés par pixel par l'arbre de lumières de `015` (DEC-350) et la visibilité unique ; couche transparente et vitesse données à l'agrandisseur | ombres nettes sur le verre ; moins de fantômes | `B-oci-9`, mire `ghost-resolve` de `032` |

### 3.47 Un seul voile : le proche et le lointain (Q-8, EX-10, DEC-326 Q-8)

Le voile d'un pixel à la distance `d` se compose de deux morceaux qui décrivent **le même milieu**
(§3.23) :

| Morceau | Portée | Porté par | Ombres et lumières locales |
|---------|--------|-----------|----------------------------|
| voile proche | `[0 ; D_f]`, `D_f = fog.volume.far_m` | volume de froxels (`fog_volume`) | oui : visibilité unique, arbre de lumières de `015` |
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
entre le plan proche et `fog.volume.far_m`, selon la loi `fog.volume.slice_law` (par défaut, la profondeur d'un froxel égale sa largeur à sa distance).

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
| milieu | RGBA16F : diffusion RGB, extinction A | injection : couches du milieu, volumes locaux (§3.49), brume de pluie (§3.44), particules voxélisées de `026` : un volume transitoire « densité des effets » (RGBA16F, même grille) écrit par `026` à l'ancre `fog_effects_input`, avant `fog_inject` (`R-OCI-15`, `026` R-PTC-2 (b)) |
| lumière | RGBA16F, historique du graphe à deux couches | lumière diffusée vers la caméra par froxel : soleil et lune (visibilité unique, drapeau `VOLUME` ; nuages compris), lumières locales de l'arbre de lumières de `015` (DEC-350), ambiance (harmoniques du ciel, §3.30), éclairs |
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

### 3.48 bis Le déroulé des passes du volume

| Passe | Lancement | Ce qu'elle calcule |
|-------|-----------|--------------------|
| `fog_bin` | calcul, un fil par colonne de froxels (160 × 90 au niveau `haut`) | la liste des volumes locaux qui touchent la colonne (au plus `fog.local.max_per_column`) |
| `fog_inject` | calcul, un fil par froxel, colonnes sales ou toutes | au centre décalé du froxel (décalage de Halton en profondeur tant que le volume converge) : diffusion et extinction des couches du milieu, de la brume de pluie de la tuile météo, des volumes de la colonne, des particules injectées par `026` |
| `fog_scatter` | calcul, un fil par froxel | `L = Σ_lumières φ(θ) · V(x) · E · σ_s + ambiance · σ_s` : `V` = visibilité unique (drapeau `VOLUME`, nuages compris pour le soleil et la lune), `E` = éclairement de la lumière (arbre de lumières de `015` pour les locales), `φ` = phase du milieu ; puis mélange avec l'historique reprojeté (poids `fog.volume.history_weight`, borné par la boîte min et max) |
| `fog_integrate` | calcul, un fil par colonne, boucle avant-arrière sur les tranches | intégration qui conserve l'énergie par tranche : `S_int = (S − S · e^(−σ_t · d)) / σ_t`, transmittance cumulée ; **source** : Hillaire, Frostbite 2015 ([S44], titre seulement ; formule à vérifier par le lot L14 sur les diapositives) |
| lecture dans `atmosphere_compose` | une lecture trilinéaire par pixel | voile proche, puis raccord avec le voile lointain (§3.26) |

La passe d'injection et la diffusion peuvent se fondre en une seule si le banc le montre plus rapide (la
mémoire du volume milieu disparaît alors) : choix du lot L14 au banc `B-oci-8`, l'autre forme gardée en
repli.

### 3.49 Les volumes locaux

Un volume local est un composant `FogVolume` : forme (`box`, `ellipsoid`, `density_texture`), densité,
albédo, phase (g), fondu des bords, couleur d'émission facultative. Une passe de calcul range les volumes
visibles par colonne de froxels (au plus `fog.local.max_per_column`, 32) ; l'injection ne lit que la
liste de sa colonne. Le volume local vit dans le même milieu que le reste : il assombrit l'ombre qui le
traverse, il reçoit la lumière des lampes. Unreal plafonne la densité d'un volume local à 0,01 dans son
brouillard volumétrique et le place soit dans le volume, soit dans la passe de hauteur (`001` §4.7) :
ici, un seul chemin.

### 3.49 bis Le composant `FogVolume`, champ par champ

| Champ | Rôle | Défaut | Bornes |
|-------|------|--------|--------|
| `shape` | `Box { half_extent }`, `Ellipsoid { radii }`, `DensityTexture { texture, half_extent }` | boîte de 5 m | demi-étendue de 0,1 à 10 000 m |
| `density` | extinction au cœur, par mètre | 0,05 | 0 à 10 |
| `albedo` | part diffusée de l'extinction, RGB | (0,9 ; 0,9 ; 0,9) | 0 à 1 |
| `g` | anisotropie de la phase (Henyey-Greenstein) | 0,2 | −0,95 à 0,95 |
| `edge_fade_m` | largeur du fondu des bords | 1 m | 0 à 1 000 |
| `emission` | lumière émise par mètre (feu, néon dans la brume) | noir | 0 à 10⁴, unités de luminance de `015` |
| placement | celui de l'entité (`014`), relatif à la caméra | — | — |

Un volume à `density_texture` lit une texture 3D d'asset (R8 ou R16F), cuite comme toute texture (P4).
Un volume se déplace comme toute entité : sa boîte salit les colonnes qu'elle quitte et celles qu'elle
touche (§3.50).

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

### 3.50 bis Cas limites du brouillard

| Cas | Ce qui se passe |
|-----|-----------------|
| téléportation, coupe de caméra | `upscale.history_cut` (ou le signal du jeu) coupe l'historique de lumière ; le volume repart en convergence ; aucune traînée |
| caméra très rapide (véhicule) | reprojection à chaque image ; la part reprise de l'historique baisse avec la vitesse apparente (même règle que les nuages, §3.38) |
| caméra dans un volume local | le froxel le plus proche porte la densité du volume ; le plan proche du volume suit celui de la vue |
| brouillard très dense (moins de 2 m de visibilité) | octaves de diffusion multiple aux niveaux hauts ; la portée `D_f` se réduit d'elle-même à la distance où la transmittance passe sous 1/256 (aucun froxel inutile au-delà) |
| aucune lumière dans la portée, ciel de nuit | le volume ne porte que l'ambiance et la lune ; il se fige comme le reste |
| très nombreuses lumières locales | l'arbre de lumières de `015` tire les lumières importantes ; mode exact sous 16 lumières de vue (DEC-350) ; le budget de `015` s'applique |
| mode de référence de `014` (accumulation) | volume recalculé à chaque sous-image, sans historique, décalages de Halton complets |

### 3.51 Les rayons de lumière et les vues multiples (EX-12, IMG-F18)

Les rayons de lumière **sont** la lumière diffusée du volume, ombrée par la visibilité unique. Ils restent
justes quand le soleil est derrière la caméra ou hors de l'écran. Au-delà de `D_f`, le voile lointain
n'est pas ombré : les rayons s'arrêtent à `D_f` (limite dite ; `fog.volume.far_m` monte au niveau
`sans plafond`). Unreal garde un flou radial à l'écran activé par défaut (`001` §4.7).

Le volume est **par vue** (DEC-326 Q-5 : « ciel, brouillard et exposition par vue »). Deux vues d'une paire
stéréo partagent la grille de la première œil (inférence : leurs troncs se recouvrent presque ; à mesurer).

### 3.52 La transparence : quatre méthodes réelles (Q-9, EX-13, T-RND-17, DEC-199, DEC-341)

| Méthode | Ce qu'elle fait | Où | Défaut |
|---------|-----------------|----|--------|
| `tile_exact` | jusqu'à `transparency.tile_exact.layers` couches (4) triées par pixel dans la mémoire de la tuile, résolues sans quitter la tuile ; au-delà, les couches les plus lointaines se fondent en une | cartes à mémoire de tuile et ordre de tramage : blocs d'image et groupes d'ordre de tramage de Metal ([S37]) ; Vulkan avec lecture locale et verrou de fragment, si la capacité est lue (à lire, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | choisie par `auto` là où la capacité est lue |
| `weighted` | WBOIT : somme pondérée par la profondeur en une passe, puis une résolution | partout | choisie par `auto` ailleurs ; repli prêt dès le départ (DEC-199, DEC-341) |
| `sorted` | ordre par objet sur la carte (tri par base de 32 bits, noyaux de `333`), éventuellement les triangles d'une instance dans un ordre précalculé par direction ; réfraction | partout | pour les matières de classe `hero_glass` (pare-brise, vitrine) : `015` §2.11 recommande le tri et la réfraction pour la netteté |
| `extinction_grid` | grille d'extinction : la lumière qu'un fragment laisse passer ne dépend que de l'extinction rangée devant lui ; voie à nous inspirée d'AVBOIT, hors de ses revendications (DEC-341) | partout où le calcul et les textures 3D existent | choisie par la classe `effect` et par les matières qui la demandent ; son code, ses shaders et ses réglages `transparency.extinction.*` sont **écrits par `026`** (lot `particules-transparence-extinction`, `026/016-…` §3.30), en fichiers neufs de `t3dd_transparency` ; ce design tient l'interface et la liste des méthodes, `026` y ajoute une ligne |

**Le choix.** `transparency.method = auto` : `tile_exact` si la capacité est lue, sinon `weighted` ;
`extinction_grid` remplace `auto` pour la classe `effect` dès que le lot de `026` est fusionné et que
`B-oci-9` le confirme.
Une matière déclare sa classe de transparence dans la table de `015` (`default`, `hero_glass`, `effect`).
Les effets de `026` passent par **les mêmes** méthodes (T-EFX-6). Chaque refus est dit
(`transparency.method_refused`, avec la raison).

**Pourquoi `tile_exact` d'abord.** Il donne l'ordre exact sans mémoire globale : aucune liste par pixel
(530 à 754 Mo en 4K selon Activision, `015` §2.11), aucun poids à régler. Son coût et son nombre de
couches utile ne sont pas mesurés (« conçu sans être mesuré », `015` §2.11) : `B-oci-9` le compare à
WBOIT et au tri, en millisecondes, en mémoire et en erreur FLIP contre une image triée par pixel (mode de
référence de `014`).

**Les poids de WBOIT.** La fonction de poids générique de McGuire et Bavoil (JCGT 2013, équation 7 :
`w = α · max(10⁻², min(3·10³, 10 / (10⁻⁵ + (|z|/5)² + (|z|/200)⁶)))`), ses deux échelles réglables
(`transparency.weighted.near_scale_m`, `.far_scale_m`) ; une surface proche doit peser lourd (`015` §2.11).

**Autres voies écartées.** Transparence en trame par pointillés (brevet US 8,633,948, T-NON-6) ;
transparence stochastique accélérée ([S38], affiche sans chiffres lus) : non retenue sans banc.

### 3.52 bis Le déroulé de chaque méthode

| Méthode | Passes, dans l'ordre | Formats et mémoire |
|---------|----------------------|--------------------|
| `tile_exact` | `translucent_draw` : chaque fragment s'insère, dans la mémoire de la tuile, parmi les `K` couches les plus proches (profondeur et couleur prémultipliée), sous l'ordre de tramage ; `translucent_resolve` (phase de tuile, `tile_dispatch` de `012`) : composition des `K` couches d'avant en arrière, la couche de trop fondue dans la plus lointaine | `K × 8` octets par pixel en mémoire de tuile seulement ; rien en mémoire globale sauf la couche transparente |
| `weighted` | `translucent_draw` : somme pondérée (couleur × poids dans RGBA16F, produit des transmittances dans R16F par mélange multiplicatif) ; `translucent_resolve` : division et couche transparente | 10 octets par pixel, transitoires (environ 21 Mio en 1 920 × 1 080, calcul) |
| `sorted` | `translucent_sort` : clés de profondeur des instances visibles transparentes, tri par base sur la carte (`333`), arguments de dessin indirects ; `scene_copy` si une réfraction est visible ; `translucent_draw` dans l'ordre, mélange classique | tampons de clés : 8 octets par instance visible |

Toutes les méthodes écrivent la même couche transparente (§3.54) ; la suite de l'image ne sait pas quelle
méthode a servi.

### 3.52 ter La classe de transparence d'une matière

| Classe (2 bits de la table de `015`, `R-OCI-6`) | Méthode prise | Exemples |
|-------------------------------------------------|---------------|----------|
| `default` | `transparency.method` (`auto`) | vitres ordinaires, plastiques, feuilles translucides |
| `hero_glass` | `sorted`, avec réfraction | pare-brise, vitrine, verre à boire en gros plan |
| `effect` | `extinction_grid` (DEC-341) ; `weighted` si le module de `026` n'est pas pris ou si `transparency.effects.prefer_weighted` | fumée, étincelles, pluie proche (`026`) |
| réservé | — | — |

### 3.53 Coût nul sans transparent (EX-13)

La section `Translucent` ne déclare **aucune** passe si la scène n'a aucune instance transparente (compte
connu de `SceneIntake`). Si la scène en a mais que la dernière liste visible relue (une image de retard)
était vide et que ni la caméra ni la scène n'ont bougé, la section reste éteinte ; sinon elle tourne
(règle prudente du fait `transparent_visible`, §3.6). Les cibles de WBOIT sont des transitoires du graphe,
recouvertes par d'autres quand la section ne tourne pas. Essai `no_transparent_no_pass`.

### 3.53 bis Cas limites de la transparence

| Cas | Ce qui se passe |
|-----|-----------------|
| plus de `K` surfaces sur un pixel en `tile_exact` | les plus lointaines se fondent en une couche ; compté par la vue de diagnostic `layers_used` ; `B-oci-9` fixe `K` |
| particules par milliers (`026`) | même méthode ; la classe `effect` peut prendre `weighted` même où `tile_exact` existe, si le banc le montre moins cher |
| verre héros qui croise un autre verre héros | ordre par objet : l'erreur reste possible, dite par la vue `overdraw` ; l'auteur peut passer la matière en `default` |
| transparent vu dans un reflet (lumière indirecte) | la lumière indirecte lit ce qu'elle sait lire ; ce design ne trace aucun reflet |
| capacité d'ordre de tramage absente | `tile_exact` bloqué et dit (`transparency.method_refused`, raison `capability_missing`) ; `weighted` prend la place |
| aucune transparence dans le projet | le module peut ne pas être pris : aucune passe, aucune ligne de réglage |
| transparent devant le ciel lointain | le ciel et les nuages sont composés avant ; le transparent les voit à travers lui, voilés par sa propre distance |
| transparent au-delà de la portée du volume de froxels | il lit le voile lointain seul (§3.26) |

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
| lumières | l'arbre de lumières de `015` (DEC-350 ; mode exact, sans tri, sous 16 lumières de vue), par pixel | volume à deux cascades, cellules d'environ un mètre |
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
| transparence par grille d'extinction (DEC-341) | `026` (lot `particules-transparence-extinction`) | la méthode a sa place dans l'interface et la liste ; ses fichiers sont ceux de `026` ; le volume de froxels reste le voile qu'elle lit |
| fumée et feu en volume | `026` | la fumée s'injecte dans le volume milieu (`R-OCI-15`) ; elle reçoit ombres et lumières comme le brouillard |
| eau à couche unique, océan, rivières | P6 (T-RND-26) | la surface d'eau est un translucide `sorted` qui lit le voile par pixel |
| cheveux translucides | P3, chantier des personnages | lisent la visibilité unique |

### 3.57 bis Les vues de diagnostic et les comptes

| Vue (`fog.status`, `transparency.debug.view`, `sky.debug.view`) | Ce qu'elle montre |
|------------------------------------------------------------------|-------------------|
| `near_veil` | la lumière et la transmittance du volume de froxels seul |
| `far_veil` | le voile de la table seule |
| `layers_used` | le nombre de couches occupées par pixel (`tile_exact`) |
| `overdraw` | le nombre de surfaces transparentes par pixel |
| `transmittance` | la transmittance de la couche transparente |
| `velocity` | la vitesse de la couche transparente |

`fog.status` dit aussi, pour la dernière image : volume figé ou non, colonnes sales, volumes locaux visibles,
temps de carte par passe. `transparency.status` dit la méthode voulue et effective, la raison d'un refus,
les instances transparentes de la scène et la dernière liste visible relue.

### 3.57 ter Face à Unreal, réglages de la comparaison

Les bancs `cmp-*` comparent à réglages équitables (règle de `05-criteres-chiffres.md`) :

| Sujet | Réglage de l'app de référence pour la comparaison | Notre réglage |
|-------|---------------------------------------------------|---------------|
| brouillard volumétrique | activé, grille de son niveau de qualité le plus proche du nôtre, distance égale à `fog.volume.far_m` | niveau `haut` |
| brouillard de hauteur | même densité et même chute | même milieu |
| transparence | tri par objet (son défaut) et, à part, transparence sans ordre par pixels activée au niveau du projet | `auto` |
| éclairage des translucides | son mode par défaut, puis le mode « surface en rendu direct » | par pixel |

Le meilleur réglage raisonnable de l'app de référence est écrit dans la fiche du banc, jamais bridé.
