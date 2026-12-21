# Ombres, ciel et image — 13. Écarts, demandes, risques, questions ; 14. Découpage en lots (partie 11/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Raison | Coût |
|-------|--------|------|
| un design pour trois sujets du brief (`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`) | DEC-323 : une spec, un design au format de P1, tête et parties ; la spec d'entrée couvre les trois | aucun : chaque sujet garde ses sections, ses modules et ses lots |
| cinq crates neuves (`t3dd_weather`, `t3dd_fog_volume`, `t3dd_clouds_volume`, `t3dd_transparency`, `t3dd_camera_effects`) | une crate porte un module (DEC-101) ; **accordé par DEC-348** | cinq manifestes ; l'agent qui conduit met à jour la table de `16-decoupage-en-crates.md` |
| la météo entre en P3 | DEC-334 la place « dans le ciel de P3 » ; l'étude de `026` la rangeait en P6 | trois lots de plus (L11 à L13) |
| la lumière directe de `015` a son design en brouillon (`015-…/016-eclairage-et-matieres-sommaire-et-validation.md`) | la visibilité se branche d'abord sur la lumière simple de `014` (`R-OCI-1`), puis sur l'éclairage de `015`, qui lit `LightId`, `LightShadow` et le soleil d'ici (DEC-349) | les ombres se voient dès L1 |
| cinq niveaux de rendu (`minimal` à `sans plafond`) | T-RND-40 ; **tranché par DEC-348** : cinq niveaux dans toutes les specs, `032` s'aligne, le niveau sans plafond du film reste (DEC-146) | aucun écart restant |

### 13.2 Ce que ce design demande aux autres designs

Chaque demande s'écrit dans le texte du design concerné, sur la branche de son lot (DEC-322). Aucune
demande ne retire une promesse.

| Id | À qui | Demande | Lot qui en a besoin | Sans elle |
|----|-------|---------|---------------------|-----------|
| `R-OCI-1` | `014` | un fichier Slang neuf d'interface de visibilité (`ShadowQuery`, `shadow_visibility`, variante neutre), réservé par `014` §3.21 et écrit par L1 ; `shade_plain` appelle `shadow_visibility` pour le soleil | L1 | les ombres attendent l'éclairage de `015` |
| `R-OCI-2` | `014` | l'ordre des sections devient `… AfterGeometry, Shadows, Lighting, Atmosphere …` (aujourd'hui `Shadows` suit `Lighting`, `014` §3.9) | L1, L5 (côté `024`) ; **accordée par `015`**, qui place son éclairage après `Shadows` | le contact et les vues d'ombre de la vue passent dans `AfterGeometry`, par une ligne de déclaration accordée |
| `R-OCI-3` | `014` | une section `Finish` entre `Resolve` et `Helpers` ; les aides et la grille restent nettes et hors de l'exposition | L17 à L19 | la fin d'image se loge au début de `Helpers` par une ancre |
| `R-OCI-4` | `014` | écrire que la section `Scene` (une fois par sortie) peut écrire des importations à version (tables du ciel, caches d'ombre, fenêtre météo), sous interrupteur du module ; la règle « aucune passe de vue n'écrit une importation » reste | L3, L4, L7, L11 | les caches deviennent des historiques à deux couches : mémoire doublée |
| `R-OCI-5` | `015` | l'évaluation des matières appelle `wetness_at` et applique le vernis d'eau (T-RND-26) | L12 | sol sec malgré la pluie |
| `R-OCI-6` | `015` | dans la table GPU unique des matières (DEC-325 Q-7) : 2 bits de sorte d'ombre, 1 bit « transmet en couleur », 1 bit « reçoit le voile », 2 bits de classe de transparence | L1, L6, L16 | toutes les matières en `complete`, `default` |
| `R-OCI-7` | `015` | l'éclairage des opaques appelle `shadow_visibility` et multiplie par `pre_current` lu dans l'état d'exposition ; la arbre de lumières est lisible par les froxels et les translucides (T-RND-4) | L1, L14, L16, L17 | — |
| `R-OCI-8` | `015` | une lumière éphémère datée (début, courbe, fin) dans l'arbre de lumières (DEC-350), pour l'éclair | L13 | éclair sans lumière sur la scène |
| `R-OCI-9` | `present` | la passe finale reçoit à chaque image `peak_ratio` (marge EDR ou crête sur blanc du papier) ; la valeur `peak_adaptive` s'ajoute au réglage `present.final.tone_curve` (`014` §3.20, validé), défaut `neutral` jusqu'au banc `B-oci-10` (DEC-348) ; la table d'étalonnage de `final_image` est liée par son indice | L18 | `neutral` seule ; crête de `present` seulement |
| `R-OCI-10` | `present` | le bruit de lissage fourni par `final_image` est posé avant la quantification de sortie | L18 | bandes en 8 bits |
| `R-OCI-11` | `014` | une vue `Shadow` accepte un masque de carreaux ; le tramage rejoue chaque dessin par carreau touché, découpé par quatre distances de découpe ; elle porte la caméra de sélection de sa vue principale (`030` R-TV-4 (5)) | L3, L4 | redessin d'une tranche ou d'une case entière à chaque changement |
| `R-OCI-12` | `032` | lire la « vitesse de la couche transparente » (RG16F, facultative) en plus de la couche | L16 | réactivité seule |
| `R-OCI-13` | `lumiere-indirecte` | ne pas faire le rebond du sol par une carte vue d'en haut qui stocke la lumière réfléchie (US 12,263,404) | — | — |
| `R-OCI-14` | P6 (terrain) | les traces dans la neige et la boue évitent la revendication 1 de US 11,534,688 (marques gardées loin de la caméra puis rejouées) | — | — |
| `R-OCI-15` | `026` | les particules lisent le champ météo, le vent et la carte du dessus ; la fumée s'injecte dans le volume milieu ; le ruban d'éclair suit l'événement `weather.lightning` ; les effets transparents passent par `transparency` | L11, L12, L14, L16 | — |
| `R-OCI-16` | `014` | le mode de référence (accumulation) prend, par sous-image, un instant de l'obturateur et un point de pupille fournis par `camera_effects` | L19 | effets de caméra filtrés même en accumulation |
| `R-OCI-17` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | la capacité « ordre de tramage » (groupes d'ordre de tramage de Metal, vues ordonnées de Direct3D 12, verrou de fragment de Vulkan) et son attribut au fragment | L16 | `tile_exact` bloqué, `weighted` partout |
| `R-OCI-18` | `niveaux-de-rendu`, `032` | cinq niveaux (DEC-348) : `032` ajoute sa colonne `minimal` | L0 | — (décision prise) |
| `R-OCI-19` | `020` audio | le tonnerre lit `weather.lightning` | L13 | éclair muet |
| `R-OCI-20` | `present` | la passe finale déclare l'ancre `image_effects_display` entre la courbe de sortie et la fonction de transfert ; vide, la passe reste une seule passe ; pleine, elle se coupe en deux autour des effets (§3.73) | L22 | aucun effet d'utilisateur après la tonalité |
| `R-OCI-21` | `014` | les aides (`Helpers`) appliquent `panini_warp` à leurs sommets, et la sélection au clic son inverse, quand `camera_effects.panini.d > 0` (§3.74) | L22 | aides décalées de leur objet aux bords en Panini |

**Ce que ce design accorde aux autres** : `032` R-U6 (état d'exposition, fait de pose, couche
transparente, profondeur de champ après l'agrandissement) et R-U7 (coupures) ; `014` §3.21 (interface de
visibilité, compteur, sections `Atmosphere` et `Translucent`, carte du dessus) ; `026` T-EFX-4 (carte du
dessus) ; T-MON-13 (météo déterministe, vent unique).

### 13.2 bis Réponses aux demandes de `030` et de `026` adressées à ce design

| Demande | Objet | Réponse | Où, comment |
|---------|-------|---------|-------------|
| `030` R-TV-19 | accumulation de neige au sol dès P3, fonte, persistance, requête processeur et `snow_at` à la résolution du terrain | **accordée** (DEC-351) | §3.43 bis : `GroundTile`, `snow_cover_at`, `snow_at(position, normale)`, fonte au degré-jour, lot L12 ; `030` garde seulement les traces du champ de contact |
| `030` R-TV-10 | le miroir Slang de Philox a un seul propriétaire, la bibliothèque Slang du socle | **accordée** ; DEC-360 : un lot neuf du socle le porte, L10, L11 et L13 en dépendent | §3.34, §3.40, partie 018 §10.1 : bruits et cellules tirés par `t3dd_math::draw` et son miroir du socle ; aucun générateur à nous |
| `030` R-TV-4 (1) | tourbillons `gust_vortex` dans `wind_at` | **accordée** | §3.41 : tourbillon de Rankine, Slang et processeur ; essai `wind_at_includes_vortices` ; lot L11 |
| `030` R-TV-4 (2) | fait processeur « vent nul dans la fenêtre » | **accordée** | §3.41 : `weather_wind_calm`, seuil 0,3 m/s (Beaufort 0) ; `WeatherQueries::wind_calm` |
| `030` R-TV-4 (3) | la date (jour de l'année) par commande et en Slang | **accordée** | §3.29 : `sky.time.get` rend le jour de l'année ; constante d'image `celestial_day_of_year` ; lot L8 |
| `030` R-TV-4 (4) | le segment lointain de `shadow_visibility` appelle `terrain_horizon_visibility` au-delà de la dernière tranche | **accordée** | §3.10 étape 6 : point d'accroche à variante neutre (même mécanisme que la visibilité neutre), multiplié avec la tranche `far` ; lot L3 |
| `030` R-TV-4 (5) | les vues `Shadow` jouent les sources de `030` avec la position de la caméra principale | **accordée** | §3.20 : chaque vue d'ombre porte la caméra de sélection de sa vue principale (pour les niveaux de détail et les sources), demandée à `014` dans `R-OCI-11` ; lot L3 |
| `030` R-TV-4 (6) | une région d'ombre « figée » par source (pose de repos) | **accordée** | §3.14 : une source peut déclarer ses casseurs « figés » ; ils entrent dans la couche statique et ne salissent leur région qu'au changement de cellule de la caméra ; lots L3, L4 |
| `030` R-TV-4 (7) | ombre de couvert de l'herbe lointaine portée par le sol | **accordée** dans la forme de `030` : le programme du sol la calcule ; ce design n'ajoute aucune carte ; le terme n'est pas la transmittance du soleil, appliquée une seule fois dans `shadow_visibility` | `030/027` §3.52 ; aucun lot ici |
| `030` R-TV-4 (8) | biais de réception qui suit le plan du triangle (leçon D-13 de Trillion3D) | **accordée** | §3.17 : biais tiré du plan du récepteur, par les dérivées exactes de `014` (Isidoro, « Shadow Mapping: GPU-based Tips and Techniques », GDC 2006, à lire par L6) ; réglage `shadows.bias.receiver_plane` ; lot L6 |
| `026` R-PTC-2 (a) | place d'`extinction_grid` dans la liste des méthodes | **accordée** | §3.52, `TR/src/methods.rs` (L16) ; fichiers de la méthode cédés à `026` |
| `026` R-PTC-2 (b) | entrée de densité des effets dans l'injection du volume de brouillard | **accordée** | §3.48 : `026` écrit un volume transitoire « densité des effets » (RGBA16F, même grille, ancre `fog_effects_input` avant `fog_inject`) ; `fog_inject` l'ajoute ; vide, aucune passe ; lot L14 |
| `026` R-PTC-2 (c) | copie de la couleur de scène lisible par la distorsion | **accordée** | §3.56 : une copie par image au plus, partagée ; lot L16 |
| `026` R-PTC-2 (d) | `wind_at`, `wetness_at`, carte du dessus, intensité de pluie en Slang et en Rust | **accordée** | §3.41 à §3.44, §4.3 (`WeatherQueries`) ; lots L11, L12 |
| `026` R-PTC-2 (e) | vitesse de la couche transparente écrite par tout contributeur | **accordée** | §3.54 : toute méthode et tout contributeur écrivent la même texture, au même seuil d'opacité ; lot L16 |
| `026` R-PTC-2 (f) | effets d'écran de T-EFX-22 à l'image finale | **accordée** | §3.69 bis : ancre `screen_effects` dans `Finish`, après `finish_apply` ; `026` y déclare ses passes ; vide, aucun coût ; lot L18 |
| `026` R-PTC-2 (g) | relecture de `tile_exact` au regard de US 9,646,412 | **accordée sous la règle de DEC-332** : le lot L16 lit la revendication 1 avant d'écrire `tile_exact` et prend une autre voie si un élément tombe dedans ; d'ici là `tile_exact` reste bloqué et `weighted` prêt | §3.52 ; lot L16 |

### 13.2 ter Réponses aux demandes de `367` (séquenceur et film, `367-…/012-…` ligne « `024-ombres-ciel-et-image` »)

| Demande | Réponse | Où, comment |
|---------|---------|-------------|
| (a) `Shutter` gagne la forme `FrameFraction { open, length }` en fractions rationnelles de l'image | **accordée** | §4.6 : `Shutter::FrameFraction { open: Rational, length: Rational }` (type rationnel de `core.md` §3.13) ; en accumulation, les instants de l'obturateur sont exacts sur la cadence fille ; lot L19 |
| (b) le point de pupille en accumulation est tiré de la `SampleKey` | **accordée** | §3.67 : `camera_effects` tire le point de pupille et l'instant d'obturateur de la `SampleKey` de `367`, par le Philox du socle (`R-OCI-16`) ; lot L19 |
| (c) `capture(view, Final)` accepte un profil de sortie nommé (`sdr_rec709`, `hdr_pq`) au lieu de celui de l'écran | **accordée** | §4.6 : `capture(view, stage, path, profile: Option<OutputProfileName>)` ; à l'étape `Final`, la courbe et la fonction de transfert sont celles du profil nommé (crête du profil, pas de l'écran) ; lot L18 |
| (d) `CameraLens` se déclare animable (chemin typé) | **accordée** | §4.6 : `CameraLens` porte `#[derive(Animatable)]` du mécanisme de pistes de `367` ; lot L19 |
| (e) la météo déclare sa classe d'état | **accordée** | §3.40 : `WeatherState` déclare sa classe d'état au sens de `367` (état du monde, rejoué et sauvé) ; lot L11 |

### 13.3 Brevets : les voies d'évitement (DEC-332, DEC-161, DEC-199)

Règle : jamais une technique brevetée ; une autre voie, dite par brevet. Ce n'est pas un avis juridique ;
le conseil relit (DEC-161, DEC-199).

| Brevet | Revendication 1 (résumée) | Notre voie | Section | Essai qui la garde |
|--------|---------------------------|------------|---------|---------------------|
| US 12,746,467 B2 (Activision) | facteur composite appliqué uniformément à toutes les cartes quand la mémoire dépasse un pourcentage | descente rang par rang, lumière par lumière | §3.12 | `budget_never_scales_all_maps_together` |
| US 12,315,068 B2 (Warner) | (a) cartes distinctes de résolutions différentes par lumière ; (b) comprimées en quantifiant chaque texel ; (c) rangées pour un groupe de fils de calcul en tuiles ; (d) affichées | (a) seul est fait ; (b), (c), (d) non : tramage direct dans le format de profondeur, aucune compression, atlas lu par la fonction de visibilité, rien de rangé pour des groupes en tuiles ; analyse élément par élément au §3.15 (DEC-348) | §3.15 | règle « aucune compression de carte d'ombre » vérifiée par la relecture du lot L4 |
| US 11,810,241 B2 (EA) | rayon tracé seulement aux pixels de bord proches d'un occulteur, qui remplace la carte | contact sur tous les pixels éclairés, marche dans la profondeur de l'écran, multiplie la carte | §3.16 | revue du lot L5 |
| US 11,308,684 B2 (NVIDIA) | posemètres virtuels tracés par rayons pour l'exposition | histogramme et estimation par le ciel ; aucun rayon | §3.58 à §3.60 | — |
| US 9,582,929 B2 (Confetti) | profondeur et poids accumulés dans une texture par trois formules de mélange | profondeur moyenne calculée dans la marche | §3.35 | — |
| GB2643037A, EP4687106A1, US 19/284,557 ; GB2643549A (Sony, demandes) | grille volumétrique agrandie par interpolation ou par un modèle vers une grille plus fine | lecture trilinéaire au pixel, aucune grille intermédiaire | §3.48 | `fog_grid_is_never_upsampled` |
| US 10,116,916 B2 (NVIDIA, DEC-163) | rejet d'historique par moyenne ± écart-type | boîte min et max, tests de profondeur | §3.38, §3.50 | revue des lots L10, L14 |
| US 12,263,404 B2 (Take-Two) | carte vue d'en haut qui stocke la lumière réfléchie, profondeur de même taille, rebond du sol par pixel | la carte du dessus ne porte que de la profondeur, pour l'abri | §3.42 | `top_down_map_holds_depth_only` |
| US 10,685,152 B2 (Take-Two) | écoulement de fluides sur une surface 2D en cellules, gravité par cellule, échanges entre voisines | aucune simulation d'écoulement ; eau par tuile sans échange | §3.43 | `standing_water_never_flows_between_tiles` |
| US 11,534,688 B2 (Take-Two) | marques des personnages gardées loin de la caméra, carte de traces mise à jour à l'approche | humidité qui évolue partout par la pluie ; aucune marque gardée | §3.43 | revue du lot L11 ; `R-OCI-14` |
| T-NON-34 (Activision, AVBOIT) | statut non cherché | DEC-341 : la méthode `extinction_grid` de `026` est une voie à nous, hors des revendications ; l'analyse est dans `026` §3.30 | §3.52 | `extinction_grid_slot_is_listed` |
| T-NON-6 (US 8,633,948) | transparence en trame par pointillés | non utilisée | §3.52 | — |
| familles de Dolby (gestion des écrans) | non lues | lues par le lot L16 avant la courbe | §3.64 | revue du lot L18 |
| flou de mouvement par tuiles | non cherchés | lus par le lot L19 avant d'écrire | §3.66 | revue du lot L19 |

### 13.4 Risques et comment les lever

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| `tile_exact` n'a aucune mesure publique ; le nombre de couches utile est inconnu | coût ou qualité pires que WBOIT | `B-oci-9` avant de fixer `auto` ; `weighted` reste prêt |
| tramer un octaèdre en huit projections centrales n'a pas été essayé ici | coutures, coût de huit vues | essai `octahedral_tile_has_no_seam` ; repli : six faces dans une case (cube déplié), dit |
| les chiffres de Nubis³ sont de seconde main | gain de la grille de lumière surestimé | `B-oci-7` ; la grille reste juste même si le gain est moindre |
| la grille de 160 × 90 × 64 est un exemple de diapositive, pas un réglage livré ([S19]) | brouillard flou | `B-oci-8` ; le niveau `sans plafond` garde 240 × 135 × 128 |
| la courbe de *GT7* n'est connue que par la presse | courbe `peak_adaptive` moins bonne | elle est écrite à nous et départagée au banc `B-oci-10` ; `neutral` reste |
| la largeur d'onde de 64 de Bend ne vaut pas partout | contact lent | variantes 16, 32, 64 choisies au chargement |
| D16 et le brevet de Warner | — | levé : analyse élément par élément (§3.15) ; trois éléments sur quatre manquent (DEC-348) ; la règle « aucune compression de carte d'ombre » garde la voie |
| constantes de la météo (mouillage, séchage, flaques) sans mesure | sols qui sèchent trop vite ou trop lentement | mire `drying-street`, `B-oci-13` |
| la table du voile lointain ne porte pas les variations horizontales du milieu | voile lointain faux dans un brouillard local très étendu | les volumes locaux et la brume de pluie au-delà de `D_f` passent par le rideau des nuages ; `B-oci-6` mesure l'erreur |
| la carte du dessus coûte une vue de plus sous la pluie | coût sous la pluie | même cache défilant ; n'existe que sous la pluie |
| changer de niveau en jeu réalloue | pic hors de l'image | réallocation hors de l'image pendant la recompilation en fond ; mesurée par `bench/image-complete` |

### 13.5 Les réponses du mainteneur (DEC-348, DEC-349)

Les cinq questions de la première version sont tranchées ; il n'en reste aucune.

| Sujet | Réponse | Où c'est écrit |
|-------|---------|----------------|
| crates | cinq crates neuves, un module par fonction (DEC-348) | §3.2 |
| niveaux de rendu | cinq niveaux dans toutes les specs ; `032` s'aligne ; le niveau sans plafond du film reste (DEC-348) | partie 017 |
| courbe de sortie | `peak_adaptive` si `B-oci-10` la valide ; `neutral` d'ici là ; c'est une valeur de `present.final.tone_curve` (DEC-348) | §3.63 |
| arcs-en-ciel et éclairs | dès P3, aux niveaux hauts (DEC-348) | §3.45 |
| profondeur 16 bits et Warner US 12,315,068 | la revendication 1 est lue, la voie est hors d'elle, aucune attente du conseil (DEC-348) | §3.15 |
| propriétaires avec `015` | 024 possède le soleil, `LightShadow` et `LightId` ; `015` les lit et retire `LightShape::Sun`, `lighting.sun.capacity`, `LightSource.shadow` et `LightSlot` (DEC-349) | §3.4, §3.27, §4.1 |

### 13.6 Ce qui n'a pas pu être vérifié

- L'article de Hillaire (2020) n'a été lu que par extraits (§5.3, figure 4) ; ses coefficients de la Terre
  sont à recopier par le lot L7 (§3.23).
- Les diapositives de Nubis³, de *GT7* et de *RDR2* n'ont pas été lues : notes de tiers et presse.
- La technique météo de *GTA 6* n'est pas publiée : seuls des comportements décrits par la presse.
- Le guide de Slang sur la spécialisation à l'édition de liens n'a pas été relu (§3.10).
- Le coût de l'ombre de contact de Bend, des ombres à moments, du bloom pyramidal, de `tile_exact` : aucun
  chiffre sur la machine de mesure ; aucun banc lancé.
- Le HDR sous Windows, Vulkan, Linux, Android : détails non vérifiés (étude `006` §3.2).
- L'éphéméride : formules non relues (§3.29).
- Les revendications 2 et suivantes des brevets, et leur état juridique.
- Le rendu de l'app de référence lors d'un changement de méthode d'ombre (aucun lancement).
- Le mélange `min` sur une cible R16F et le mélange multiplicatif sur RGBA8, sur les trois API (§3.18) :
  à vérifier dans la table des capacités de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` par le lot L6.
- Les distances de découpe dans un dessin indirect de vue d'ombre, sur Metal, Vulkan et Direct3D 12 (§3.14,
  §3.15) : à vérifier par le lot L3.
- Le coût de 0,31 ms des tables de Hillaire (2020) est celui que cite DEC-331 ; il n'a pas été relu dans
  l'article.
- La taille de la grille de froxels de *RDR2* (160 × 88 × 64) vient de notes de tiers.
- La résolution utile de la table de vue en mode `world` (1,4° par texel) près du soleil : à mesurer
  (`B-oci-5`) ; le mode `sun_relative` reste le défaut de jour.

### 13.7 La cible de C-10, domaine par domaine

C-10 se mesure sur l'image entière (`cmp-*`). Ce design se donne une cible par domaine, au même niveau de
qualité, pour savoir où chercher si la cible globale manque. Ce sont des **cibles**, pas des mesures ; le
temps d'Unreal se mesure sur la même scène et la même machine (`bench/image-complete`, `cmp-*`).

| Domaine | Scène qui bouge | Scène immobile |
|---------|-----------------|----------------|
| ombres (soleil et locales) | ≤ ½ du temps d'Unreal (aucune projection plein écran par lumière, tranches stables, redessin des seules régions sales) | 0 passe ; Unreal redessine ses cascades |
| ciel et tables | ≤ ½ (tables refaites au seuil seulement) | 0 passe ; Unreal refait trois tables par vue |
| nuages | ≤ ½ (grille de lumière au lieu de 80 échantillons d'ombre par pas, ciel lointain en table) | 0 passe sans vent ; Unreal trace 1/16 des pixels |
| brouillard | ≤ ½ (grille de 4,5 fois moins de cellules au niveau `haut`, calcul §3.48) | 0 passe après convergence |
| transparence | à mesurer (`tile_exact` contre tri par objet) | 0 passe sans transparent visible |
| fin d'image | ≤ ½ (pyramide depuis la demi-définition, aucune copie vers le processeur) | 0 passe quand la vue est figée |

Si une cible manque, le rapport dit laquelle et ce qui manque (règle de C-10). Une cible tenue en rendant
moins bien n'est pas tenue (DEC-069) : chaque domaine se lit avec sa mire et C-11.

## 14. Découpage en lots

Abréviations : `SH/` = `crates/t3dd_shadows/`, `SK/` = `crates/t3dd_sky/`, `WE/` = `crates/t3dd_weather/`,
`FV/` = `crates/t3dd_fog_volume/`, `CV/` = `crates/t3dd_clouds_volume/`, `TR/` = `crates/t3dd_transparency/`,
`FI/` = `crates/t3dd_final_image/`, `CE/` = `crates/t3dd_camera_effects/`. Les lots portent le nom court de la
spec, `ombres-ciel-image`, un numéro et un nom en français ; « L3 » veut dire
`ombres-ciel-image-L3-tranches-du-soleil`. **Chaque fichier a un seul propriétaire.** La seule exception,
nommée ligne par ligne, est une **ligne de déclaration** (`mod …;`, l'enregistrement d'une passe, d'une
commande ou d'un crochet) dans un fichier d'un autre lot, accordée au seul lot qui l'ajoute, comme dans
`014` et `032`. Chaque lot vit dans son arbre git, sur sa branche (DEC-062). Chaque lot qui écrit un
algorithme refait sa recherche d'état de l'art (DEC-313) et passe par une relecture complète (DEC-078).

| Lot | Contenu | Fichiers possédés | Lignes de déclaration ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|--------------------------------|-----------|----------------|
| `ombres-ciel-image-L0-crates` | coquilles des cinq crates neuves (manifeste avec **toutes** les dépendances internes du §3.2, `lib.rs` qui ne porte que la documentation de la crate) ; manifestes des trois crates existantes repointés vers ce design, dépendances internes comprises ; table des crates | `WE/Cargo.toml`, `WE/src/lib.rs`, `FV/Cargo.toml`, `FV/src/lib.rs`, `CV/Cargo.toml`, `CV/src/lib.rs`, `TR/Cargo.toml`, `TR/src/lib.rs`, `CE/Cargo.toml`, `CE/src/lib.rs`, `SH/Cargo.toml`, `SK/Cargo.toml`, `FI/Cargo.toml` | `tools/crates.tsv` : les cinq lignes neuves, et la correction de deux lignes existantes : `t3dd_sky` devient « Sky, atmosphere, celestial bodies, sky ambient light, cloud layers and far veil. » (le brouillard en volume et les nuages en volume sont à `t3dd_fog_volume` et `t3dd_clouds_volume`) ; `t3dd_final_image` devient « Exposure, bloom, grading table, peak-adaptive output curve and dither. » (la transparence est à `t3dd_transparency`) ; les champs `design` des trois lignes pointent ce design | validation du design | `tools/check.sh` vert ; essai des couches |
| `ombres-ciel-image-L1-visibilite` | table des ombres, `ShadowRecord`, `LightShadow`, échelle, fonction de visibilité et sa variante neutre, faits, réglages de base, `shadows.status`, branchement sur `shade_plain` | `SH/src/lib.rs`, `SH/src/record.rs`, `SH/src/ladder.rs`, `SH/src/table.rs`, `SH/src/facts.rs`, `SH/src/settings.rs`, `SH/src/commands/mod.rs`, `SH/src/commands/status.rs`, `SH/shaders/visibility.slang`, `SH/tests/visibility.rs`, `crates/t3dd_renderer/shaders/shadow_visibility_interface.slang` (fichier neuf, `R-OCI-1`) | `crates/t3dd_renderer/shaders/surface.slang` (lumière simple de `014` §3.16) : une ligne, l'appel de `shadow_visibility` pour le soleil (`R-OCI-1`) | L0 ; `014` `rendu-L2` | `same_visibility_for_all_callers`, `pages_slot_is_reserved` verts |
| `ombres-ciel-image-L2-budget-et-rangs` | rang, descente et remontée, modèle de coût, événements, `shadows.budget.status`, `shadows.lights.list` | `SH/src/rank.rs`, `SH/src/budget.rs`, `SH/src/events.rs`, `SH/src/commands/budget.rs`, `SH/tests/budget.rs`, `bench/ombres-foule/**` | `mod rank; mod budget; mod events;` dans `SH/src/lib.rs` | L1 | `every_degradation_is_said`, `budget_never_scales_all_maps_together` ; `B-oci-12` publié |
| `ombres-ciel-image-L3-tranches-du-soleil` | découpe, taille par densité, stabilité, couche statique en anneau, carreaux mobiles, région sale, pas du soleil et roulement, tranche `far`, vue de diagnostic | `SH/src/cascades/**`, `SH/shaders/cascades.slang`, `SH/shaders/dirty_tiles.slang`, `SH/tests/cascades.rs`, `bench/ombres-tranches/**` | `mod cascades;` dans `SH/src/lib.rs` ; la vue à carreaux est écrite par `014` lui-même (`R-OCI-11`), aucune ligne de L3 | L1, L2 ; `R-OCI-2`, `R-OCI-4`, `R-OCI-11` | `B-oci-1` (ombres) et `B-oci-2` publiés ; `cascades_are_rotation_stable` vert |
| `ombres-ciel-image-L4-atlas` | allocateur, projections (projecteur, octaèdre, demi-octaèdre), statique et mobile, hystérésis, expiration, budget de redessin, carte du dessus pour `weather` | `SH/src/atlas/**`, `SH/src/top_down.rs`, `SH/shaders/atlas.slang`, `SH/shaders/octahedral.slang`, `SH/tests/atlas.rs` | `mod atlas; mod top_down;` dans `SH/src/lib.rs` | L2 ; `R-OCI-4`, `R-OCI-11` | `octahedral_tile_has_no_seam`, `atlas_tiles_are_powers_of_two` ; `bench/ombres-foule` publié |
| `ombres-ciel-image-L5-contact` | masque de contact, variantes de largeur d'onde, bruit fixe | `SH/src/contact.rs`, `SH/shaders/contact.slang`, `SH/tests/contact.rs`, `bench/ombres-contact/**` | `mod contact;` dans `SH/src/lib.rs` | L1 ; `R-OCI-2` | `B-oci-3` (contact) publié ; `contact_mask_is_stable_when_still` |
| `ombres-ciel-image-L6-ombres-colorees` | cases de transmittance colorée, filtrage et biais en mètres, mire `colored-glass-shadow`, mire `shadow-acne-grazing` | `SH/src/translucent.rs`, `SH/src/filter.rs`, `SH/shaders/translucent.slang`, `SH/shaders/filter.slang`, `SH/tests/filter.rs` | `mod translucent; mod filter;` dans `SH/src/lib.rs` ; les deux mires sont des fichiers neufs du lot : `SH/tests/mires/colored_glass_shadow.rs`, `SH/tests/mires/shadow_acne_grazing.rs` (aucune ligne ailleurs) | L3, L4 ; `R-OCI-6` | `colored_glass_tints_shadow` ; `B-oci-3` publié |
| `ombres-ciel-image-L7-milieu-et-tables` | `SkyMedium`, préréglages, tables du milieu, table de vue, table du voile lointain, transmittance par pixel, composition du ciel et du voile, vue de l'espace | `SK/src/lib.rs`, `SK/src/medium.rs`, `SK/src/tables.rs`, `SK/src/veil.rs`, `SK/src/compose.rs`, `SK/src/settings.rs`, `SK/src/commands/mod.rs`, `SK/src/commands/medium.rs`, `SK/shaders/tables.slang`, `SK/shaders/veil.slang`, `SK/shaders/compose.slang`, `SK/assets/media/**`, `SK/tests/tables.rs`, `bench/ciel-tables/**` | — | L0 ; `R-OCI-4` | `sky_view_table_is_rotation_free`, `veil_is_counted_once` ; `B-oci-5`, `B-oci-6`, `B-oci-14` publiés |
| `ombres-ciel-image-L8-astres-et-heure` | `CelestialClock`, éphéméride, `CelestialLight`, disque solaire, lune, étoiles, Voie lactée, nuit | `SK/src/clock.rs`, `SK/src/ephemeris.rs`, `SK/src/bodies.rs`, `SK/shaders/bodies.slang`, `SK/src/commands/time.rs`, `SK/tests/ephemeris.rs` | `mod clock; mod ephemeris; mod bodies;` dans `SK/src/lib.rs` | L7 | `ephemeris_matches_published_positions`, `three_suns_are_drawn`, `night_sky_has_moon_and_stars` |
| `ombres-ciel-image-L9-lumiere-du-ciel` | capture répartie, double tampon, harmoniques, cube filtré, mode `baked` | `SK/src/sky_ambient.rs`, `SK/shaders/sky_ambient.slang`, `SK/tests/sky_ambient.rs` | `mod sky_ambient;` dans `SK/src/lib.rs` | L7, L8 | `sky_capture_is_spread_and_double_buffered` |
| `ombres-ciel-image-L10-nuages-couches` | `CloudLayer`, bruits et profils générés, grille de lumière, trace, reconstruction, table lointaine, rideau de pluie, historique et rejet, `cloud_transmittance`, crochet `CloudVolumeSource` dans `SK/src/clouds/trace.rs` | `SK/src/clouds/**`, `SK/shaders/clouds_*.slang`, `SK/assets/cloud_profiles/**`, `SK/tests/clouds.rs`, `bench/nuages/**` | `mod clouds;` dans `SK/src/lib.rs` | L7, L11 ; lot du socle « miroir Slang de Philox » (DEC-360) | `still_clouds_trace_nothing`, `fast_clouds_reject_history`, `cloud_layer_overflow_is_refused` ; `B-oci-7` publié |
| `ombres-ciel-image-L11-meteo-champ` | tuiles, climat, régions, cellules, systèmes du pas, persistance, fenêtre et envoi, vent, requêtes, commandes, événements | `WE/src/**` (sauf `WE/src/lib.rs`, `WE/src/ground.rs`, `WE/src/storms.rs`), `WE/shaders/weather.slang`, `WE/tests/field.rs`, `bench/meteo/**` | les lignes `mod …;` de ses modules dans `WE/src/lib.rs` | L0 ; lot du socle « miroir Slang de Philox » (DEC-360) | `idle_weather_costs_nothing`, `weather_is_deterministic_across_machines`, `weather_persists_through_save_and_load` |
| `ombres-ciel-image-L12-meteo-sol` | demande de carte du dessus, `wetness_at`, eau stagnante, anneaux, brume de pluie, neige au sol (`GroundTile`, `snow_at`, `snow_cover_at`, fonte), mires `drying-street` et `snow-cover` | `WE/src/ground.rs`, `WE/src/snow.rs`, `WE/shaders/ground.slang`, `WE/shaders/snow.slang`, `WE/tests/ground.rs`, `WE/tests/snow.rs` | `mod ground; mod snow;` dans `WE/src/lib.rs` | L4, L11 ; `R-OCI-5` | `ground_dries_over_time`, `snow_accumulates_and_melts`, `snow_at_matches_snow_cover_at`, `top_down_map_holds_depth_only`, `standing_water_never_flows_between_tiles` ; `B-oci-13` publié |
| `ombres-ciel-image-L13-orages-et-arc-en-ciel` | éclairs déterministes, lueur dans les nuages, table de phase des gouttes, arc-en-ciel, outil de cuisson de la table | `WE/src/storms.rs`, `SK/src/rainbow.rs`, `SK/shaders/rainbow.slang`, `tools/table-de-phase/**`, `SK/tests/rainbow.rs` | `mod storms;` dans `WE/src/lib.rs` ; `mod rainbow;` dans `SK/src/lib.rs` | L10, L12 ; `R-OCI-8`, `R-OCI-19` ; lot du socle « miroir Slang de Philox » (DEC-360) | mire `rainbow` ; essai de déterminisme des éclairs |
| `ombres-ciel-image-L14-brouillard-volume` | grille, injection, diffusion, intégration, volumes locaux, colonnes sales, gel, historique, source du voile proche | `FV/src/**` (sauf `FV/src/lib.rs`), `FV/shaders/**`, `FV/tests/**`, `bench/brouillard/**` | les lignes `mod …;` dans `FV/src/lib.rs` ; aucune ligne dans `sky` : la source du voile proche s'enregistre par `SkyModule::register_near_veil` (§4.2) | L1, L7 ; `R-OCI-7` | `fog_freezes_after_convergence`, `fog_dirty_columns_only`, `fog_grid_is_never_upsampled` ; `B-oci-8` publié |
| `ombres-ciel-image-L15-nuages-volume` | briques, champ de distance, grille par cellule, marche, fondu avec les couches | `CV/src/**` (sauf `CV/src/lib.rs`), `CV/shaders/**`, `CV/tests/**` | les lignes `mod …;` dans `CV/src/lib.rs` ; aucune ligne dans `sky` : le volume s'enregistre au démarrage du module auprès du crochet `CloudVolumeSource` que L10 écrit dans `SK/src/clouds/trace.rs` (fichier de L10 seul) | L10, L11 | `clouds_volume_off_costs_nothing` ; `B-oci-7` (volume) publié |
| `ombres-ciel-image-L16-transparence` | interface et liste des méthodes (`TR/src/methods.rs`), méthodes `tile_exact`, `weighted`, `sorted`, place de `extinction_grid` dans la liste (son code est à `026`), couche transparente et sa vitesse, fusion, copie de la scène, réfraction, éclairage et voile par pixel ; lecture des brevets de Dolby confiée au conseil | `TR/src/**` sauf `TR/src/lib.rs` et `TR/src/extinction/**` ; `TR/shaders/**` sauf `TR/shaders/extinction/**` ; `TR/tests/**` ; `bench/transparence/**` | les lignes `mod …;` dans `TR/src/lib.rs` ; **cédés à `026`** (lot `particules-transparence-extinction`, DEC-341) : `TR/src/extinction/**`, `TR/shaders/extinction/**`, et une ligne de `TR/src/methods.rs` (la variante `ExtinctionGrid`) | L1, L7 ; `R-OCI-6`, `R-OCI-12`, `R-OCI-17` | `no_transparent_no_pass`, `tile_exact_matches_sorted_reference`, `translucent_reads_fog_per_pixel`, `extinction_grid_slot_is_listed` ; `B-oci-9` publié |
| `ombres-ciel-image-L17-exposition` | état de 16 octets, histogramme partagé, deux échelles de temps, estimation a priori, fait de pose, `image.exposure.*` | `FI/src/lib.rs`, `FI/src/exposure.rs`, `FI/src/settle.rs`, `FI/src/settings.rs`, `FI/src/commands/mod.rs`, `FI/src/commands/exposure.rs`, `FI/shaders/exposure.slang`, `FI/shaders/reduce.slang`, `FI/tests/exposure.rs`, `bench/exposition/**` | `crates/t3dd_renderer/shaders/surface.slang` : une ligne, la multiplication par `pre_current` lu dans l'état d'exposition (`R-OCI-7`) | L0 ; `R-OCI-3` | `exposure_never_reads_back`, `frozen_view_keeps_its_exposure` ; `B-oci-4` publié |
| `ombres-ciel-image-L18-bloom-etalonnage-courbe` | pyramide du bloom, table d'étalonnage, courbe `peak_adaptive`, bruit de lissage, `image.capture`, vues de diagnostic | `FI/src/bloom.rs`, `FI/src/grading.rs`, `FI/src/curve.rs`, `FI/src/capture.rs`, `FI/src/commands/image.rs`, `FI/shaders/bloom.slang`, `FI/shaders/grading.slang`, `FI/shaders/peak_curve.slang`, `FI/assets/blue_noise/**`, `FI/tests/finish.rs`, `bench/fin-d-image/**` | `mod bloom; mod grading; mod curve; mod capture;` dans `FI/src/lib.rs` ; `crates/t3dd_present/src/settings/base.rs` : une ligne, la valeur `peak_adaptive` de `present.final.tone_curve` ; le fichier de la passe finale du lot `present-passe-finale` (chemin pris tel que ce lot l'a écrit, nommé au départ de L18) : une ligne, l'appel de la courbe `peak_adaptive` et du bruit de lissage (`R-OCI-9`, `R-OCI-10`) | L17 | `bloom_conserves_energy`, `peak_change_keeps_the_grading_table` ; `B-oci-10` publié |
| `ombres-ciel-image-L19-effets-de-camera` | `CameraLens`, flou de mouvement à obturateur, profondeur de champ et ordre de banc, grain, éclats, échantillons de l'accumulation | `CE/src/**` (sauf `CE/src/lib.rs`), `CE/shaders/**`, `CE/tests/**` | les lignes `mod …;` dans `CE/src/lib.rs` ; l'ordre « avant » se pose par l'ancre `before_upscale` que `032` déclare (aucune ligne dans `032`) ; `R-OCI-16` est écrit par `014` lui-même | L17 ; `032` L2 | `motion_blur_follows_shutter_time`, `camera_effects_off_costs_nothing` ; B7 de `032` mesuré |
| `ombres-ciel-image-L20-editeur` | lignes d'inspecteur d'une lumière, section « Ciel et météo » de la scène, sections du panneau « Qualité », outil de soleil dans la vue 3D | `crates/t3dd_editor/src/inspector_shadow.rs`, `crates/t3dd_editor/src/scene_sky.rs`, `crates/t3dd_editor/src/quality_image.rs`, `crates/t3dd_editor/src/sun_tool.rs`, `crates/t3dd_editor/tests/image_panels.rs` | `crates/t3dd_editor/src/panels.rs` : trois entrées de `QUALITY_SECTIONS` (ombres et ciel, image, diagnostic) et une entrée des sections de la scène (« Ciel et météo ») ; `crates/t3dd_editor/src/labels.rs` : les variantes neuves de `Label` de ces sections et de leurs lignes | L1, L7, L11, L17 | parité du panneau ; aucune action sans commande |
| `ombres-ciel-image-L22-zones-effets-et-panini` | `ImageZone`, index de grille des zones, mélange et version, `image.zone.*` ; `ImageEffectStack`, ancres `image_effects_scene` et `image_effects_display`, déclaration des effets au graphe, `image.effects.*` ; `panini_warp` et son inverse ; `B-oci-16` | `FI/src/zones.rs`, `FI/src/effects.rs`, `FI/src/commands/zones.rs`, `FI/src/commands/effects.rs`, `FI/shaders/panini.slang`, `FI/tests/zones.rs`, `FI/tests/effects.rs`, `bench/zones-et-effets/**` | `mod zones; mod effects;` dans `FI/src/lib.rs` ; le fichier de la passe `finish_apply` (nommé au départ de L22) : une ligne d'appel de `panini_warp` ; `SK/shaders/compose.slang` (L7) et le fichier d'injection de `FV/shaders/` (L14) : une ligne chacun, la lecture des multiplicateurs de brouillard de la zone ; le fichier de la passe finale de `present` : la déclaration de l'ancre (`R-OCI-20`) ; `R-OCI-21` est écrit par `014` lui-même | L17, L18, L19 ; `R-OCI-20`, `R-OCI-21` | essais du §3.72 au §3.74 verts ; `B-oci-16` publié |
| `ombres-ciel-image-L21-exemple-et-comparaison` | `examples/p3-image`, `bench/image-complete`, ajouts à `bench/scene-immobile-gpu`, scènes `cmp-*` en image complète, captures côte à côte | `examples/p3-image/**`, `bench/image-complete/**` (les cas immobiles de chaque module y vivent : `bench/image-complete/src/immobile.rs`) | aucune | tous les lots précédents | C-10 et C-11 publiés ; C-5 publié avec chaque module |

**Ce que les lots ne touchent pas.** Aucun lot ne touche `docs/specs/A-FAIRE-DANS-L-ORDRE.md`. La table de
`docs/regles/16-decoupage-en-crates.md` est mise à jour par l'agent qui conduit, à la fusion de L0.

### 14.1 Les vagues de départ et le chemin critique

Les lots d'une même vague partent ensemble, chacun dans son arbre. Une vague attend la fusion des lots
qu'elle nomme dans « Dépend de ».

| Vague | Lots | Ce qu'elle rend visible |
|-------|------|-------------------------|
| 0 | L0 | les crates existent, les manifestes pointent ce design |
| 1 | L1, L7, L11, L17 | une ombre de soleil sur `shade_plain` (sans cache) ; un ciel physique et son voile ; un champ météo qui avance ; une exposition automatique |
| 2 | L2, L5, L8, L18 | le budget des ombres ; le contact ; l'heure, la lune, les étoiles ; le bloom et la courbe |
| 3 | L3, L4, L9, L10, L14, L16 | le gel des tranches du soleil ; la lumière du ciel ; les lumières locales ; les nuages en couches ; le brouillard en volume ; la transparence |
| 4 | L6, L12, L15, L19 | ombres colorées, biais en mètres ; sol mouillé et flaques ; nuages en volume ; effets de caméra |
| 5 | L13, L20 | orages et arc-en-ciel ; panneaux de l'éditeur |
| 6 | L21 | exemple, comparaison avec l'app de référence, C-10 et C-11 |

**Chemin critique** : L0 → L1 → L2 → L3 → L4 → L12 → L13 → L21. L3 dépend des demandes `R-OCI-2`,
`R-OCI-4` et `R-OCI-11` à `014` : elles partent dès la validation de ce design, pour que `014` les écrive
dans son texte avant la vague 3.

### 14.2 Règles de réalisation, lot par lot

Chaque lot refait sa recherche d'état de l'art sur le sujet de son algorithme (DEC-313) et écrit ce qu'il a
trouvé dans le texte de ce design, à sa section, sur sa branche (DEC-322). Chaque lot dit, section par
section, ce qu'il suit et ce qu'il ne suit pas (DEC-260).

**L0 crates.** Les manifestes déclarent le module (`[package.metadata.t3dd.module]`), la couche 3, le
chantier P3 et le chemin de ce design. Les dépendances internes sont celles du §3.2. Aucun script de build.

**L1 visibilité.** L'empreinte de `ShadowRecord` est vérifiée au chargement contre son miroir Slang. La
variante neutre est choisie par un axe `Constant` de la recette, jamais par une branche dans l'image. Le
lot lit le guide de Slang sur la spécialisation à l'édition de liens avant d'écrire (§3.10).

**L2 budget et rangs.** Le tri des lumières se fait dans une mémoire réservée à la naissance du module
(capacité `shadows.lights.max_shadowed`), sans allocation. La descente ne touche qu'une lumière par pas de
la boucle, et l'essai `budget_never_scales_all_maps_together` le vérifie sur 2 000 lumières.

**L3 tranches du soleil.** Le décalage de l'anneau est en texels entiers ; le centre est calé dans
l'espace de la lumière ; chaque tranche garde la matrice de son contenu. Le masque de carreaux passe par la
vue `Shadow` de `014` (`R-OCI-11`) ; sans elle, le lot écrit le repli « tranche entière » et le dit dans
`shadows.status`.

**L4 atlas.** Le tramage en huit projections est essayé contre un repli en six faces dans une case ; le
banc choisit ; la bordure est recopiée par une passe de calcul après chaque redessin d'octants.

**L5 contact.** Variantes de largeur d'onde 16, 32, 64 ; le bruit bleu est fixe ; le code de Bend
(Apache-2.0) n'entre que dans `bench/ombres-contact/`, avec son avis de licence, comme étalon.

**L6 ombres colorées.** Le mélange `min` sur R16F et le mélange multiplicatif sur RGBA8 sont vérifiés sur
les trois API (capacités de mélange lues) ; repli : niveaux de gris, dit.

**L7 milieu et tables.** Les coefficients de la Terre sont recopiés de l'article de Hillaire (2020) ou de
Bruneton (2008), source citée dans le fichier de préréglage. Le code d'exemple d'Epic n'est pas ouvert
(DEC-071). Le raccord du voile proche et lointain est écrit une fois, dans `compose_veil`.

**L8 astres et heure.** Les formules de position viennent de références publiques, citées en tête du
module ; l'essai compare à des positions publiées pour dix dates et trois lieux. Aucune donnée d'étoiles
n'entre (DEC-335).

**L9 lumière du ciel.** La capture n'arrête jamais l'image (leçon D-38 de Trillion3D) ; le premier
chargement la fait pendant la porte de chargement.

**L10 nuages en couches.** Les bruits sont générés au chargement et gardés ; aucun asset de Nubis³. Le
rejet de l'historique n'utilise jamais l'écart-type (DEC-163).

**L11 météo, champ.** Les systèmes tournent au pas du monde, dans la piste, en parallèle par tuiles ; le
tirage des cellules ne dépend que de la graine et du temps daté. La table creuse des tuiles a sa capacité
réservée. L'état se sauve avec la scène.

**L12 météo, sol.** Aucune simulation d'écoulement entre tuiles ; la carte du dessus ne porte que de la
profondeur (voies des brevets Take-Two, §13.3). `wetness_at` est la seule entrée de `015`.

**L13 orages et arc-en-ciel.** L'outil de table de phase est un programme Rust de `tools/`, hors du jeu ; sa
sortie est un asset versionné. Les éclairs sont rejoués à l'identique par le rejeu (T-FILM-2).

**L14 brouillard en volume.** Aucune grille agrandie vers une grille plus fine ([P6]) ; la lecture est
trilinéaire au pixel. Les colonnes sales passent par un dispatch indirect.

**L15 nuages en volume.** La réserve de briques est fixée à l'allumage du module ; une cellule qui ne
trouve pas de place reste en couche 2,5D, dite.

**L16 transparence.** L16 écrit l'interface des méthodes et leur liste (`TR/src/methods.rs`) ; il n'écrit
aucun fichier de `extinction_grid`, que `026` écrit (DEC-341) ; sans le module de `026`, la méthode est
refusée et dite. La capacité d'ordre de tramage vient de
`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (`R-OCI-17`).

**L17 exposition.** Aucune relecture sur le chemin de l'image ; la lecture par commande passe par un
emplacement en différé. Le format de l'état est celui de `032`, vérifié par empreinte.

**L18 bloom, étalonnage, courbe.** Le lot fait lire par le conseil les familles de Dolby sur la gestion des
écrans avant d'écrire la courbe (DEC-332) ; la courbe est continue en `peak_ratio`.

**L19 effets de caméra.** Le lot fait lire les brevets du flou par tuiles avant d'écrire (DEC-332). L'ordre
« avant » de la profondeur de champ n'existe que dans un build de développement.

**L20 éditeur.** Aucun champ dessiné à la main (DEC-265) : les lignes viennent du schéma des réglages et des
composants ; chaque bouton appelle une commande.

**L21 exemple et comparaison.** Les scènes `cmp-*` sont reproduites dans l'app de référence avec ses
meilleurs réglages raisonnables, écrits dans la fiche (§12.9) ; C-10 se lit avec C-11 (DEC-069).

### 14.3 Ce qui se passe si une demande n'est pas accordée

| Demande | Repli écrit par le lot | Coût du repli |
|---------|------------------------|---------------|
| `R-OCI-1` | L1 branche la visibilité sur l'éclairage de `015` quand il existe | les ombres se voient plus tard |
| `R-OCI-2` | contact et vues d'ombre dans `AfterGeometry` par une ligne de déclaration | aucun, si `014` l'accorde |
| `R-OCI-3` | fin d'image au début de `Helpers` par une ancre | les aides passent dans l'exposition |
| `R-OCI-4` | caches et tables en historiques à deux couches | mémoire des ombres doublée |
| `R-OCI-11` | redessin d'une tranche ou d'une case entière | coût d'un changement statique plus haut, mais toujours nul à l'arrêt |
| `R-OCI-17` | `weighted` partout | ordre approché sur les cartes à tuiles |

### 14.4 Ce que `015` et `026` font de leur côté (DEC-341, DEC-349)

| Design | Ce qu'il retire ou écrit | Ce qu'il lit d'ici |
|--------|--------------------------|--------------------|
| `015` | retire `LightShape::Sun`, `lighting.sun.capacity`, `LightSource.shadow` et `LightSlot` (DEC-349) | `LightId` et `LightShadow` (§4.1), `CelestialLight` et `sky.lights.max` (§4.2), `shadow_visibility` (§3.10), l'état d'exposition (§3.58), `wetness_at` (§3.43) |
| `026` | écrit la méthode `extinction_grid` : `TR/src/extinction/**`, `TR/shaders/extinction/**`, réglages `transparency.extinction.*`, une ligne de `TR/src/methods.rs` (lot `particules-transparence-extinction`, DEC-341) | l'interface des méthodes et la couche transparente (§3.52, §3.54), le champ météo, le vent, la carte du dessus (§3.40 à §3.42), le volume milieu (§3.48) |

Aucun fichier n'a deux propriétaires : les fichiers cédés à `026` sont exclus de L16 ; les définitions
reprises de `015` n'existent qu'ici.

Les lots de `015` et de `026` qui touchent ces points partent après la fusion de L0 (crate `t3dd_transparency`)
et de L1 (`LightId`, `LightShadow`) ; ils le disent dans leur colonne « Dépend de ».
