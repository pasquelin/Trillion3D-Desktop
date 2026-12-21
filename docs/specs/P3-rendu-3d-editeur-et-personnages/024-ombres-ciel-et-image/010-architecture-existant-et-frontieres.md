# Ombres, ciel et image — 3.1 à 3.9 Architecture, existant réutilisé, frontières, chemins (partie 2/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Ce design livre ce qui va de « la surface est éclairée » à « l'image est prête pour l'écran » :
les ombres classiques, le ciel et l'atmosphère, les astres et l'heure, les nuages, la météo, le
brouillard, la transparence et la fin d'image (exposition, bloom, étalonnage, courbe de sortie, effets
de caméra). Unreal est le concurrent à battre, jamais un modèle (DEC-323, DEC-069).

Trois décisions portent tout le reste :

1. **Rien ne tourne quand rien ne change, partout** (D16, DEC-294 (3), T-RND-29, T-RND-50). Chaque
   domaine a son **compteur de version** connu du processeur avant l'image : ombres (par lumière, par
   tranche, par case), milieu de l'atmosphère, soleil quantifié, altitude en paliers, couche de nuages,
   tuile météo, volume de brouillard, exposition posée. Une passe n'est enregistrée que si sa version
   a bougé. Unreal redessine les cascades, refait trois tables de ciel par vue, trace 1/16 des pixels
   des nuages, recalcule toute la grille de brouillard et copie l'exposition vers le processeur à
   **chaque** image, même immobile (`001-etude-reference.md` §4.10).
2. **Une seule question de visibilité, une seule description du milieu** (EX-6, EX-10, DEC-326 Q-8).
   Toute surface, tout froxel, tout nuage, tout translucide demande l'ombre par la **même** fonction de
   la carte (`shadow_visibility`). Atmosphère, brouillard de hauteur, volumes locaux et brouillard de
   pluie sont **un seul milieu** : un seul voile lointain, aucun double compte. Unreal a sept chemins
   d'ombre et deux voiles réglés à la main (`IMG-F17`, `IMG-F9`).
3. **Un champ météo unique, local et persistant** (DEC-334). Couverture, type de nuage, pluie, vent et
   humidité du sol vivent dans des tuiles du monde. Ciel, nuages, brouillard, sol mouillé, flaques et
   particules le lisent. Le sol sèche avec le temps. Une tuile sèche et calme ne coûte rien. Unreal n'a
   aucune notion de météo dans son ciel (`001` §1, §15).

### 3.2 Les modules et leurs crates (DEC-101)

Chaque fonction est un module au choix. Un module non pris est absent du jeu livré : ses commandes,
ses réglages et ses composants n'existent pas. Un module pris mais éteint ne déclare aucune passe, ne
tient aucune mémoire de carte et n'ordonnance aucun système.

| Module | Crate | Contenu | Dans un projet neuf | Requiert | Pourquoi ce défaut |
|--------|-------|---------|---------------------|----------|--------------------|
| `shadows` | `t3dd_shadows` (existante, vide) | `LightId`, `LightShadow` (DEC-349), visibilité unique, table des ombres, budget, cascades, atlas, contact, ombres colorées, vues d'ombre, carte du dessus (pour `weather`) | pris, actif | `render` (`014`), `render_graph`, `shader` | une image sans ombre n'est pas une image complète (brief) |
| `sky` | `t3dd_sky` (existante, vide) | milieu, tables, astres, heure, lumière du ciel, couches de nuages 2,5D, voile lointain, brouillard de hauteur analytique | pris, actif | `render`, `weather` | ciel et voile sont la base de l'éclairage extérieur |
| `weather` | `t3dd_weather` (neuve, couche 3) | champ météo à tuiles, cellules, vent (tourbillons compris), humidité, eau stagnante, neige au sol (DEC-351), fonctions d'échantillonnage pour la carte | pris, actif (temps clair, rien ne tourne) | `ecs`, `frame` ; carte du dessus de `shadows` en option | DEC-334 : la météo vit dans le ciel ; temps clair = coût nul |
| `fog_volume` | `t3dd_fog_volume` (neuve, couche 3) | volume de froxels, volumes locaux, rayons de lumière, voile proche | pris ; actif aux niveaux moyen et au-dessus | `sky`, `shadows` | le brouillard de hauteur analytique de `sky` suffit aux niveaux bas (`015` §2.13, point 4) |
| `clouds_volume` | `t3dd_clouds_volume` (neuve, couche 3) | nuages proches en volume : briques de densité, champ de distance, grille de lumière | pris ; actif aux niveaux haut et sans plafond | `sky`, `weather` | DEC-334 : « nuages en volume pour les nuages proches aux niveaux hauts » |
| `transparency` | `t3dd_transparency` (neuve, couche 3) | ordre des transparents, interface et liste des méthodes, trois méthodes écrites ici, `extinction_grid` écrite par `026` (DEC-341), couche transparente pour `032`, réfraction du verre trié | pris, actif | `render`, `shadows` ; voile de `sky` | EX-13 : actif d'office |
| `final_image` | `t3dd_final_image` (existante, vide) | exposition, bloom, exposition locale (éteinte), table d'étalonnage, courbe `peak_adaptive`, bruit de lissage | pris, actif | `render`, `present` | DEC-163 : exposition, bloom, tonalité actifs d'office |
| `camera_effects` | `t3dd_camera_effects` (neuve, couche 3) | flou de mouvement, profondeur de champ, grain, éclats d'objectif | **non pris** | `final_image` | DEC-163, T-RND-48 : éteints par défaut ; non pris, ils ne pèsent rien dans le jeu livré |

**Pourquoi cinq crates neuves (DEC-348 : accordé).** Une crate porte un module (`[package.metadata.t3dd.module]`, comme
`t3dd_render_graph`). Le découpage provisoire (`docs/regles/16-decoupage-en-crates.md`, DEC-015) met
nuages et brouillard dans `t3dd_sky` et la transparence dans `t3dd_final_image`. Ce design les sépare,
comme DEC-348 l'accorde, pour trois raisons : un projet peut prendre le ciel sans le volume de froxels (appareil modeste, web) ;
la transparence n'a pas la même place dans l'image que la fin d'image (section `Translucent` contre
section `Finish`) ; deux lots ne touchent jamais le même fichier (§14). Le lot
`ombres-ciel-image-L0-crates` écrit les cinq coquilles, leurs lignes de `tools/crates.tsv` et repointe
les trois manifestes existants vers ce design.

**Ce que devient une scène qui nomme un module absent.** Elle se charge. Ses composants inconnus sont
gardés tels quels et dits « sans module » par `settings.get` et `scene.status`, comme pour tout module
absent (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). Sans `shadows`, la visibilité vaut 1 partout (variante neutre, §3.10) et
l'événement `shadows.absent` est émis une fois. Sans `weather`, le champ vaut le temps clair constant
de la scène. Sans `fog_volume`, le voile proche est celui du brouillard de hauteur analytique. Sans
`transparency`, les matières transparentes ne sont pas dessinées et l'événement
`render.material_not_drawn` les compte. Sans `final_image`, `present` applique sa courbe `neutral` à
une image sans exposition (`014` §3.20).

### 3.3 Ce qui existe déjà et que ce design réutilise

Règle de DEC-323 : ce qui existe se référence, ne se réécrit pas. Chaque ligne est reprise telle
quelle ; ce design n'en écrit aucune autre version.

| Ce qui existe | Où (fichier et section) | Ce que ce design en prend |
|---------------|-------------------------|---------------------------|
| Les sections d'une vue et leurs crochets (`ViewSection`, `SectionHook`, `ViewResources`, `ViewFacts`) | `014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md` §3.9 ; `007-api-publique.md` | toutes les passes de ce design passent par des crochets de section |
| La sorte de vue `Shadow`, qui réutilise la scène et l'élimination | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.21 ; `004-vues-et-niveaux-de-detail.md` §3.8 | chaque tranche de soleil et chaque case d'atlas à redessiner est une vue `Shadow` |
| Le journal des changements de scène (`SceneChangeLog`) et le compteur de version par région | même fichier, §3.21 | les rectangles sales des ombres et de la carte du dessus |
| Les faits du processeur et l'interrupteur de vue | même fichier, §3.17 | les passes de ce design sont `optional` et prennent l'interrupteur ; ce design ajoute ses propres faits |
| La profondeur inversée en flottant 32 bits, plan lointain infini | `004-vues-et-niveaux-de-detail.md` §3.8 | convention de profondeur de toutes les lectures |
| La lumière simple `shade_plain` | `005-groupes-de-tramage-et-dessins-indirects.md` §3.16 | premier consommateur de la visibilité, avant le design de `015` (demande `R-OCI-1`) |
| La vue exportée linéaire en demi-flottants ; la passe finale de `present` et sa courbe `neutral` ; la liste `present.final.tone_curve` | même fichier, §3.20 | la fin d'image écrit la couleur exposée ; `present` applique la table et la courbe |
| Le fait `render.working_color_space` | même fichier, §3.20 | espace de la table d'étalonnage |
| Les historiques possédés par le graphe, à deux couches ; l'alias dans le temps | `012-graphe-de-rendu/002-architecture.md` §3.6 ; `003-memoire-des-transitoires.md` | historiques des nuages, du brouillard, de l'exposition |
| Les importations à version (`VersionCell`, `ImportedTexture::Fixed`) | `012-graphe-de-rendu/005-api-publique.md` | caches d'ombre, tables du milieu, fenêtre météo |
| Le calcul asynchrone mesuré (`async_candidate`, `MeasuredPolicy`) | même fichier | tables du ciel, grille de lumière des nuages, capture du ciel, histogramme |
| La passe découpable (`splittable`) | même fichier | redessin des cases d'atlas sous budget |
| Les recettes à axes `Constant` et la porte de chargement | `013-shaders-et-pipelines/005-api-publique.md` (`RecipeDecl`, `AxisKind`, `LoadGate`) | toutes les variantes de ce design, préparées au chargement (C-3) |
| Les noyaux de somme préfixe et de tri sur la carte | `P3-…/333-carte-graphique-noyaux-somme-prefixe-et-tri/` | tri des transparents, compaction des cases sales |
| La mesure du temps de la carte par passe | `P2-…/010-carte-graphique/` (capacité `timing`) ; `032` §3.39 | le budget d'ombres en millisecondes |
| Le profil HDR, la marge EDR, la crête et le blanc du papier (`HdrCaps`, `present.hdr.paper_white_nits`) | `P2-…/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.13 ; `024-presentation-api-publique.md` | paramètres de la courbe `peak_adaptive` |
| Le contrat de l'agrandisseur : couche transparente, état d'exposition, ancre `before_upscale`, coupures | `032-…/008-architecture-et-contrat.md` §3.5, §3.7 ; `009-gigue-mouvement-et-historique.md` §3.18, §3.19 | formats repris tels quels |
| Le mode de référence (accumulation sans historique) | `014` §3.19 | les effets de caméra physiques en accumulation |
| L'arbre de lumières de `015` (DEC-350 : seul chemin, mode exact sans tri sous 16 lumières de vue), les lumières gardées avec un numéro de version, la table GPU unique des matières | décisions DEC-325, étude `015-eclairage-et-matieres/007-…` §2.11, §2.13 ; design `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` à venir | le brouillard et les translucides lisent cette grille ; la table des matières porte les bits de EX-20 |
| Le registre des réglages, les niveaux de rendu, les commandes | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; `007-commandes-et-pilotage/` | tous les réglages et commandes de ce design |
| Le pas fixe, l'horloge du monde, le sommeil des pistes | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/` | la météo avance au pas du monde, s'endort quand rien n'évolue |
| Le panneau « Qualité » et le panneau des propriétés de l'éditeur | `crates/t3dd_editor/src/panels.rs` (`QUALITY_SECTIONS`), `session.rs` (`PanelId`) | lignes et sections ajoutées, aucun panneau écrit à la main (DEC-265) |
| Les mesures d'image (FLIP en Rust, scintillement, traînée) | `P2-…/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (`mires-L2`) | juges des bancs |
| Les demi-flottants et le code octaédrique d'une direction | `crates/t3dd_math/src/half.rs`, `crates/t3dd_math/src/octahedral.rs` | conversions des champs de `ShadowRecord` et de `WeatherTile` ; essais de l'atlas octaédrique |
| Les positions en `f64` et la réduction relative à la caméra | `crates/t3dd_math/src/double.rs`, `world.rs` ; `014` §3.5 | tuiles météo, cellules, centres des tranches |
| Les niveaux de rendu et le choix selon l'appareil | crate `t3dd_render_levels` (design `niveaux-de-rendu` à venir) | chaque réglage de ce design y déclare sa valeur par niveau ; cinq niveaux (DEC-348) |
| Les ombres virtuelles à pages (P10) | crate `t3dd_virtual_shadows` (vide, design `025`) | le barreau `pages` y vivra ; ce design n'y écrit rien et lui réserve la table et la fonction de visibilité (§3.21) |
| Les crates vides `t3dd_shadows`, `t3dd_sky`, `t3dd_final_image` | `crates/*/Cargo.toml` | le lot L0 repointe leur champ `design` vers ce fichier |

### 3.4 Qui possède quoi : les frontières avec les sujets voisins

Une ligne par chose ; une seule colonne « possède ». Aucun recouvrement.

| Chose | Possédée par | Ce que ce design en fait |
|-------|--------------|--------------------------|
| Les lumières locales (composants, unités, grille, arbre de lumières, liste gardée) | `015` éclairage et matières (DEC-325) | il lit la version d'une lumière locale |
| **Le nom de l'indice de lumière `LightId`** | **ce design** (DEC-349), dans `t3dd_shadows` (§4.1) | `015` l'emploie pour sa liste gardée et le lit d'ici ; `015` retire son `LightSlot` |
| **La demande d'ombre d'une lumière, `LightShadow`** | **ce design** (DEC-349) | `015` la lit ; `015` retire son champ `LightSource.shadow` |
| **Le soleil** : direction, diamètre, éclairement hors atmosphère, nombre de soleils (`CelestialLight`, `sky.lights.max`) | **ce design** (DEC-349), module `sky` : `CelestialLight` est défini dans `t3dd_sky` (§3.27 à §3.29, §4.2) | `015` importe `CelestialLight` de `t3dd_sky` et lit ces valeurs pour la lumière directe ; `015` retire `LightShape::Sun` et `lighting.sun.capacity` |
| L'évaluation des matières, le vernis d'eau (T-RND-26), la réponse au mouillé | `015` | il donne la fonction `wetness_at` et ses textures (demande `R-OCI-5`) |
| Les bits d'ombre et de voile d'une matière (EX-20) | `015` (table GPU unique, DEC-325 Q-7) | il lit les bits ; il en fixe le sens (demande `R-OCI-6`) |
| L'éclairage direct des surfaces opaques | `015` | il appelle `shadow_visibility` (demande `R-OCI-7`) |
| Les ombres à pages, la clipmap, les rayons d'ombre stochastiques, le débruiteur d'ombre, la pénombre en étages | `025` ombres détaillées (P10) | la place `pages` est réservée dans l'échelle ; même fonction de visibilité ; même distance de raccord |
| L'ombre lointaine par champ de distance global ou champ de hauteur | `025`, P6 (T-RND-39) | la tranche `far` en roulement tient la place en P3 |
| L'agrandisseur, la gigue, l'historique de la vue, la résolution dynamique, le gel de la vue | `032` image temporelle | il lit les faits de coupure ; il donne l'état d'exposition, la couche transparente, le fait de pose |
| La passe de vitesse, les masques de la vue | `014` §3.15 | il lit la vitesse dilatée de `032` pour le flou de mouvement |
| La passe finale, la fonction de transfert, le profil, la composition de l'interface | `present` (P2), `014` §3.20 | il ajoute ses choix de courbe, sa table, son bruit de lissage (demandes `R-OCI-9`, `R-OCI-10`) |
| La méthode de transparence `extinction_grid` : son code, ses shaders, ses réglages `transparency.extinction.*` | `026` (DEC-341 ; `026/012-…` ligne « Méthode de transparence `extinction_grid` », `026/016-…` §3.30), en fichiers neufs de `t3dd_transparency` | ce design tient l'interface des méthodes et leur liste ; `026` y ajoute une ligne |
| Les particules de pluie, les éclaboussures, le ruban de l'éclair, la fumée | `026` particules (P6) | il donne le champ météo, la carte du dessus et le vent ; les particules lisent |
| La transparence des effets | `026` (T-EFX-6) | les effets passent par **les mêmes** méthodes de `transparency` |
| Le vent appliqué à la végétation et au tissu | P6 (terrain, végétation, animation) | il donne `wind_at` ; la végétation lit |
| L'accumulation de neige au sol, sa fonte, sa persistance, la requête de neige | **ce design** (DEC-351), module `weather`, dès P3 (§3.43 bis) | le terrain de `030` la lit à sa résolution par `snow_at` |
| Les traces dans la neige (champ de contact) | `030` (terrain, P6) | il les écrit par-dessus la neige de `snow_at` ; voie de US 11,534,688 à éviter (`R-OCI-14`) |
| La lumière indirecte, l'occlusion ambiante, les reflets sans rayons, le précalcul | `lumiere-indirecte` (P3), `illumination-globale` (P10) | il donne la lumière du ciel (harmoniques, cube filtré, occlusion par les nuages) |
| Les niveaux de rendu (noms, choix de l'appareil) | `niveaux-de-rendu` (P3) | une valeur par niveau pour chaque réglage |
| Le tonnerre | `020` audio | il émet l'événement `weather.lightning` ; l'audio le lit |
| **Ombres classiques, ciel, astres, nuages, météo, brouillard, transparence, fin d'image** | **ce design** | §3.10 à §3.69 |

### 3.5 L'ordre dans une image

Les sections sont celles de `014` §3.9. Ce design demande deux précisions à `014` (partie 019,
§13.2) : la section `Shadows` passe **avant** `Lighting` (`R-OCI-2`), et une section `Finish` s'insère
entre `Resolve` et `Helpers` (`R-OCI-3`).

```text
processeur, au point de service (avant PlanImageTask)
  météo : pas du monde déjà joué (tuiles changées, cellules) ── versions des tuiles
  ombres : rangs, échelles, budget ── versions par lumière, tranche, case
  ciel : soleil quantifié, altitude en paliers, milieu ── versions des tables
  exposition : faits de pose ; nuages, brouillard : faits de gel

carte, contribution d'une sortie
  Scene (une fois par sortie)
    ├─ fenêtre météo : tuiles sales envoyées                    [si une tuile a changé]
    ├─ tables du milieu : transmittance, diffusion multiple      [si le milieu a changé]
    ├─ table de vue, table du voile lointain                     [si soleil, altitude, milieu]
    ├─ grille de lumière des nuages (couches, volume)            [si soleil, couverture]
    ├─ capture de la lumière du ciel (répartie)                  [si le ciel a passé le seuil]
    └─ vues d'ombre des lumières locales : cases sales           [si une case est sale]
  par vue
    Setup ─ Geometry ─ AfterGeometry
    Shadows (avant Lighting, R-OCI-2)
      ├─ vues d'ombre des tranches du soleil de cette vue      [si une tranche est sale]
      ├─ carte du dessus de la pluie (vue principale)          [si pluie et région sale]
      └─ ombre de contact                                       [si la vue tourne]
    Lighting (015 : lit shadow_visibility)
    Atmosphere
      ├─ nuages : trace, reconstruction                         [si la vue ou les nuages bougent]
      ├─ volume de froxels : injection, diffusion, intégration  [si non figé]
      └─ composition : ciel, nuages, voile (proche + lointain) sur les opaques
    Translucent
      └─ transparents : méthode choisie, couche transparente pour 032
    Resolve (032)
    Finish (R-OCI-3)
      ├─ [profondeur de champ, flou de mouvement : camera_effects]
      ├─ pyramide : bloom et histogramme partagent la première réduction
      ├─ exposition : état de 16 octets
      └─ couleur exposée + bloom → couleur de vue
    Helpers ─ Export
  passe finale (present) : table d'étalonnage, courbe de sortie à crête, bruit de lissage, interface
```

Chaque crochet entre crochets carrés est **le fait** qui allume la passe. Faute de fait, la passe
n'est pas soumise (`optional` et interrupteur, `014` §3.17).

### 3.6 Les faits que ce design ajoute à l'interrupteur de vue

`014` §3.17 éteint toutes les passes d'une vue quand ses faits n'ont pas bougé. Ce design ajoute ses
faits, tous connus du processeur avant `PlanImageTask` :

| Fait | D'où il vient | Ce qu'il réveille |
|------|---------------|-------------------|
| `shadow_version` (par lumière, par tranche de la vue) | ce design : lumière déplacée, réglage d'ombre, région de scène changée dans sa portée | la vue d'ombre concernée, puis l'éclairage de la vue |
| `medium_version`, `sun_step`, `altitude_step` | `sky` | tables du ciel, composition |
| `clouds_version` (par couche) | `sky` : couverture qui change, vent non nul, soleil quantifié | nuages de la vue |
| `weather_window_version` | `weather` : une tuile visible a changé | sol mouillé, flaques, voile de pluie |
| `fog_converged` | `fog_volume` : volume convergé, rien n'a bougé depuis `fog.volume.freeze_after_images` | coupe le volume |
| `exposure_settled` | `final_image` : faits de vue immobiles depuis `exposure_settle_images` | coupe l'histogramme et l'exposition |
| `transparent_visible` | `transparency` : au moins une instance transparente dans le tronc de la vue, connu par le compte d'instances transparentes de la scène et la dernière liste visible relue en différé | la section `Translucent` ; « aucun transparent » = aucune passe |

Un fait qui ne se connaît que par la carte ne règle **aucun** interrupteur (règle de `014` §3.17,
leçon D-12 de Trillion3D). `transparent_visible` est donc prudent : il ne coupe la section que si la
scène n'a **aucune** instance transparente, ou si la dernière liste relue (avec une image de retard)
était vide **et** que ni la caméra ni la scène n'ont bougé depuis.

### 3.7 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé. Tout se lit au démarrage : capacités de la carte (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), largeur d'onde de
calcul, mémoire de tuile, crête de l'écran, temps de la carte mesuré. Les valeurs ci-dessous sont ce
que la règle donne ; elles ne sont pas des seuils.

| Machine | Ce que la règle donne |
|---------|-----------------------|
| carte intégrée modeste, mémoire partagée, un ou deux cœurs | niveau `minimal` : une tranche de soleil de 1 024, atlas de 2 048, contact pour 1 lumière ; ciel à tables, sans volume de froxels (brouillard analytique) ; une couche de nuages tracée au quart des pixels de la demi-définition ; WBOIT ou mémoire de tuile ; bloom de 4 niveaux ; aucune passe à l'arrêt |
| mobile à mémoire de tuile | même niveau ; transparence exacte en mémoire de tuile (capacité lue) ; bloom et exposition fusionnés dans les passes de tuile quand le graphe le permet (T-GPU-8) |
| carte de bureau moyenne | niveau `haut` : quatre tranches à densité cible 1, atlas de 8 192, contact pour 4 lumières, deux couches, volume de froxels 160 × 90 × 64, nuages en volume |
| grosse carte, écran à 240 Hz | niveau `sans plafond` : six tranches, densité 2, atlas de 8 192 en flottant 32 bits, volume 240 × 135 × 128 ; la cadence haute rend le gel encore plus rentable (un ciel immobile ne coûte rien à 240 Hz comme à 60) |
| plusieurs cartes | chaque carte porte sa propre scène et ses caches (`014` : une scène par appareil) ; les tables du milieu sont recalculées par carte, une fois |
| plusieurs écrans de crêtes différentes | chaque sortie lit sa crête ; la table d'étalonnage est partagée, la courbe de sortie est par sortie |

**Largeur d'onde de calcul.** Les passes de contact, d'histogramme et de réduction lisent la largeur
réelle (`subgroup_size` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) et choisissent leur variante parmi 16, 32, 64 au chargement.
Bend Studio écrit son ombre de contact pour des groupes de 64 fils ([S22]) ; une carte d'Apple travaille
par groupes de 32 fils : la variante se choisit, jamais une largeur supposée (**inférence**, à vérifier par le lot L5
par le lot L4 sur la table des capacités).

### 3.8 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| comparaison de profondeur filtrée (PCF matériel) | oui | oui | oui | oui (non lu) | — | lecture et comparaison à la main, 4 lectures | à mesurer ici (macOS) ; autres conçus |
| profondeur 16 bits normalisée comme cible et texture | `D16_UNORM` | `D16_UNORM` | `depth16Unorm` | non lu | — | flottant 32 bits | à mesurer ici (macOS) ; autres conçus |
| écriture de profondeur dans un rectangle (ciseau) et effacement d'un rectangle | oui | oui | oui | non lu | — | effacement par une passe plein rectangle | conçu |
| mémoire de tuile, ordre de tramage (transparence exacte) | groupes d'ordre de tramage (ROV), sans mémoire de tuile | sans (`VK_EXT_fragment_shader_interlock` à lire) | blocs d'image et groupes d'ordre de tramage ([S37]) | non lu | — | WBOIT | macOS conçu, à mesurer `B-oci-9` ; autres conçus |
| atomiques 32 bits sur tampon | oui | oui | oui | non lu | — | — | requis |
| texture 3D en écriture (froxels, grille de lumière) | oui | oui | oui | non lu | — | volume découpé en tranches 2D | conçu |
| calcul asynchrone | oui | file de calcul si présente | file à part, mesurée | non lu | — | file principale | `MeasuredPolicy` de `012` |
| sortie à grande plage (EDR, scRGB, PQ, HLG) | scRGB, PQ | espaces de la chaîne | EDR, PQ et HLG bloqués tant que P191 n'est pas lu (`present`) | non lu | — | SDR, dit | macOS EDR à vérifier à l'écran par le lot L18 |
| largeur d'onde lue | oui | oui | oui | non lu | — | variante 32 | conçu |
| horodatage de la carte par passe (budget) | oui | oui | oui | non lu | — | budget en nombre de cases seulement, dit | à mesurer ici (macOS) ; autres conçus |
| demi-flottants en calcul | oui | selon l'appareil | oui | non lu | — | flottants 32 bits | conçu |

« PlayStation : non lu » veut dire : le SDK n'est pas accessible ; le chemin est écrit sur les mêmes
capacités et reste bloqué et visible tant qu'aucune lecture ne le confirme (DEC-142).

### 3.9 Ce que ce design ne suppose pas, et comment il se branche à P10

- **Aucune machine.** Les tailles, les cadences et les plafonds sont des réglages par niveau. Aucun
  défaut ne vient de la machine de mesure ; elle ne donne qu'un exemple (DEC-148).
- **Aucune géométrie virtualisée.** Les vues d'ombre tramées passent par l'élimination et le tramage
  de `014` (meshlets, dessins indirects). La géométrie dense (P10) se branche par le même chemin.
- **Aucun rayon matériel.** Rien ici n'en demande. Les barreaux `pages` et rayon stochastique viennent
  de `025` (P10) sans rien réécrire : même table des ombres, même fonction de visibilité, même budget.
- **La bascule avec P10 se fait par lumière et par distance**, jamais pour tout le projet (Unreal :
  choix global, reconstruction complète, `001` §4.11). Une lumière déclare son échelle ; P10 y insère
  `pages` devant `atlas` ou `cascades`. La distance de raccord est un champ de la table des ombres, lu
  par les deux chemins : aucune zone ombrée deux fois, aucun trou.

### 3.10 bis Les compteurs de version : qui les monte, qui les lit

Tout le gel de ce design tient à ces compteurs. Chacun est monté par un seul propriétaire, au point de
service ou au pas du monde, et lu par le processeur avant l'image. Aucun ne dépend d'un compte que seule
la carte connaît.

| Compteur | Propriétaire | Monté quand | Lu par |
|----------|--------------|-------------|--------|
| version de contenu d'une lumière | `shadows` | la lumière bouge, change de forme, de portée ou de réglage d'ombre ; son barreau change | table des ombres, vues d'ombre de la lumière |
| version d'une tranche du soleil | `shadows` | centre calé déplacé, pas du soleil, région de scène changée dans sa portée, réglage | vue d'ombre de la tranche, éclairage de la vue |
| version d'une case d'atlas | `shadows` | région de scène changée dans la portée de la lumière, taille de case, mobile présent | vue d'ombre de la case |
| `scene_version` par région | `014` (`SceneChangeLog`) | instance ajoutée, retirée, déplacée dans la région | `shadows` (régions sales), carte du dessus |
| `medium_version` | `sky` | écriture de `SkyMedium` | tables du milieu, table de vue, voile lointain, brouillard |
| `sun_step`, `moon_step` | `sky` | la direction passe un pas de `sky.recompute.sun_step_deg` | table de vue, voile lointain, capture, grille de lumière des nuages |
| `shadow_sun_step` | `shadows` | la direction passe un pas de `shadows.sun.direction_step_deg` | tranches du soleil, tranche `far` |
| `altitude_step` (par vue) | `sky` | la caméra passe un palier de `sky.recompute.altitude_step_m` | table de vue et voile lointain du palier |
| `clouds_version` (par couche) | `sky` | écriture de `CloudLayer`, couverture des tuiles visibles changée | grille de lumière, table lointaine, tracé |
| `weather_window_version` | `weather` | une tuile de la fenêtre a changé au pas | envoi des tuiles, sol mouillé, brume, couverture |
| `fog_inputs_version` (par vue) | `fog_volume` | une lumière, un volume local, le milieu ou la fenêtre météo change dans la portée du volume | gel du volume, colonnes sales |
| `grading_version` | `final_image` | écriture de `ImageGrading` ou d'un réglage d'étalonnage | table d'étalonnage |
| `exposure_settled` (par vue) | `final_image` | aucun fait de vue n'a bougé depuis `exposure_settle_images` | gel de la vue (`032`), passes de `Finish` |

### 3.10 ter Trois scènes : ce qui tourne, ce qui dort

| Scène | Ce qui tourne sur la carte | Ce qui dort |
|-------|----------------------------|-------------|
| **ville au repos** : caméra immobile, soleil fixe, aucun vent, aucun mobile | rien, après convergence du brouillard et pose de l'exposition ; la vue garde son image | tout ; la piste météo dort (aucune cellule, aucune tuile humide) |
| **coucher de soleil accéléré** : la caméra tourne, le soleil avance de 0,1° par seconde | une table de vue et un voile lointain par seconde ; une tranche de soleil par image en roulement tant que le pas d'ombre change, et les bandes neuves des tranches quand leur centre se déplace (`shadows.sun.centering = slice`) ; capture du ciel répartie au seuil ; tracé des nuages et volume de brouillard (la vue tourne) ; fin d'image | tables du milieu ; atlas des lumières locales (rien n'a bougé dans leur portée) ; météo |
| **averse qui traverse la rue** : caméra qui marche, vent | pas météo sur les tuiles de la cellule ; envoi des tuiles changées ; carte du dessus (bandes neuves) ; tracé des nuages et du rideau de pluie ; volume de brouillard (brume de pluie) ; tranches du soleil sur leurs bandes neuves ; contact ; fin d'image | tables du milieu ; table de vue tant que le soleil et l'altitude ne passent pas de pas ; atlas hors des mobiles |

Ces trois scènes sont les cas du banc `B-oci-1` et de l'exemple `examples/p3-image`.

### 3.10 quater Les ressources de la carte, et leur durée de vie

« Importation » : texture ou tampon du module, gardé d'une image à l'autre, entré dans le graphe avec sa
version (`VersionCell`). « Historique » : possédé par le graphe, deux couches (`012` §3.6).
« Transitoire » : vit dans l'image, recouvert par d'autres (`012` §3.8). Tailles : §6.2.

| Ressource | Module | Format | Durée de vie |
|-----------|--------|--------|--------------|
| table des ombres | `shadows` | tampon de `ShadowRecord` (32 o par lumière) | importation |
| matrices des lumières | `shadows` | tampon de matrices 4 × 4 en `f32`, relatives à la caméra | importation, réécrite quand une lumière ou la caméra passe son pas |
| couche statique d'une tranche | `shadows` | D16 ou D32F | importation |
| réserve mobile des tranches, table des carreaux | `shadows` | D16 ou D32F ; R16Uint | importation |
| tranche `far` | `shadows` | D16 ou D32F | importation |
| atlas, cases de transmittance | `shadows` | D16 ou D32F ; RGBA8 et R16F | importation |
| masque de contact | `shadows` | RGBA8 (quatre lumières par texel) | transitoire |
| tables du milieu, table de vue, voile lointain | `sky` | RGBA16F, RGB10A2 | importation |
| cube et harmoniques de la lumière du ciel | `sky` | RGBA16F à niveaux ; tampon de 27 `f32` | importation, double tampon |
| bruits et profils des nuages | `sky` | RGBA8 3D, R8 2D, RGBA8 | importation, faite au chargement |
| grille de lumière, table lointaine des nuages | `sky` | R16F 3D ; RGBA16F + R16F | importation |
| trace des nuages | `sky` | RGBA16F + R16F | transitoire |
| reconstruction des nuages | `sky` | RGBA16F + R16F | historique |
| briques et grilles du volume de nuages | `clouds_volume` | R8 3D, R16F 3D | importation |
| fenêtre météo, anneaux | `weather` | RGBA32Uint 64 × 64 ; RG8 | importation |
| carte du dessus | `shadows` pour `weather` | D16 | importation |
| volume milieu | `fog_volume` | RGBA16F 3D | transitoire |
| volume intégré | `fog_volume` | RGBA16F 3D | importation : la composition le relit pendant le gel |
| volume de lumière | `fog_volume` | RGBA16F 3D | historique |
| cibles de WBOIT | `transparency` | RGBA16F + R16F | transitoire |
| couche transparente et sa vitesse | `transparency` | RGBA16F ; RG16F | transitoire, lue par `032` dans l'image |
| copie de la scène | `transparency` | RGBA16F à niveaux | transitoire |
| état d'exposition | `final_image` | 16 o | importation, une par vue |
| histogramme, travail d'exposition | `final_image` | 128 × `u32` ; 64 o | transitoire ; importation |
| pyramide du bloom | `final_image` | RGBA16F | transitoire |
| table d'étalonnage | `final_image` | RGBA16F 3D | importation |
| bruit bleu | `final_image` | R8 64 × 64 | importation, faite au chargement |
