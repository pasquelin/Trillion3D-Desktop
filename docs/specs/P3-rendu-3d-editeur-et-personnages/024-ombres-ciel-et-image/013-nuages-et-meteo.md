# Ombres, ciel et image — 3.32 à 3.45 Les nuages et la météo (partie 5/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Modules `sky` (couches 2,5D), `clouds_volume` (nuages en volume) et `weather` (champ météo). Sources
propres : spec `001` §4.6 ; étude `004-…` §6 ; Nubis³ ([S14], chiffres de seconde main) ; Frostbite 2016
([S2]) ; Bauer, « Creating the Atmospheric World of *Red Dead Redemption 2* », SIGGRAPH 2019, Advances
in Real-Time Rendering (https://www.realtimerendering.com/advances/s2019/index.htm, résumé lu le
2026-12-18, [W3] ; contenu des diapositives lu par les notes d'un projet tiers,
https://github.com/pmndrs/clouds/blob/main/docs/research/rdr2-atmosphere.md, **source secondaire**,
[W4]) ; la météo de *GTA 6* telle que Rockstar l'a décrite (Game Informer, 2026-09-29, repris par
Eurogamer le 2026-09-30, https://www.eurogamer.net/gta6-rockstar-weather-systems-hurricanes-rainbows-rain,
[W7] ; Edge n° 430, repris par Notebookcheck le 2026-11-05, [W8] ; Digital Foundry, critique du
2026-11-18, https://www.digitalfoundry.net/reviews/grand-theft-auto-6-a-landmark-achievement-that-redefines-a-console-generation,
[W9]).

### 3.32 Ce que les nuages et la météo font mieux

La barre de C-11 pour le ciel et la météo est *GTA 6* (consigne du mainteneur). Ce que Rockstar en dit :
une météo « beaucoup plus locale et persistante », des nuages « entièrement dynamiques qui roulent sur
la carte », des averses que l'on voit tomber ailleurs pendant qu'on reste au sec, des flaques et des sols
mouillés qui restent après la pluie et sèchent à des vitesses différentes ([W7], [W8]) ; des orages qui
« se forment au-dessus de quartiers distincts » et projettent leurs ombres ([W9]). Ce sont des
affirmations de presse, pas une technique publiée : ce design en tire les **comportements** visés, et
écrit sa technique à partir des sources publiées ci-dessus.

| Unreal fait (`001` §4.6, §1) | Nous faisons | Gain attendu | Banc |
|------------------------------|--------------|--------------|------|
| une seule couche de nuages par scène ; le dernier composant activé gagne, les autres sont ignorés sans message (`CL-20`) | jusqu'à `sky.clouds.max_layers` couches 2,5D, et des nuages en volume pour les nuages proches ; une couche en trop est refusée et dite | cirrus au-dessus de cumulus ; cumulonimbus proches en relief | `B-oci-7`, mire `two-layers` |
| 1/16 des pixels tracés à **chaque** image, même immobiles ; carte d'ombre et occlusion refaites (`IMG-F4`) | aucune trace pour des nuages immobiles ; ciel lointain lu dans une table refaite en roulement | coût nul à l'arrêt, quasi nul pour le ciel lointain | `B-oci-1`, `B-oci-7` |
| jusqu'à 768 pas × 80 échantillons d'ombre par pas (`001` §4.6 point 8) | deux échantillons marchés puis la **grille de lumière** | environ 25 à 40 fois moins d'échantillons d'ombre par pas (calcul de l'étude `004` §6.3 ; effet sur la qualité à mesurer) | `B-oci-7` |
| aucun saut du vide par défaut | saut du vide par champ de distance (volume) | marche plus courte dans le ciel clair | `B-oci-7` |
| aucune valeur de qualité par niveau livrée | une valeur par niveau pour chaque réglage | coût adapté à la machine | partie 017 |
| traînées sur nuages rapides (`CL-10`) | historique rejeté par vitesse apparente | aucune traînée | `B-oci-7` (traînée, mires) |
| ombre des nuages à environ 150 m par texel (`CL-16`) | ombre lue dans la couverture et son bruit de détail | bord d'ombre de l'ordre du détail du bruit | `B-oci-7` |
| **aucune météo** dans le ciel ; pluie et sol mouillé laissés aux matières et aux particules (`001` §1, §15) | un champ météo unique, à tuiles, persistant ; ciel, brouillard, sol, flaques, particules le lisent | averses locales, sols qui sèchent, flaques qui restent | `B-oci-13` |

### 3.33 Les couches (DEC-334, Q-7)

Une couche est un composant `CloudLayer` de la scène. Jusqu'à `sky.clouds.max_layers` couches (4 par
défaut) ; la cinquième est refusée, avec la raison (`sky.cloud_layer_refused`).

| Champ de `CloudLayer` | Rôle | Défaut |
|-----------------------|------|--------|
| `base_m`, `thickness_m` | altitude de la base et épaisseur de la coquille, autour de la planète | 1 500 m, 2 500 m (couche basse) |
| `kind` | `cumulus`, `stratus`, `altocumulus`, `cirrus` | `cumulus` |
| `coverage` | `Weather(channel)` (canal 0 ou 1 du champ météo) ou `Constant(f32)` | `Weather(0)` |
| `density_scale` | densité de la matière | 1 |
| `drift` | part du vent du champ qui pousse la couche | 1 |
| `profile` | indice de la table de profil vertical | celui de `kind` |
| `flat` | couche plate à une lecture de densité (cirrus) | vrai pour `cirrus` |

La couche est une coquille sphérique, calculée relative à la caméra (T-MON-2). Une couche plate se lit
en une lecture de densité et suit le même modèle d'éclairage : **source** : *RDR2* traite son cirrus à
8 km par une seule lecture de texture 2D, avec le même modèle de lumière ([W4], diapositive 64,
**source secondaire**).

### 3.34 La densité d'une couche 2,5D

**La couverture.** Elle vient du champ météo (§3.40) : un octet par tuile et par canal, lu en bilinéaire
dans la fenêtre météo, puis affiné par une texture 2D de détail de couverture (512 × 512, générée par
nous, répétée sur `sky.clouds.coverage_detail_m`, 8 km par défaut).

**Le profil.** Une table de profil vertical par sorte de nuage : 128 × 1 texels RGBA8 (bornes basse et
haute de la forme, douceur du bruit selon la hauteur). **source** : *RDR2* forme ses nuages par une carte
de couverture 2,5D et une table de profil de 1 × 128 RGBA8 choisie par la météo ; deux lectures 2D de
déplacement plus une lecture 3D de bruit donnent le détail ([W4], diapositives 14 à 18, **source
secondaire**). Nos tables sont à nous, une par `kind`, éditables comme un asset.

**Le bruit.** Deux textures 3D générées par nous au chargement : forme 128³ RGBA8 (Perlin et Worley
mêlés), détail 32³ RGBA8. Les points et les gradients aléatoires viennent du **seul** générateur du
moteur, Philox 4 × 32-10 du socle (`t3dd_math::draw`, `core.md` §3.16) ; sur la carte, du miroir Slang de
la bibliothèque Slang du socle, son seul propriétaire, écrit par un lot neuf du socle (DEC-360) dont les
lots L10, L11 et L13 dépendent. Ce design n'écrit aucun générateur. Aucune donnée de Nubis³ : son paquet n'a pas de licence ([S14], `NOTICE.md`).
Le vent du champ décale les deux bruits.

**La forme.** `densité = remap(bruit, profil.z, lissage(profil.xy, couverture))`, la forme publiée par
*RDR2* ([W4], diapositive 18) ; les constantes sont à nous et se fixent au banc `B-oci-7` sur la mire
`cloud-kinds`.

### 3.35 L'éclairage d'un nuage

| Terme | Méthode | Source |
|-------|---------|--------|
| phase | deux lobes de Henyey-Greenstein, g₀ = 0,8, g₁ = −0,5, mélange 0,5 (réglables par sorte) | Frostbite, [S2] diapositive 34 |
| intégration d'un pas | analytique, conserve l'énergie même avec peu de pas | [S2] diapositives 29 à 34 |
| diffusion multiple | octaves : extinction, contribution et anisotropie réduites à chaque octave ; `sky.clouds.octaves` (0 à 3 selon le niveau) | Wrenninge 2010 cité par [S2] diapositive 61 ; Unreal en fait 0 par défaut (`001` §4.6 point 8) |
| lumière du soleil et de la lune | `sky.clouds.light.marched_samples` échantillons marchés vers la lumière (2), puis la profondeur optique restante lue dans la grille de lumière | Nubis³ marche au plus les deux premiers échantillons puis lit une grille ([S14], notes de tiers) |
| lumière du ciel | les harmoniques sphériques de la capture du ciel (§3.30), évaluées en haut et en bas du nuage | inférence |
| voile sur le nuage | une seule fois, à la profondeur moyenne du nuage pondérée par la transmittance | Frostbite, [S2] diapositive 40 |
| lumières locales et éclairs | lues par l'arbre de lumières de `015` (DEC-350 ; mode exact, sans tri, sous 16 lumières de vue) pour les couches basses ; l'éclair ajoute une émission autour de son point (§3.45) | inférence |

**La grille de lumière d'une pile de couches.** Une texture 3D `sky.clouds.light_grid.size`
(256 × 256 × 16 par défaut) couvre `sky.clouds.light_grid.extent_m` (32 km) autour de la caméra, de la
base de la plus basse couche au sommet de la plus haute. Chaque texel garde la profondeur optique vers le
soleil (R16F). Elle se refait quand le soleil change de pas ou quand la couverture change de version,
**répartie** sur `sky.clouds.light_grid.spread_images` images (8), quatre tranches de hauteur par image.
Elle défile en anneau quand la caméra change de tuile. **source** du principe et du coût : Nubis³, grille
256 × 256 × 32, 0,1 à 0,2 ms étalée sur 8 images, temps de rendu −40 % ([S14], notes de tiers,
**à vérifier sur les diapositives par le lot L10**).

**Brevet US 9,582,929 B2 ([P5]).** Sa revendication 1 accumule une profondeur et un poids par objet par
trois formules de mélange dans une texture. Notre profondeur moyenne est calculée **dans la marche**, en
une variable du fil, jamais par un mélange dans une texture : autre voie, risque faible (étude `005`
§5.3).

### 3.36 L'ombre des nuages, au sol et ailleurs (CL-16)

La fonction `cloud_transmittance(position, light)` de `sky` est appelée par la fonction de visibilité
(§3.10, étape 5) pour les lumières d'atmosphère :

1. pour chaque couche, le rayon vers la lumière coupe la mi-hauteur de la couche ;
2. à ce point, la couverture et son bruit de détail donnent une densité, le profil une épaisseur ;
3. la profondeur optique est `densité × épaisseur / cos θ` ; la transmittance est son exponentielle
   négative, multipliée d'une couche à l'autre ;
4. dans la portée du volume (§3.39), la grille de lumière du volume remplace l'estimation.

Coût : une ou deux lectures par couche. Le bord de l'ombre vaut la taille du texel du bruit de détail
(8 km / 512 ≈ 16 m, calcul), sans carte d'ombre de rayon fixe. Unreal : une carte de 150 km de rayon dans
au plus 2 048 texels, environ 150 m par texel (`CL-16`). Le même terme assombrit le brouillard (§3.48) et
les translucides. Une averse au loin projette donc son ombre sur la ville ([W9] décrit ce comportement).

### 3.37 Le tracé, la reconstruction et le ciel lointain

**Le tracé proche.** Section `Atmosphere`, après les opaques. Définition de trace
`sky.clouds.trace.scale` (½ par défaut) ; part des pixels tracés à chaque image
`sky.clouds.trace.pixel_share` (¼ par défaut : un motif 2 × 2 complété en 4 images). Pas adaptatifs
jusqu'à `sky.clouds.steps.max`, plus longs avec la distance ; arrêt quand la transmittance passe sous
`sky.clouds.transmittance_cutoff` (0,01). La passe écrit la lumière du nuage (RGBA16F : RGB, A =
transmittance) et la profondeur moyenne pondérée (R16F). La reconstruction à la définition de rendu suit
la profondeur (remontée bilatérale) et l'historique (§3.38).

**Le ciel lointain en table.** Les pixels dont l'entrée dans la couche est au-delà de
`sky.clouds.far.start_m` (20 km) ne tracent rien : ils lisent une **table panoramique** des nuages
lointains (azimut du monde × latitude non linéaire, 512 × 256 RGBA16F plus une profondeur), comme la
table de vue (§3.25). Elle se refait en **roulement**, un seizième par image, quand une couche change de
version ou que le soleil change de pas ; elle est figée sinon. **source** : Nubis³ rend la couche du ciel
lointain par profil vertical et l'étale sur 16 images, 20 → 2 ms ([S14], notes de tiers, à vérifier par le lot L10).
Le raccord entre table et tracé se fait par fondu sur `sky.clouds.far.blend_m`.

**Les averses vues de loin.** Sous une couche qui précipite, la marche continue jusqu'au sol dans un
« rideau » dont la densité vient du taux de précipitation de la tuile (§3.44). Coût : la même marche,
quelques pas de plus sous la base. On voit une averse tomber au loin pendant qu'on reste au sec ([W7]).

**Le gel (DEC-294 (3), `OCI-INV-7`).** Une couche dont la couverture, le vent et le soleil ne changent
pas, vue d'une vue immobile, ne trace **aucun** pixel : la vue garde son résultat (historique du graphe
qui n'avance pas, R-R1 de `014`). Une couche poussée par le vent bouge : elle trace, au coût du tracé
proche seulement, la table lointaine suivant en roulement.

**Les vues de capture et les reflets.** La capture de la lumière du ciel (§3.30) lit la table lointaine
et une trace à `sky.clouds.capture.steps` pas, sans historique.

### 3.38 L'historique et son rejet (DEC-294 (4), CL-10, DEC-163)

**La reprojection.** Chaque pixel reconstruit se reprojette avec la profondeur moyenne du nuage et le
mouvement de la caméra, plus la dérive due au vent de sa couche.

**Le rejet par la vitesse.** Si la vitesse apparente d'un pixel dépasse `sky.clouds.history.max_speed_px`
pixels par image, son historique est rejeté ; le pixel prend la trace courante de son voisinage. Si la
part rejetée dépasse `sky.clouds.history.full_trace_share` (25 %), la part tracée passe à 1 pour cette
image, dans le budget. Unreal ne coupe qu'au-delà de 5 km (`CL-10`).

**Le voisinage.** Boîte min et max du voisinage de 3 × 3, tests de profondeur. **Aucun** rejet par
moyenne ± écart-type (DEC-163, T-NON-5, brevet US 10,116,916 ; l'étude `005` §3.4 étend la prudence aux
grilles de nuages et de brouillard).

**Les coupures de `032`** (R-U7). Un changement de fraction de rendu reprojette l'historique, sans
redémarrer (leçon D-37 de Trillion3D). `upscale.history_cut` coupe l'historique des nuages.

### 3.39 Les nuages en volume (module `clouds_volume`, DEC-334)

**Où.** Les cellules météo de sorte `cumulus_congestus` et `cumulonimbus` (§3.40) à moins de
`clouds_volume.radius_m` (12 km) de la caméra, aux niveaux `haut` et `sans plafond`. Ailleurs, la cellule
renforce la couverture de la couche 2,5D : même famille de forme, fondu sur `clouds_volume.blend_m`.

**La forme.** Une réserve de briques de 32³ voxels (R8, densité), de taille de voxel
`clouds_volume.voxel_m` (30 m par défaut, à mesurer), plafonnée par `clouds_volume.pool_mib`. Une passe de
calcul fabrique les briques d'une cellule à partir de ses paramètres (rayon, hauteur de l'enclume, stade
de vie) et de nos bruits, quand la cellule naît ou change de stade, **répartie** sur plusieurs images. Le
champ de distance, à un octet par voxel d'une grille quatre fois plus grossière, se calcule par
inondation par sauts (« jump flooding ») : **source** : Rong et Tan, « Jump Flooding in GPU with
Applications to Voronoi Diagram and Distance Transform », I3D 2006.

**La marche.** Même traceur que les couches. Le champ de distance fait sauter le vide ; une grille de
lumière par cellule (64³, R16F) remplace le second rayon. **source** : Nubis³, champ de distance et pas
adaptatif, de 10 ms à 2,2 ms sur PS5 à 960 × 540, vue du sol ; deux passes proche et lointain, 4 → 2,1 ms
([S14], notes de tiers, **à vérifier par le lot L15**). Le volume ne se reconstruit pas par historique en vol rapide
(Nubis³ l'évite aussi) : il trace à pleine part quand la caméra va vite, dans le budget.

**Coût nul éteint.** Module pris mais éteint (niveaux bas) : aucune brique, aucune passe, la couche 2,5D
prend la cellule. Essai `clouds_volume_off_costs_nothing`.

### 3.40 Le champ météo (module `weather`, DEC-334, T-MON-13)

**Le modèle.** Le monde est pavé de tuiles carrées de `weather.tile_m` (500 m par défaut). Une tuile est
repérée par deux entiers de 64 bits (DEC-330 : 64 bits pour placer les cellules). Chaque tuile porte un
enregistrement de 16 octets :

| Champ | Taille | Unité |
|-------|--------|-------|
| couverture de la couche 0, de la couche 1 | 2 × 1 o | 0 à 255 |
| sorte de nuage dominante | 1 o | énumération |
| sorte de précipitation | 1 o | `none`, `rain`, `snow`, `hail` |
| taux de précipitation | 2 o (demi-flottant) | mm/h |
| vent (est, nord) | 2 × 2 o (demi-flottants) | m/s |
| rafale | 2 o (demi-flottant) | m/s |
| humidité du sol | 1 o | 0 à 255 |
| eau stagnante | 1 o | 0 à 255 |
| brume de pluie | 1 o | 0 à 255 |
| fréquence des éclairs | 1 o | éclairs par minute, en quarts |

**Les sources.** Le climat de la scène (`WeatherClimate` : valeurs de base, saisonnières), les régions
écrites par l'auteur (`WeatherRegion` : « ce marais est toujours brumeux »), et les **cellules**
(`WeatherCell` : centre en `f64`, rayon, vitesse, sorte, courbe d'intensité sur sa vie, graine). Une
cellule naît d'un tirage déterministe (graine du monde et temps daté, par `t3dd_math::draw`, Philox du
socle), se déplace avec le vent, grandit,
précipite, meurt.

**Le pas.** Les systèmes du module tournent dans la piste du monde, au pas fixe `weather.step_s` de temps
simulé (1 s par défaut), en Rust compilé : avancer les cellules ; écrire les tuiles sous les cellules et
autour ; faire évoluer le sol des tuiles actives (§3.43) ; retirer les tuiles revenues au climat.
**Déterminisme** : la même graine et le même temps donnent le même champ sur deux machines
(`OCI-INV-12`, T-MON-13). **Persistance** : l'état des tuiles actives est un composant de la scène, gardé
dans la sauvegarde : on retrouve ses flaques en revenant.

**Sans coût quand rien ne change (`OCI-INV-11`).** Une tuile au climat, sèche, sans cellule n'existe pas
dans la table creuse des tuiles actives. Sans cellule, sans tuile humide et sans région modifiée, les
systèmes n'ont rien à faire : la piste peut s'endormir (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10).

**La fenêtre de la carte.** Une texture `weather.window_tiles` × `weather.window_tiles` (64 × 64 : 32 km
de côté) d'entiers 32 bits à quatre canaux (16 octets par tuile, 64 Kio), centrée sur la caméra principale,
adressée en anneau. Seules les tuiles changées partent, par l'anneau d'envoi de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, dans la section
`Scene`. Le fait `weather_window_version` monte quand une tuile visible change.

### 3.41 Le vent

Le vent d'une tuile (direction, force, rafale) est la base. Les lecteurs l'échantillonnent par une seule
fonction Slang `wind_at(position, temps) -> float3`, qui ajoute un bruit de rafale déterministe à nous,
et par la requête processeur `WeatherQueries::wind_at`. **Les tourbillons** (cellules `gust_vortex`, `030`
`R-TV-4` (1)) entrent dans `wind_at` : vitesse tangentielle d'un tourbillon de Rankine (rotation solide
dans le cœur de rayon `r_c`, décroissance en `1/r` au-delà), d'intensité suivant la vie de la cellule ;
au plus `weather.vortex.max_per_tile` tourbillons lus par tuile. **Le calme** : le fait processeur
`weather_wind_calm` vaut vrai quand toute tuile de la fenêtre a un vent et une rafale sous
`weather.calm_mps` (0,3 m/s : force 0, « calme », de l'échelle de Beaufort de l'OMM) ; `030` s'en sert
pour éteindre l'animation des plantes (`R-TV-4` (2)). Lecteurs : nuages (dérive), pluie (inclinaison),
particules (`026`), végétation et tissu (P6), son (`020`). Un seul champ pour tous (T-MON-13 : « champ de
vent unique pour végétation, tissu, particules et son »). Les vortex locaux de T-MON-13 sont des cellules
de sorte `gust_vortex` (P6 en écrit l'effet sur la végétation).

### 3.42 La carte du dessus : abri de la pluie et collision des effets (T-EFX-4)

**Ce que c'est.** Une carte de profondeur vue **d'au-dessus**, centrée sur la caméra, de
`weather.occlusion.extent_m` (128 m) de côté et `weather.occlusion.resolution` texels (1 024 par défaut :
12,5 cm par texel). Un pixel sous un toit n'est pas mouillé ; une goutte s'arrête sur le toit. `014`
§3.21 a réservé cette carte « dessus » à la section `Atmosphere`.

**Comment.** C'est une **vue d'ombre** d'une lumière verticale, fournie par `shadows` : même cache
défilant, même région sale, même format (§3.14). Elle n'existe que si une précipitation tombe dans la
fenêtre proche ou si `026` la demande pour ses collisions. Sans le module `shadows`, l'abri est bloqué et
dit (tout ce qui est dehors se mouille).

**Sources du principe.** La pluie de la démo *Toy Shop* d'ATI arrête les gouttes par une carte vue du
dessus (Tatarchuk, SIGGRAPH 2006, citée par l'étude de `026` §3.11) ; *Project Dark* (GDC 2022) fait
défiler sa carte d'abri comme une cascade d'ombre
(https://media.gdcvault.com/GDC+2022/Speaker+Slides/DynamicWeatherSystemForProjectDark_Kaming_Chan.pdf,
extrait lu le 2026-12-18, [W5]).

**Brevet US 12,263,404 B2 (Take-Two, accordé le 2025-04-01).** Sa revendication 1 génère une carte qui
stocke **la lumière réfléchie** de la scène (un triplet RGB par texel), une carte de profondeur de la même
taille pour la hauteur du terrain, puis calcule **la lumière rebondie du sol** par pixel (**source** :
revendication 1, https://patents.justia.com/patent/12263404, lue le 2026-12-18). Notre voie : la carte du
dessus ne porte **que** de la profondeur ; elle ne stocke aucune couleur ni lumière ; elle ne sert à aucun
rebond. La lumière qui rebondit du sol est le sujet de `lumiere-indirecte`, qui doit éviter ce brevet lui
aussi (demande `R-OCI-13`).

### 3.43 Le sol mouillé et les flaques (DEC-334, T-RND-26)

**L'état d'une tuile.** Deux grandeurs en millimètres d'eau, ramenées entre 0 et 1 pour la carte : le
**film** `h` (eau mince sur la surface) et l'**eau stagnante** `S` (eau dans les creux). Au pas météo :

| Phase | Loi | Défaut et source |
|-------|-----|------------------|
| pluie | `h` monte du taux de pluie (mm/h) jusqu'au film saturé `h_sat` ; l'excès part dans `S` | `h_sat = weather.wet.saturated_film_mm` = 0,47 mm : épaisseur évaporée d'une chaussée d'essai mouillée (FHWA-RD-87-105, 1988, figure 27 : 0,467 mm en 46 min) |
| fin de la pluie, ruissellement | `S` perd la part qui s'écoule pendant `weather.runoff_minutes` | 5 min : durée typique de l'écoulement après la pluie, de 0 à 10 min (FHWA-RD-87-105, conclusion 6) |
| séchage du film | décroissance exponentielle ; la durée `T` pour passer de `h_sat` au seuil de mouillé `h_min` suit le modèle additif de la FHWA ; constante de temps `τ = T / ln(h_sat / h_min)` | `T` = 31,6 min en moyenne (`weather.dry.mean_minutes`), corrigé par les écarts du tableau 24 (`weather.dry.factors` : soleil −17,2 min ciel clair, +11,6 min nuit ou couvert ; vent −11,6 / +11,6 min ; humidité −4,5 / +6,1 min ; température −3,0 / +3,7 min), borné à 3 min au moins (`weather.dry.min_minutes`) (FHWA-RD-87-105, tableaux 24 et 25) ; `h_min = weather.wet.dry_threshold_mm` = 0,05 mm, seuil de mouillé qui réduit l'adhérence (même source) |
| évaporation de l'eau stagnante | `S` baisse de `weather.puddle.evaporation_mm_h` multiplié par `31,6 / T` (le même modèle accélère ou ralentit) | 0,61 mm/h : vitesse d'évaporation mesurée d'un film sur chaussée (FHWA-RD-87-105, figure 27) |
| profondeur d'une flaque pleine | `S` ramené à 1 pour `weather.puddle.full_mm` | 3 mm : dix fois le film d'environ 0,3 mm que le modèle de Gallaway prédit sous une pluie modérée ([W17]) ; inférence d'échelle, réglage d'auteur |

Sources : FHWA, *Wet Weather Exposure Measures*, FHWA-RD-87-105, février 1988,
https://rosap.ntl.bts.gov/view/dot/897/dot_897_DS1.pdf (extrait lu le 2026-12-18, [W16]) ; « Prediction of
pavement water film depth and estimation of critical rainfall conditions », 2025,
https://pmc.ncbi.nlm.nih.gov/articles/PMC11825053/ (extrait lu le 2026-12-18, [W17]). La FHWA note qu'un
modèle d'évaporation de bac ne prédit pas le séchage d'une chaussée : nous prenons donc son modèle mesuré.

Le sol sèche donc avec le temps (DEC-334), plus vite au soleil et au vent, et deux rues n'ont pas la même
humidité si l'averse n'est passée que sur l'une ([W8] : « les surfaces sèchent à des vitesses
différentes »). La mire `drying-street` vérifie la courbe contre le tableau 25 de la FHWA.

**Le pixel.** La fonction Slang `wetness_at(position, normale, matière) -> Wetness { mouillé, flaque,
normale_ondes }` (le seul `wetness_at` du moteur ; la requête processeur des valeurs d'une tuile s'appelle
`ground_water_at`, §4.3) de `weather` donne à l'évaluation des matières de `015` :

| Terme | Calcul |
|-------|--------|
| mouillé | film `h / h_sat` de la tuile (bilinéaire) × abri (carte du dessus, filtrée sur 3 × 3 texels) × orientation (une face vers le haut prend toute la pluie ; une face verticale en prend selon le vent) |
| flaque | pour les faces vers le haut : `lissage(S − bruit_de_flaque(position) − hauteur_de_la_matière)` ; l'eau remplit d'abord les creux |
| ondes | normale animée d'une texture d'anneaux (256 × 256 RG8, générée par nous au chargement), seulement sous la pluie |

La **réponse** de la matière (diffus assombri selon la porosité, rugosité vers le lisse, normale aplatie
sous la flaque, couche d'eau à Fresnel) est le vernis d'eau de `015` (T-RND-26). **source** des règles :
Lagarde, « Water drop 2b — Dynamic rain and its effects » et « Water drop 3a, 3b — Physically based wet
surfaces » (2013, https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces,
lu le 2026-12-18, [W6]) ; « l'eau s'accumule d'abord dans les creux » (fxguide, 2013, cité dans la même
recherche). Le coût d'une texture d'anneaux de 256 texels est de l'ordre de 0,14 ms dans un article de
2026 (Sarkosh, https://csarko.sh/research/photorealistic-rain-for-browser-games, **source faible**, à
mesurer).

**Brevet US 10,685,152 B2 (Take-Two, accordé le 2020-06-16).** Sa revendication 1 simule l'écoulement de
fluides épars sur une surface 2D partagée en cellules, avec un vecteur de gravité par cellule et des
échanges entre cellules voisines, puis traduit la quantité de fluide en aspect (**source** : revendication 1,
https://patents.justia.com/patent/10685152, lue le 2026-12-18). Notre voie : aucune simulation
d'écoulement ; l'eau d'une tuile ne passe jamais à une voisine ; aucune gravité par cellule ; la flaque
naît d'un seuil sur la hauteur de la matière.

**Brevet US 11,534,688 B2 (Take-Two, accordé le 2022-12-27).** Sa revendication 1 garde, pour un lieu loin
de la caméra, **la trace des marques laissées par les personnages**, puis met à jour une carte de traces
quand la caméra s'approche (**source** : revendication 1, https://patents.justia.com/patent/11534688, lue
le 2026-12-18). Notre voie : l'humidité d'une tuile évolue **partout** par la pluie et le séchage, au pas
du monde ; aucune marque de personnage n'est gardée ni rejouée. Les traces dans la neige et la boue sont
de P6 : la demande `R-OCI-14` lui transmet cette voie à éviter.

### 3.43 bis La neige au sol (DEC-351, `030` R-TV-19)

DEC-351 : la neige au sol vit dans la météo, avec le sol mouillé, **dès P3** ; le terrain la lit à sa
résolution. Ce design possède l'accumulation, la fonte, la persistance et la requête ; `030` garde
seulement les traces du champ de contact.

**L'état.** Un second enregistrement par tuile, `GroundTile` (8 octets, quatre demi-flottants) :
équivalent en eau de la neige `E` (mm), âge de la neige (h), température de l'air (°C), réserve. La
température vient du climat (`WeatherClimate::air_temperature_c`) et des régions ; une cellule peut la
baisser pendant sa vie (réglage de la cellule).

| Phase | Loi | Défaut et source |
|-------|-----|------------------|
| chute | si la sorte de précipitation de la tuile est `snow`, `E` monte du taux de précipitation (mm/h d'eau) | taux de la tuile (§3.40) |
| épaisseur | `épaisseur = E / ρ` | `ρ = weather.snow.density_kg_m3` = 140 kg/m³, densité de neige fraîche prise par Senese et coll. (*The Cryosphere* 8, 2014, https://tc.copernicus.org/articles/8/1921/2014/tc-8-1921-2014.pdf, lu le 2026-12-18, [W21]) ; le tassement n'est pas modélisé en P3 (dit) |
| fonte | modèle degré-jour : `fonte = f_m · max(0, T − T₀)` mm par jour, prise sur `E` ; l'eau de fonte entre dans le film `h` et l'eau stagnante `S` (§3.43) : la neige qui fond mouille le sol | `f_m = weather.snow.melt_mm_per_day_c` = 4,2 mm d⁻¹ °C⁻¹ (neige saisonnière, Weissfluhjoch, 28 saisons, de Quervain 1979, cité par Braithwaite 2008 et dans Hock 2003, plage 2,5 à 11,6) ; `T₀ = weather.snow.melt_threshold_c` = 0 °C, seuil le plus courant (Hock, *Journal of Hydrology* 282, 2003, doi 10.1016/S0022-1694(03)00257-9, [W22]) |
| pluie sur la neige | la pluie entre dans `h` et `S` ; elle ne fond pas la neige en P3 (dit) | — |
| persistance | `GroundTile` est sauvé avec la scène, comme l'humidité (§3.40) | — |

**La requête processeur.** `WeatherQueries::snow_cover_at(at: DVec2) -> SnowCover { depth_m,
water_equivalent_mm, age_h }` : valeurs de la tuile, bilinéaires, sans verrou (emplacements de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`).

**La requête de la carte.** Fonction Slang `snow_at(position, normale) -> SnowSample { depth_m, cover,
wetness }`, lue à la résolution de l'appelant (sommet ou pixel du terrain de `030`) :
`depth_m` = épaisseur de la tuile (bilinéaire) × abri (carte du dessus, §3.42 : rien sous un toit) ×
`max(0, n · haut)` (la neige tombe à la verticale : le flux reçu par une surface suit le cosinus de sa
pente, règle géométrique) ; `cover` = part couverte, rampe sur `weather.snow.full_cover_m` ; `wetness` =
eau de fonte du film. La fenêtre de la carte porte `GroundTile` dans une seconde texture RGBA16F de
64 × 64 (32 Kio), envoyée comme la première, seulement pour les tuiles changées.

**Sans coût quand rien ne change.** Une tuile sans neige ou gelée sans chute n'évolue pas ; une tuile
enneigée qui fond est active au pas météo, comme une tuile humide (`OCI-INV-11`).

**Ce que voit le joueur.** Une averse de neige blanchit les toits et les pentes douces ; les surfaces
abritées restent sombres ; le redoux mouille la rue sous la neige qui fond ; les traces des pas sont
celles de `030`, écrites par-dessus `snow_at`.

### 3.44 La brume et le rideau de pluie

La pluie d'une tuile ajoute au milieu une brume (extinction et diffusion de type Mie) d'extinction
`σ = a · R^b` km⁻¹, `R` en mm/h, avec `a = weather.rain_fog.coefficient_per_km` = 0,25 et
`b = weather.rain_fog.exponent` = 0,63 : valeurs médianes pour la pluie non orographique (Atlas, « Optical
Extinction by Rainfall », *Journal of Meteorology* 10, 1953, doi 10.1175/1520-0469(1953)010<0486:OEBR>2.0.CO;2,
lu le 2026-12-18, [W18]). Proche, le volume de froxels la porte (§3.48) ; loin, le
rideau de pluie sous la couche la porte (§3.37). Les gouttes et les éclaboussures sont des particules de
`026`, qui lisent le taux, le vent et la carte du dessus.

### 3.45 Les orages et l'arc-en-ciel

**L'éclair.** Une cellule de sorte orageuse tire ses éclairs par un tirage déterministe (graine, temps
daté), au rythme de sa fréquence. Chaque éclair est un événement `weather.lightning { position, début,
énergie, graine }`. Il allume :

| Effet | Qui le fait |
|-------|-------------|
| la lueur dans le nuage | ce design : un terme d'émission dans la marche, centré sur l'éclair, pendant `weather.lightning.flash_ms` |
| la lumière sur la scène | `015` : une lumière ponctuelle de l'arbre de lumières (DEC-350), sur la même courbe (demande `R-OCI-8`) |
| le trait de l'éclair | `026` : un ruban lumineux déterministe d'après la graine |
| le tonnerre | `020` : un son daté d'après la distance |

**L'arc-en-ciel.** Option `sky.rainbow.enabled` (actif aux niveaux haut et au-dessus, à mesurer). La brume
de pluie prend une **table de phase des gouttes d'eau**, calculée hors du moteur par la théorie de Mie
pour des gouttes de l'ordre du millimètre, comme les phases des aérosols (§3.23, [S6]). L'arc apparaît de
lui-même, à l'opposé du soleil, là où il pleut et où le soleil éclaire (**inférence** ; banc `B-oci-13`,
mire `rainbow`). Rockstar annonce des arcs-en-ciel « dans les bonnes conditions de lumière » ([W7]) ; la
technique de Rockstar n'est pas publiée.
