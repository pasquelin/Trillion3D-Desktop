# Ombres, ciel et image — 3.22 à 3.31 Le ciel, l'atmosphère, les astres et la lumière du ciel (partie 4/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Module `sky`, crate `t3dd_sky`. Sources propres : spec `001` §4.5, §4.12 ; étude
`004-etudes-…-ciel-atmosphere-et-nuages.md` §2 à §5 ; Hillaire, « A Scalable and Production Ready Sky
and Atmosphere Rendering Technique », EGSR 2020 ([S1] ; texte lu par extrait sur
https://diglib.eg.org/server/api/core/bitstreams/f17c98cb-60c8-4a58-b459-181dd009ef4e/content le
2026-12-18, [W1]) ; Hillaire, Frostbite 2016 ([S2]) ; Bruneton et Neyret 2008 ([S3], code BSD-3).
Règle DEC-071 : nous écrivons d'après les articles, jamais d'après le code d'exemple d'Epic ([S4]).

### 3.22 Ce que le ciel fait mieux

| Unreal fait (`001` §4.5) | Nous faisons | Gain attendu | Banc |
|--------------------------|--------------|--------------|------|
| table de vue (192 × 104) tournée selon l'avant de la caméra, refaite **à chaque image et par vue** | table en azimut du monde, refaite seulement quand le soleil change de pas, l'altitude de palier ou le milieu de version | tourner ou déplacer la caméra à l'horizontale ne coûte aucune passe | `B-oci-5`, `B-oci-1` |
| volume de perspective aérienne collé au tronc de la caméra, 32 × 32 × 8 à 32 tranches linéaires sur 96 km, début à 100 m, refait à chaque image | table du voile lointain en direction du monde × distance non linéaire, portée tirée de la visibilité ; raccord exact avec le voile proche | aucune bande, aucun proche sans voile, aucune passe à l'arrêt | `B-oci-6` |
| teinte du soleil calculée sur le processeur depuis 500 m, une valeur par scène (`CL-18`) | transmittance du soleil lue par pixel, trois canaux | sommet et vallée ont leur couleur de coucher de soleil | `B-oci-5`, mire `sunset-altitude` |
| transmittance du ciel en niveaux de gris | trois canaux | lune et étoiles rougies près de l'horizon | mire `moonrise` |
| deux lumières d'atmosphère au plus, ni lune, ni étoiles, ni heure (`IMG-F7`) | soleil, lune, `sky.lights.max` autres ; étoiles et Voie lactée à nous ; heure, date et lieu | une nuit étoilée et deux soleils sans détour | essais `three_suns_are_drawn`, `night_sky_has_moon_and_stars` |
| capture de la lumière du ciel : cycle de 16 images **sans test de changement**, ou capture figée qui ne suit pas le ciel | capture au seuil, répartie, double tampon | ciel immobile : aucune capture ; ciel qui change : la lumière suit | `B-oci-5` |
| un facteur manuel pour accorder brouillard et atmosphère (`CL-8`) | un seul milieu | un seul voile | `B-oci-14` |

### 3.23 Le milieu unique (Q-8, EX-10, DEC-326 Q-8)

**Une description.** La ressource de scène `SkyMedium` décrit tout ce qui diffuse ou absorbe la lumière
entre le sol et l'espace. Le brouillard de hauteur n'est plus un composant à part : c'est une couche du
milieu. Le voile lointain, le brouillard de hauteur et le volume de froxels lisent **la même** densité et
la même phase.

| Couche du milieu | Paramètres | Défaut (Terre) et source |
|------------------|------------|--------------------------|
| planète | rayon du sol, altitude du sommet, albédo du sol | 6 360 km, 60 km, 0,3 ; **source** : Hillaire 2020 §4 et Bruneton 2008 (valeurs à recopier de l'article par le lot L6) |
| air (Rayleigh) | coefficient de diffusion RGB, échelle de hauteur | (5,802 ; 13,558 ; 33,1) × 10⁻⁶ m⁻¹, 8 km ; **source** : Hillaire 2020 §4 (à vérifier par le lot L7) |
| aérosols (Mie) | diffusion, absorption, échelle de hauteur, phase | 3,996 × 10⁻⁶ m⁻¹, 4,40 × 10⁻⁶ m⁻¹, 1,2 km, Henyey-Greenstein g = 0,8 ; **source** : idem |
| ozone | absorption RGB, centre et largeur de la tente | (0,650 ; 1,881 ; 0,085) × 10⁻⁶ m⁻¹, 25 km, 30 km ; **source** : idem |
| brouillard de hauteur | deux couches exponentielles : densité au niveau de base, hauteur de base, chute par mètre, albédo, phase | densité 0 par défaut (aucun brouillard dans un projet neuf), à régler par scène |
| brume de pluie | densité ajoutée par la précipitation d'une tuile météo | lue dans le champ météo (§3.44), proche seulement |
| volumes locaux | boîtes, ellipsoïdes, textures de densité | `fog_volume` (§3.49) |

**Les phases.** Une phase par couche : Henyey-Greenstein (g) ou **table de phase** précalculée par la
théorie de Mie à partir d'une loi de tailles de particules (`sky.medium.mie_phase = table`). **source** :
Schneegans et coll., « Physically Based Real-Time Rendering of Atmospheres using Mie Theory »,
Eurographics 2024 ([S6]) : la phase par la théorie de Mie rend un ciel « plus réaliste aussi pour notre
propre atmosphère », à vitesse comparable ; le code de CosmoScout VR est sous MIT ([S8]). La table est
calculée **hors du moteur**, à la cuisson du milieu (P4) ; en P3, un milieu en porte une seule, chargée.
Gain : brume de mer, poussière du désert, planète étrangère, sans phase réglée à la main. Banc `B-oci-5`
(erreur contre le modèle de Prague, [S9], utilisé comme étalon seulement).

**La version.** `SkyMedium` porte un numéro de version monté à chaque écriture (détection de changement
de l'ECS). Aucune somme de contrôle à recalculer chaque image.

**Les préréglages.** `earth_clear`, `earth_hazy`, `sea_mist`, `desert_dust`, `mars_like`, `none`. Chacun
est un fichier de données à nous, cuit comme un asset. `none` éteint l'atmosphère (ciel noir, voile
nul) : utile pour l'intérieur et l'espace.

### 3.24 Les tables du milieu (EX-9, DEC-331)

| Table | Taille | Format | Indexée par | Refaite quand |
|-------|--------|--------|-------------|---------------|
| transmittance | `sky.tables.transmittance_size` (256 × 64) | RGBA16F | altitude, cosinus de l'angle zénithal | la version du milieu change |
| diffusion multiple | `sky.tables.multiscatter_size` (32 × 32) | RGBA16F | altitude, cosinus de l'angle du soleil | la version du milieu change |
| phase de Mie (option) | 512 × 1 par couche | RGBA16F | angle de diffusion | au chargement du milieu |

**D'un coup, au seuil.** Les deux tables se refont dans la même image, dans la section `Scene`
(DEC-331 : « les tables du ciel se recalculent d'un coup au seuil »). **source** du coût : Hillaire,
EGSR 2020, 0,31 ms en 720p sur GTX 1080, cité par DEC-331. Frostbite 2016 répartissait la mise à jour
sur 19 images (3,50 → 0,22 ms par image, Xbox One, [S2] diapositive 21) ; DEC-331 l'écarte parce que
répartir retarde les reflets. La diffusion multiple suit l'approximation de l'article de 2020 (diffusion
d'ordre infini par une série géométrique, sans table à quatre dimensions).

**Asynchrone.** Les deux passes sont `async_candidate` : la politique mesurée de `012` décide si elles
recouvrent la géométrie.

### 3.25 La table de vue du ciel en azimut du monde (EX-9, Q-6, IMG-F3)

**Ce qu'elle stocke.** La luminance du ciel lointain, sans disque solaire, pour chaque direction vue de
la caméra. **source** : Hillaire 2020 §5.3 ([W1]) : table en latitude et longitude, « orientée selon la
verticale locale de la caméra », l'horizon restant une ligne horizontale ; latitude non linéaire pour
serrer les texels près de l'horizon ; contribution de plusieurs soleils possible ; diapositive 16 du
cours de 2020.

**Notre indexation.** Deux modes, tous deux **indépendants de l'orientation de la caméra** :

| Mode (`sky.tables.sky_view_mode`) | Longitude | Quand | Source |
|-----------------------------------|-----------|-------|--------|
| `sun_relative` | écart d'azimut au soleil, plié par symétrie sur 180° | une seule lumière d'atmosphère au-dessus de l'horizon (le jour, sans lune visible) | la figure 4 de l'article montre la direction du soleil sur un bord de la table : le ciel est symétrique autour du plan vertical du soleil ([W1]) |
| `world` | azimut du monde sur 360° | plusieurs lumières d'atmosphère au-dessus de l'horizon (lune visible, plusieurs soleils) | une implémentation ouverte de l'article conseille une paramétrisation uniforme en azimut pour plusieurs lumières (JolifantoBambla, *webgpu-sky-atmosphere*, README, https://github.com/JolifantoBambla/webgpu-sky-atmosphere, lu le 2026-12-18, [W2]) |

Le passage d'un mode à l'autre se fait à la recompilation de la table, au seuil, sans fondu visible : les
deux modes donnent la même luminance à la résolution près. La latitude est pliée à l'horizon en racine
carrée, comme l'article. Taille `sky.tables.sky_view_size` : 256 × 128 par défaut ; en mode
`sun_relative`, la largeur couvre 180° (0,7° par texel, plus fin que les 192 texels sur 180° de
l'article) ; en mode `world`, 360° (1,4° par texel). Conséquence (**inférence**) : la table ne dépend ni
de l'orientation ni de la position horizontale de la caméra ; seulement de son **altitude**, des
**directions** des lumières d'atmosphère et du **milieu**. Unreal, lui, tourne sa table selon l'avant de
la caméra et la refait à chaque image (`001` §4.5).

**Les seuils (DEC-294 (3), Q-6).** La table se refait, d'un coup, quand :

| Fait | Réglage | Défaut |
|------|---------|--------|
| une lumière d'atmosphère a changé de pas de direction | `sky.recompute.sun_step_deg` | 0,1° (à mesurer `B-oci-5`) |
| l'altitude de la caméra a changé de palier | `sky.recompute.altitude_step_m` | 50 m |
| la version du milieu a changé | — | toute écriture |
| la couverture moyenne de la brume de pluie au-dessus de la caméra a changé | `sky.recompute.haze_step` | 0,02 |

Sinon : **aucune passe**. Le soleil d'un cycle jour-nuit en temps réel avance de 360° en 24 h, soit
0,1° en 24 s : une table toutes les 24 secondes (calcul). Un cycle accéléré à 1 min par jour en refait
une par 17 ms, environ une par image à 60 Hz : le coût suit alors celui d'Unreal, sans le dépasser.

**Vue de l'espace.** Au-dessus du sommet du milieu, la table n'est plus valide : le ciel s'intègre par
pixel, comme dans l'article. Le passage se fait par fondu sur `sky.space.blend_m` mètres.

**Rotation libre, essai.** `sky_view_table_is_rotation_free` : tourner la caméra de 360° pendant 120
images sans changer d'altitude enregistre **zéro** passe de table.

### 3.26 La table du voile lointain (EX-10, CL-7, IMG-F8)

**Ce qu'elle stocke.** Pour chaque direction du monde (azimut × latitude non linéaire) et chaque
distance, la lumière diffusée entre la caméra et ce point, et la transmittance en trois canaux.

| Table | Taille | Format |
|-------|--------|--------|
| lumière diffusée | `sky.aerial.size` : 64 × 32 × 32 (azimut × latitude × distance) | RGBA16F (A : distance de la tranche) |
| transmittance | même taille | RGB10A2 |

**Les tranches.** Réparties au carré de la distance (serrées près de la caméra), de 0 à la portée `D`.
`D = min(sky.aerial.max_distance_m, distance où la transmittance horizontale passe sous 1/256)`.
Un monde de 2 km et un monde de 2 000 km n'ont donc pas les mêmes tranches (Unreal : 96 km fixes,
`CL-7`). La transmittance horizontale se lit dans la table de transmittance au chargement du milieu.

**Pourquoi la table ne tourne pas avec la caméra.** Le milieu est stratifié en altitude : il ne varie
pas à l'horizontale, sauf les volumes locaux et la brume de pluie, qui sont portés par le voile proche
(§3.47). La table dépend donc des mêmes faits que la table de vue, et se refait avec elle (**inférence** ;
`B-oci-6` mesure l'erreur contre l'intégration par pixel).

**Le raccord avec le voile proche.** Le volume de froxels couvre `[0 ; D_f]`. Pour un point à la
distance `d > D_f`, la lumière diffusée totale est
`L = L_froxel(0, D_f) + T_froxel(0, D_f) · (L_tab(0, d) − L_tab(0, D_f)) / T_tab(0, D_f)` et la
transmittance `T = T_froxel(0, D_f) · T_tab(0, d) / T_tab(0, D_f)`. Les deux voiles décrivent le même
milieu : rien n'est compté deux fois (DEC-326 Q-8). Sans `fog_volume`, `D_f = 0` et la table seule
donne le voile, brouillard de hauteur compris (**inférence**, `B-oci-14`).

### 3.27 Le soleil et sa lumière (CL-18, DEC-349)

**Qui possède le soleil.** DEC-349 : ce design possède le soleil (direction, diamètre, éclairement hors
atmosphère, nombre de soleils). Le composant `CelestialLight`, défini dans `t3dd_sky` (§4.2) et importé de là par `015`, le porte, sur une lumière
directionnelle ; `sky.lights.max` borne le nombre de soleils de plus. `015` lit ces valeurs pour sa lumière
directe et n'a plus ni sorte de lumière « soleil » ni capacité de soleils à lui. `CelestialLight` donne
l'éclairement **hors atmosphère** ; la transmittance de l'air (et des nuages) s'applique **une seule fois**,
par pixel, dans `shadow_visibility` (§3.10, étape 5) ; `015` ne l'applique pas.

**La transmittance par pixel.** La lumière d'atmosphère garde son éclairement **hors atmosphère**. La
fonction `atmosphere_light_transmittance(position, light)` lit la table de transmittance à l'altitude
du point, dans la direction de la lumière : une lecture de texture, trois canaux. Elle entre dans la
fonction de visibilité (§3.10, étape 5). **source** : Frostbite applique la transmittance par pixel au
soleil ; sans elle, le disque est trop clair ([S2], diapositives 24 et 25) ; Hillaire 2020 l'offre en
option (diapositives de 2020, « Atmosphere per-pixel shadow »). Unreal la calcule sur le processeur,
une fois par scène, depuis 500 m (`CL-18`).

**Le disque.** Luminance tirée de l'éclairement et de l'angle solide du disque
(`sky.sun.angular_diameter_deg`, 0,533° par défaut : diamètre apparent moyen du Soleil, de 31,6′ à 32,7′ selon la saison). Assombrissement du
bord selon Hestroffer et Magnan (1998), tel que Frostbite l'emploie (**source** : [S2], diapositive 57).
Le disque est composé sur les pixels du ciel, après la table de vue, multiplié par la transmittance RGB
de la direction.

### 3.28 La lune, les étoiles, la Voie lactée et la nuit (IMG-F7, DEC-335, DEC-146 (2))

| Élément | Ce que fait le moteur | Données | Source |
|---------|----------------------|---------|--------|
| lune | sphère éclairée par le soleil : la phase vient de la géométrie soleil-lune-observateur ; diamètre angulaire `sky.moon.angular_diameter_deg` (0,518° : diamètre apparent moyen de la Lune) ; seconde lumière d'atmosphère, éclairement tiré de la phase ; éclat de terre en option | albédo **procédural** à nous (cratères par bruit) tant qu'une carte du domaine public n'est pas lue et admise | Frostbite : rayon angulaire 0,24 à 0,28°, luminance d'environ 2 500 cd/m² ([S2], diapositive 58) ; Jensen et coll., « A Physically-Based Night Sky Model », SIGGRAPH 2001 ([S10]) |
| étoiles | champ **calculé** : position par hachage sur la sphère, magnitude tirée d'une loi de puissance, couleur par température ; points d'un pixel à l'échelle de l'écran, transmittance RGB de l'air appliquée | aucune donnée ; un catalogue n'entre qu'avec une licence admise (DEC-335) | DEC-335 : « étoiles calculées en attendant » |
| Voie lactée | bande procédurale à nous dans le repère galactique | aucune donnée | DEC-146 (2) |
| lumière du ciel nocturne | lueur de l'air et lumière zodiacale en option, constantes réglables | — | Jensen 2001 ([S10]) |
| autres soleils | jusqu'à `sky.lights.max` lumières d'atmosphère de plus, chacune dans la table de vue | — | Hillaire 2020 (plusieurs soleils) |

**Licences des données (DEC-335).** Sont admises : domaine public, CC0, CC BY, MIT. Refusées : « non
commercial », « partage à l'identique ». Gaia DR3 est refusé tant que la contradiction de licence n'est
pas levée ([S11]). Le banc `B-oci-11` lit les licences candidates (carte lunaire publiée par la NASA,
catalogue d'étoiles brillantes) ; aucune n'entre avant sa lecture.

**Composition.** Lune, étoiles et Voie lactée sont dessinées **derrière** l'atmosphère, sur les pixels du
ciel, multipliées par la transmittance RGB de leur direction, puis la table de vue s'ajoute. Une étoile
basse rougit ; la lune se lève orange (mire `moonrise`).

### 3.29 L'heure, la date et le lieu

**Le composant.** `CelestialClock` porte la date et l'heure du monde (UTC), la latitude, la longitude,
l'échelle du temps céleste, et un mode : `astronomical` (directions calculées) ou `manual` (directions
posées par l'auteur ou par commande).

**Le calcul.** Les directions du soleil et de la lune se calculent sur le processeur, une fois par pas du
monde où l'heure change, par des formules d'astronomie de position publiques (Meeus, *Astronomical
Algorithms* ; NOAA, calculateur solaire, https://gml.noaa.gov/grad/solcalc/, **non relu ici** : à vérifier
par le lot L8). Une formule n'appartient à personne ; le code est à nous. Précision visée : 0,01° pour
le soleil, 0,1° pour la lune (à vérifier par le lot L8 sur des éphémérides publiques, par l'essai
`ephemeris_matches_published_positions`).

**La date pour les autres.** `sky.time.get` rend aussi le jour de l'année ; la constante d'image
`celestial_day_of_year` le porte en Slang (`030` R-TV-4 (3) : saisons de la végétation).

**Déterminisme.** L'heure du monde vient du temps simulé (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : deux machines au même pas ont le
même ciel (T-MON-13).

**Ce que le cycle coûte.** La direction quantifiée (§3.25) borne les recalculs. Les ombres du soleil
suivent leur propre pas (§3.14).

### 3.30 La lumière du ciel pour la lumière indirecte (Q-13, DEC-326 Q-13, DEC-331)

**Ce que le ciel donne.**

| Sortie | Format | Lue par |
|--------|--------|---------|
| neuf coefficients d'harmoniques sphériques par canal (diffus) | tampon de 27 flottants | `lumiere-indirecte`, `fog_volume` (ambiance), `clouds` |
| cube filtré par rugosité (spéculaire) | `sky.ambient.capture_size` (64 à 256) × 6 faces, niveaux de réduction, RGBA16F | `lumiere-indirecte`, `transparency` |
| occlusion du ciel par les nuages | comprise dans la capture (les couches de nuages y sont dessinées) | idem |

**Ce qui est capturé.** La table de vue, les couches de nuages, la lune, les étoiles, **sans** le disque
solaire (**source** : Frostbite capture le ciel sans le disque solaire, [S2], diapositives 20 et 60). Le
sol sous l'horizon prend l'albédo du milieu multiplié par la lumière qui l'atteint (option
`sky.ambient.lower_hemisphere = ground_albedo` ; `black` en option, comme le défaut d'Unreal).

**Quand.** Au seuil seulement (DEC-326 Q-13) : la capture repart quand la table de vue ou une couche de
nuages a changé de version **et** que l'écart estimé de luminance dépasse `sky.ambient.threshold` (2 % par
défaut, à mesurer). L'écart s'estime sur le processeur à partir des faits (pas du soleil, version de la
couverture), sans lecture de la carte.

**Répartie, en double tampon (DEC-331).** Une capture se fait sur `sky.light.spread_images` images (6
par défaut) : une face par image, puis le filtrage et les harmoniques. Le résultat neuf se mêle à
l'ancien sur `sky.ambient.blend_images` images. Rien ne fige le moteur pendant une capture (leçon D-38 de
Trillion3D : « boucle d'images bloquée par une capture de ciel »). Le premier chargement capture tout
dans l'image, hors de la frame, pendant la porte de chargement.

**Ciel figé.** `sky.mode = baked` : la capture se fait au chargement, une fois, et les tables ne bougent
plus. DEC-294 (7) range l'éclairage précalculé derrière l'interface de la lumière indirecte ; ce mode
donne à cette interface les mêmes sorties, sans aucune passe.

### 3.30 bis Ce que la lumière indirecte reçoit, et ce qu'elle ne reçoit pas

| Elle reçoit | Elle ne reçoit pas |
|-------------|--------------------|
| la lumière du ciel (harmoniques, cube filtré) avec sa version, et l'événement `sky.ambient_captured` | une capture à chaque image : seulement au seuil |
| l'occlusion du ciel par les nuages, comprise dans la capture | une carte d'occlusion des nuages à part (Unreal en fait une de 2 048 texels, `001` §4.6) |
| la visibilité unique des lumières (§3.10), pour ses propres rayons d'ombre si elle en a | une carte vue d'en haut de la lumière réfléchie par le sol (brevet US 12,263,404, `R-OCI-13`) |
| l'état d'exposition (§3.58), pour pré-exposer ce qu'elle écrit | une exposition relue par le processeur |

Le précalcul de la lumière (DEC-294 (7)) passe par l'interface de `lumiere-indirecte` ; le mode `baked`
du ciel (§3.30) lui donne des sorties stables, sans passe.

### 3.31 Les vues multiples et les sorties multiples (Q-5)

| Chose | Partagée ou par vue | Règle |
|-------|---------------------|-------|
| tables du milieu | partagées par appareil | une fois par version |
| table de vue, table du voile lointain | partagées par **palier d'altitude** | au plus `sky.views.max_altitude_buckets` (4) paliers vivants ; deux vues au même palier lisent la même table |
| capture de la lumière du ciel | partagée | une par scène, centrée sur la caméra principale |
| composition du ciel et du voile | par vue | section `Atmosphere` |

Les tables vivent hors du graphe, dans le module, et entrent dans chaque contribution comme
**importations à version** (`ImportedTexture::Fixed` et `VersionCell`, `012`). Elles sont écrites par
la section `Scene` de la première sortie qui demande la nouvelle version dans une image ; les autres
sorties les importent en lecture. `014` interdit qu'une passe **de vue** écrive une importation ; la
section `Scene` n'est pas une section de vue. `R-OCI-4` demande à `014` de l'écrire dans son texte.

**Coût par vue, à l'arrêt.** Zéro pour les tables. La composition de la vue s'éteint avec l'interrupteur
de vue (`014` §3.17) quand ses faits n'ont pas bougé.

### 3.31 bis Les passes du ciel, une par une

| Passe | Lancement | Lit | Écrit | Coût visé (à mesurer `B-oci-5`) |
|-------|-----------|-----|-------|---------------------------------|
| `sky_transmittance` | calcul, un fil par texel de la table (256 × 64) ; `sky.tables.samples` pas par rayon | milieu (constantes) | table de transmittance | une fois par version du milieu |
| `sky_multiscatter` | calcul, un groupe par texel (32 × 32), 64 directions réparties sur la sphère par groupe, réduction en mémoire partagée | transmittance, milieu | table de diffusion multiple | une fois par version du milieu |
| `sky_view` | calcul, un fil par texel (256 × 128) | transmittance, diffusion multiple, directions des lumières, altitude | table de vue du palier | au seuil |
| `sky_far_veil` | calcul, un fil par colonne (64 × 32), marche le long des 32 tranches en accumulant | idem | lumière diffusée et transmittance du voile lointain | au seuil |
| `atmosphere_compose` | plein écran, un fil par pixel de rendu | profondeur, tables, voile proche, nuages, astres | couleur de scène (ciel sur les pixels lointains, voile sur les opaques) | à chaque image où la vue tourne |
| `sky_ambient_capture_face` | rendu d'une face du cube (64 à 256 de côté) | tables, table lointaine des nuages, astres | une face du cube neuf | une face par image pendant une capture |
| `sky_ambient_filter` | calcul, un niveau de réduction par lancement, filtrage par rugosité | cube neuf | cube filtré neuf | fin de capture |
| `sky_ambient_sh` | calcul, un groupe, réduction | cube neuf | 27 coefficients | fin de capture |

**L'ordre dans `atmosphere_compose`, pour un pixel.** (1) Pixel lointain (profondeur du plan infini) :
étoiles, Voie lactée et lune multipliées par la transmittance RGB de la direction ; puis la table de vue ;
puis le disque du soleil multiplié par sa transmittance ; puis les nuages (lumière et transmittance du
nuage) ; puis le voile des nuages lointains. (2) Pixel opaque : couleur de la surface × transmittance du
voile + lumière du voile (proche et lointain, §3.26), les nuages devant la surface en premier si leur
profondeur moyenne est plus proche. Tout est pré-exposé par `pre_current` (§3.58).

### 3.31 ter Ce que le ciel publie aux autres

| Publication | Forme | Lecteurs |
|-------------|-------|----------|
| directions et éclairements hors atmosphère du soleil, de la lune, des autres lumières d'atmosphère | constantes de l'image | `015` (lumière directe), `shadows` (direction des tranches), `clouds`, `fog_volume` |
| `atmosphere_light_transmittance`, `cloud_transmittance` | fonctions Slang | fonction de visibilité (§3.10) |
| table de vue, voile lointain, `compose_veil` | fonctions Slang et liaisons | `transparency`, `fog_volume`, `clouds` |
| lumière du ciel (harmoniques, cube) | tampon et texture, avec leur version | `lumiere-indirecte`, `fog_volume`, `transparency` |
| heure, date, lieu | requête et événement `sky.time_changed` | jeu, `weather` (élévation du soleil pour le séchage), éclairage public d'une ville (jeu) |

### 3.31 quater Cas limites du ciel

| Cas | Ce qui se passe |
|-----|-----------------|
| caméra sous le sol de la planète (souterrain) | le ciel n'est pas vu ; les tables ne sont pas refaites ; le voile suit le milieu à l'altitude de la caméra, bornée au sol |
| caméra au-dessus du sommet du milieu | intégration par pixel, fondu sur `sky.space.blend_m` (§3.25) |
| soleil sous l'horizon | la lune devient la lumière principale si elle est levée ; la table passe en mode `world` si les deux sont levés ; la nuit garde la lueur de l'air |
| milieu `none` | aucune table ; ciel noir ; seules les étoiles et le disque du soleil sont dessinés |
| changement de milieu par commande pendant une capture | la capture en cours se termine sur l'ancien milieu, puis repart ; aucune image figée |
| un monde à l'échelle d'une maquette (1 m = 1 km) | l'échelle du milieu est un champ du préréglage ; la portée du voile lointain suit (§3.26) |
| éclipse de soleil ou de lune | non traitée en P3 : la lune passe devant le disque sans assombrir le milieu ; la méthode publiée (Schneegans et coll., Eurographics 2025, [S7] : 0,048 à 0,33 ms selon la carte) entre plus tard, sans changer les tables |
| réfraction de l'air à l'horizon (soleil aplati au coucher) | non traitée en P3 ; même source ([S7]) ; l'option se pose dans la table de transmittance, sans passe de plus |
| planète vue de l'espace avec son terminateur | intégration par pixel (§3.25) et ombre de la planète dans la marche ; à vérifier par le lot L7 sur la mire `planet-from-orbit` (`B-oci-5`) |
| deux sorties à deux altitudes très différentes (avion et sol, écran partagé) | deux paliers d'altitude vivants ; au-delà de `sky.views.max_altitude_buckets`, le palier le plus proche sert, dit |
