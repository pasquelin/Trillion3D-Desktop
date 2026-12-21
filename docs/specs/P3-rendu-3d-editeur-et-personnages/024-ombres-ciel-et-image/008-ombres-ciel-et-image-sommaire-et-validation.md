# Design — Ombres classiques, ciel et atmosphère, nuages, météo, brouillard, transparence, image finale

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (décisions DEC-160, DEC-161, DEC-163, DEC-199, DEC-294, DEC-313, DEC-323 à DEC-349 ; recherches web du même jour ; reprise après relecture : DEC-341, DEC-348, DEC-349) |
| **Specs d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/001-etude-reference.md` (lecture de l'app de référence, version 5.8) ; études `002` à `007` du même dossier (état de l'art du 2026-12-18) ; brief `../000-presentation-du-chantier/003-chantier-image-complete.md` |
| **Crates concernées** | existantes et vides : `t3dd_shadows`, `t3dd_sky`, `t3dd_final_image` ; neuves (couche 3) : `t3dd_weather`, `t3dd_fog_volume`, `t3dd_clouds_volume`, `t3dd_transparency`, `t3dd_camera_effects` ; touchées par ligne de déclaration ou fichier neuf accordé : `t3dd_renderer` (interface de visibilité, deux lignes de la lumière simple), `t3dd_editor` (panneaux), `t3dd_present` (une valeur de `present.final.tone_curve`) ; `t3dd_transparency` reçoit aussi les fichiers de la méthode `extinction_grid`, écrits par `026` (DEC-341) |
| **Designs dont celui-ci dépend** | validés : `012-graphe-de-rendu`, `013-shaders-et-pipelines`, `014-rendu-de-la-scene` ; P2 : `010-carte-graphique` (`gpu`), `011-affichage-a-l-ecran-et-latence` (`present`, `mires`) ; P1 : socle, réglages, commandes, boucle, ECS ; brouillon voisin sans recouvrement : `032-image-temporelle-et-montee-en-resolution` ; brouillon voisin : `015` éclairage et matières (il lit `LightId`, `LightShadow` et le soleil de ce design, DEC-349) ; à venir : `lumiere-indirecte`, `niveaux-de-rendu` ; P6 : `026` particules ; P10 : `025` ombres détaillées |

Sources de ce design, lues le 2026-12-18 : la spec et les six études du dossier, en entier ; le brief de
P3 ; les designs `012`, `013`, `014`, les parties de `gpu`, `present` et `mires` citées ; le brouillon
`032` (parties 007 à 017) ; les études de `015` (§2.11, §2.13, mises à jour du 2026-12-18) et de `025`
(§2.1 à §2.5, §5) ; l'étude de Trillion3D de `015` (`009-…` à `012-…`) ; les décisions DEC-160, DEC-161,
DEC-163, DEC-199, DEC-294, DEC-313 et DEC-323 à DEC-349 (DEC-341 : transparence par grille d'extinction de `026` ; DEC-348 : crates, niveaux, courbe, arcs-en-ciel, brevet Warner ; DEC-349 : 024 possède le soleil, `LightShadow` et `LightId`) ; les crates `t3dd_shadows`, `t3dd_sky`,
`t3dd_final_image`, `t3dd_math` (`half`, `octahedral`), `t3dd_editor` (`panels.rs`, `session.rs`). Sur
internet (sources `[W1]` à `[W15]`, partie 018 §10.4) : l'article de Hillaire (2020) et ses diapositives,
une implémentation ouverte de sa table de vue, la présentation de *RDR2* (2019), les annonces de Rockstar
sur la météo de *GTA 6* (2026), les articles de Lagarde sur les surfaces mouillées, *Project Dark* (GDC
2022), les revendications des brevets de Take-Two (US 12,263,404, US 10,685,152, US 11,534,688). Rien ici
ne vient du source de l'app de référence : les constats sur elle sont ceux de la spec.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9 et « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [009-exigences-et-reponses.md](009-exigences-et-reponses.md) | 2. Exigences : EX-1 à EX-20, Q-1 à Q-14, décisions, brief, demandes des voisins, invariants, cas limites, recommandations de l'étude, choix faits seul |
| [010-architecture-existant-et-frontieres.md](010-architecture-existant-et-frontieres.md) | 3.1 à 3.10 quater : vue d'ensemble, modules et crates, existant réutilisé, qui possède quoi, ordre de l'image, faits, machines, table des chemins, raccord à P10, compteurs de version, trois scènes, ressources |
| [011-ombres-classiques.md](011-ombres-classiques.md) | 3.10 à 3.21 : visibilité unique, échelle de méthodes, budget et repli, tranches du soleil, cache défilant et gel, atlas, contact, filtrage, ombres colorées, matières, vues multiples |
| [012-ciel-atmosphere-astres-et-lumiere-du-ciel.md](012-ciel-atmosphere-astres-et-lumiere-du-ciel.md) | 3.22 à 3.31 quater : milieu unique, tables, table de vue indépendante de la caméra, voile lointain, soleil, lune et étoiles, heure, lumière du ciel, vues, passes, cas limites |
| [013-nuages-et-meteo.md](013-nuages-et-meteo.md) | 3.32 à 3.45 : couches, densité, éclairage, ombre des nuages, tracé et ciel lointain, historique, nuages en volume, champ météo, vent, carte du dessus, sol mouillé et flaques, brume, orages et arc-en-ciel |
| [014-brouillard-et-transparence.md](014-brouillard-et-transparence.md) | 3.46 à 3.57 ter : voile unique, volume de froxels, volumes locaux, gel, rayons, trois méthodes de transparence, couche pour `032`, éclairage par pixel, réfraction, comparaison |
| [015-image-finale-exposition-tonalite-et-sortie.md](015-image-finale-exposition-tonalite-et-sortie.md) | 3.58 à 3.74 : exposition sur la carte, estimation a priori, adaptation, pose, exposition locale, étalonnage, courbe à crête, bruit de lissage, flou, profondeur de champ, grain, bloom, mesure de C-11, zones de réglages d'image, effets d'image de l'utilisateur, projection Panini |
| [016-api-publique-execution-et-memoire.md](016-api-publique-execution-et-memoire.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire |
| [017-surface-de-commande-et-reglages.md](017-surface-de-commande-et-reglages.md) | 9. Surface de commande (détail) ; Réglages ; Constantes |
| [018-stack-tests-et-bancs.md](018-stack-tests-et-bancs.md) | 10. Stack, licences, frontières, sources ajoutées ; 12. Plan de tests et de mesures |
| [019-ecarts-demandes-questions-et-lots.md](019-ecarts-demandes-questions-et-lots.md) | 13. Écarts, demandes aux autres designs, brevets, risques, questions, non vérifié, cible de C-10 ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Donner au moteur tout ce qui va de « la surface est éclairée » à « l'image est prête pour
l'écran », sur tous les matériels (DEC-148) : des ombres pour toutes les lumières, à coût plafonné ; un
ciel physique avec heure, lune et étoiles ; des nuages en couches et en volume ; une météo locale et
persistante ; un brouillard qui reçoit ombres et lumières ; une transparence dans le bon ordre ; une
exposition, un bloom et une tonalité justes jusqu'à la crête de l'écran. Et **ne rien calculer quand rien
ne change**.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| ombres à pages, rayons d'ombre stochastiques, débruiteur d'ombre, pénombre en étages | `025` (P10) ; place réservée ici (§3.21) |
| lumière directe des surfaces, matières, vernis d'eau, arbre de lumières (DEC-350) | `015` ; ce design lui donne visibilité, mouillé, exposition |
| lumière indirecte, occlusion, reflets, précalcul | `lumiere-indirecte` (P3), `illumination-globale` (P10) ; ce design donne la lumière du ciel |
| agrandisseur, gigue, historique de la vue, résolution dynamique | `032` |
| passe finale, profils de sortie, fonction de transfert, interface | `present` (P2) ; ce design donne ses choix de courbe et sa table |
| gouttes, éclaboussures, ruban de l'éclair, fumée | `026` (P6) ; ce design donne le champ météo et la carte du dessus |
| traces dans la neige (champ de contact), végétation au vent, océan | P6 ; la neige au sol est ici dès P3 (DEC-351, §3.43 bis) |
| éclipses, réfraction de l'air à l'horizon | plus tard (§3.31 quater) |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais un
modèle (DEC-323). Chaque partie porte sa table « Unreal fait / nous faisons / gain / banc ». L'essentiel :

| Ce que le système fait mieux | Constat de la spec | Mesure qui le montrera |
|------------------------------|--------------------|------------------------|
| **scène immobile : zéro passe** d'ombre, de ciel, de nuage, de brouillard, de transparence et de fin d'image, contre un redessin des cascades, trois tables de ciel par vue, 1/16 des pixels de nuages, une grille de brouillard entière et une copie d'exposition à chaque image | §4.10 ; `IMG-F2` à `IMG-F5` | `B-oci-1`, `bench/scene-immobile-gpu` ; **C-5**, **C-10** |
| **une seule visibilité, aucune passe de projection par lumière** ; toutes les lumières ont une ombre sous un budget de temps et de mémoire, rang par rang, chaque baisse dite | §4.2, §4.3 ; `IMG-F1`, `IMG-F11`, `IMG-F17` | `B-oci-12`, `bench/ombres-foule` ; **C-10** |
| **netteté d'ombre égale de près et de loin**, tranches à densité cible, ombres colorées des vitraux, contact stable | `CL-5`, `CL-17`, `CL-19`, `IMG-F16` | `B-oci-2`, `B-oci-3`, mires ; **C-11** |
| **ciel qui ne coûte rien quand la caméra tourne**, voile unique sans double compte, couchers de soleil par altitude, lune, étoiles, plusieurs soleils | `IMG-F3`, `IMG-F7` à `IMG-F9`, `CL-18` | `B-oci-5`, `B-oci-6`, `B-oci-14` ; **C-10**, **C-11** |
| **plusieurs couches de nuages et des nuages en volume**, 25 à 40 fois moins d'échantillons d'ombre par pas (calcul), aucune traînée | `IMG-F4`, `CL-10`, `CL-16`, `CL-20` | `B-oci-7` ; **C-10**, **C-11** |
| **météo locale et persistante** (aucune chez Unreal) : averses que l'on voit au loin, sols qui sèchent, flaques qui restent, au niveau visé par *GTA 6* | §1, §15 | `B-oci-13`, mire `drying-street` ; **C-11** |
| **brouillard 4,5 fois plus léger** au niveau `haut` (calcul), figé à l'arrêt, lu par pixel par le verre | `IMG-F5`, `IMG-F10`, `IMG-F18` | `B-oci-8`, `B-oci-9` ; **C-10**, **C-11** |
| **exposition sans relecture**, crête **vraie** de l'écran à chaque image, bloom qui conserve l'énergie | `IMG-F12`, `IMG-F14`, `CL-14` | `B-oci-4`, `B-oci-10` ; **C-11** |

**Ce que le design apporte à C-10 et C-11 ensemble** (DEC-069). La cible de chaque domaine en mouvement est
la moitié du temps d'Unreal à qualité égale ; à l'arrêt, zéro (§13.7). L'image se juge au même moment :
écart HDR-FLIP à la référence et stabilité (§3.70). Un gain d'images obtenu en rendant moins bien n'est pas
un gain.

## 2. Exigences reprises des specs
[009-exigences-et-reponses.md](009-exigences-et-reponses.md)
## 3. Architecture
[010-architecture-existant-et-frontieres.md](010-architecture-existant-et-frontieres.md)
### 3.10 à 3.21 Les ombres classiques
[011-ombres-classiques.md](011-ombres-classiques.md)
### 3.22 à 3.31 Le ciel, l'atmosphère, les astres, la lumière du ciel
[012-ciel-atmosphere-astres-et-lumiere-du-ciel.md](012-ciel-atmosphere-astres-et-lumiere-du-ciel.md)
### 3.32 à 3.45 Les nuages et la météo
[013-nuages-et-meteo.md](013-nuages-et-meteo.md)
### 3.46 à 3.57 Le brouillard et la transparence
[014-brouillard-et-transparence.md](014-brouillard-et-transparence.md)
### 3.58 à 3.74 La fin d'image
[015-image-finale-exposition-tonalite-et-sortie.md](015-image-finale-exposition-tonalite-et-sortie.md)
## 4. API publique
[016-api-publique-execution-et-memoire.md](016-api-publique-execution-et-memoire.md)
## 5. Modèle d'exécution
[016-api-publique-execution-et-memoire.md](016-api-publique-execution-et-memoire.md)
## 6. Mémoire
[016-api-publique-execution-et-memoire.md](016-api-publique-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun `Rc` ni `Arc` dans les données : composants (`LightShadow`, `SkyMedium`, `CloudLayer`, `WeatherCell`, `FogVolume`, `CameraLens`) en données simples ; lumières désignées par leur indice ; tuiles par coordonnées entières | revue ; essais des composants réfléchis |
| D2 | oui | Systèmes de la météo et de l'horloge parallèles dans la piste du monde, par tuiles ; rang des lumières au point de service, en `O(L log L)` ; rien sur un thread unique | `bench/meteo` : temps du pas sur 1, 4 et tous les cœurs |
| D3 | oui | La météo et l'heure avancent dans la simulation et se publient ; le rendu lit l'état publié ; la carte lit les tuiles envoyées ; aucune attente entre étages | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; essai d'intégration de la publication |
| D4 | oui | Réserves fixées au chargement du niveau ; transitoires recouverts ; table creuse des tuiles à capacité réservée ; aucune allocation par image | **C-2** : essais `*_allocates_nothing` par système et par enregistrement de passe |
| D5 | non | Sans objet : réflexion à la compilation des composants par les dérivations de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, rien de plus | — |
| D6 | oui | Variantes en axes `Constant` préparées au chargement (barreaux d'ombre en branche uniforme, variante neutre de visibilité, largeurs d'onde, profils de sortie) ; aucune compilation en jeu | **C-3** sur `bench/image-complete` (changer heure, météo, méthode, niveau) |
| D7 | oui | Vues d'ombre éliminées et tramées par la carte (`014`) ; régions sales trouvées par la carte ; aucune boucle processeur par objet et par lumière | revue ; `bench/ombres-foule` : temps processeur constant de 10³ à 10⁶ instances |
| D8 | oui | Toutes les passes déclarées au graphe par des crochets de section ; aucune barrière écrite à la main | revue ; validation du graphe de `012` |
| D9 | non | Sans objet : aucune logique interprétée ; la météo est du Rust compilé | — |
| D10 | oui | Milieu, profils de nuages, tables de phase, préréglages : assets rechargeables à chaud ; un réglage reconstruit la contribution hors de l'image | essai de rechargement d'un préréglage de milieu sans image perdue |
| D11 | non | Sans objet : l'éditeur et le jeu passent par les mêmes commandes ; rien ici ne lie le jeu à l'éditeur | — |
| D12 | oui | Tuiles météo en entiers de 64 bits, cellules en `f64` ; tout calcul de la carte relatif à la caméra (T-MON-2) ; météo déterministe pour le réseau (T-MON-13) | `weather_is_deterministic_across_machines` ; essai à 10⁷ m de l'origine |
| D13 | oui | Aucune lecture du disque pendant une image ; bruits générés au chargement ; tables de phase et préréglages chargés comme assets en fond ; captures écrites hors de l'image | revue ; sonde du mode de test de C-2 |
| D14 | oui | Une crate par module, couche 3, aucune dépendance tierce ; aucun générique de type dans les API publiques | C-1 ; essai des couches |
| D15 | oui | Aucune relecture attendue (exposition, horodatages) ; capture du ciel répartie ; redessins d'ombre sous budget ; aucun pic au changement de méthode | C-6 sur `bench/image-complete` ; `B-oci-15` |
| D16 | oui | Gel total : compteurs de version par lumière, tranche, case, milieu, soleil, altitude, couche, tuile, volume, exposition ; aucune passe sans changement | **C-5** : `B-oci-1`, `bench/scene-immobile-gpu`, `still_scene_records_no_shadow_pass`, `still_clouds_trace_nothing`, `idle_weather_costs_nothing` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `IMG-F1` boucle processeur par lumière et par primitive | rang par lumière seulement ; vues d'ombre pilotées par la carte (§3.12, §3.13) | `bench/ombres-foule` |
| `IMG-F2` soleil redessiné même immobile | cache défilant allumé d'office, région sale (§3.14) | `B-oci-1`, `B-oci-2` |
| `IMG-F3` tables du ciel refaites à chaque image et par vue | table de vue indépendante de la caméra, refaite au seuil ; partagée par palier d'altitude (§3.25, §3.31) | `sky_view_table_is_rotation_free` ; `B-oci-5` |
| `IMG-F4` nuages jamais gratuits, sans valeur par niveau | gel des couches, table lointaine en roulement, valeurs par niveau (§3.37) | `still_clouds_trace_nothing` ; `B-oci-7` |
| `IMG-F5` brouillard recalculé en entier | gel après convergence, colonnes sales (§3.50) | `fog_freezes_after_convergence` ; `B-oci-8` |
| `IMG-F6` permutations par qualité, type de lumière, option | branches uniformes par barreau, axes `Constant` (§3.11, D6) | C-3 ; inventaire des pipelines de `013` |
| `IMG-F7` une atmosphère, une couche, deux lumières, ni lune ni étoiles | couches multiples, lune, étoiles, `sky.lights.max` lumières (§3.28, §3.33) | `three_suns_are_drawn`, `night_sky_has_moon_and_stars`, `cloud_layer_overflow_is_refused` |
| `IMG-F8` perspective aérienne en tranches de 3 à 12 km | tranches non linéaires, portée tirée du monde (§3.26) | `B-oci-6` |
| `IMG-F9` atmosphère et brouillard sans arbitre | un milieu, raccord exact (§3.23, §3.47) | `veil_is_counted_once` ; `B-oci-14` |
| `IMG-F10` transparence triée par objet, éclairée au rabais | ordre exact en mémoire de tuile ou WBOIT ; éclairage, ombres, voile par pixel (§3.52 à §3.55) | `B-oci-9` ; `translucent_reads_fog_per_pixel` |
| `IMG-F11` lumières à ombre non plafonnées | budget de temps et de mémoire, rang par rang (§3.12) | `B-oci-12` |
| `IMG-F12` pré-exposition relue avec retard | état sur la carte (§3.58) | `exposure_never_reads_back` ; `B-oci-4` |
| `IMG-F13` flou de mouvement qui n'est pas un obturateur | temps de pose réel (§3.66) | `motion_blur_follows_shutter_time` |
| `IMG-F14` crêtes HDR figées | crête lue à chaque image (§3.64) | `peak_change_keeps_the_grading_table` ; mire de T-LAT-12 |
| `IMG-F15` aides de réglage fausses | description vérifiée contre l'effet (partie 017) | `every_setting_description_matches_its_effect` |
| `IMG-F16` ombres douces = flou uniforme | pénombre en mètres par tranche, sans mise au carré (§3.17) | `B-oci-3` |
| `IMG-F17` sept chemins d'ombre | une échelle, une table, une fonction (§3.10, §3.11) | `same_visibility_for_all_callers` |
| `IMG-F18` rayons de lumière faux hors écran | rayons = diffusion du volume (§3.51) | mire `sun-behind-camera` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.8, partie 010).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-1` rendu piloté par la carte (culling appliqué aux vues d'ombre) | MUST | oui | vues `Shadow` de `014` | conçu sans être mesuré ; à mesurer ici |
| `T-LAT-6` rien de bloquant | MUST | oui | aucune relecture attendue, aucune compilation, aucune lecture du disque | à mesurer ici |
| `T-REG-2` une valeur par niveau | MUST | oui | colonne « valeur par niveau » (partie 017) | — |
| `T-RND-29` rien ne bouge, rien ne coûte ; compteur de version et interface de visibilité | MUST | oui | §3.10, §3.14, §3.10 bis | à mesurer ici (`B-oci-1`) |
| `T-RND-30` toutes les lumières portent une ombre, à coût plafonné | MUST | oui en P3 (atlas, contact) ; rayon stochastique en P10 | §3.11, §3.12 | à mesurer ici (`bench/ombres-foule`) |
| `T-RND-31` atlas à cache, octaèdre, mises à jour réparties | MUST | oui | §3.15 | à mesurer ici |
| `T-RND-34` soleil mobile, direction quantifiée, roulement | SHOULD | oui | §3.14 | à mesurer ici (`B-oci-2`) |
| `T-RND-35` une seule question de visibilité | SHOULD | oui (segments écran et carte) ; segment « rayon » en P10 | §3.10, §3.16 | à mesurer ici |
| `T-RND-38` chaque matière déclare son ombre | SHOULD | oui | §3.19 ; `R-OCI-6` | — |
| `T-RND-39` ombre lointaine | SHOULD | en partie : tranche `far` en roulement ; champ de distance en P6, P10 | §3.13 | à mesurer ici |
| `T-RND-40` niveaux de qualité d'ombre par palier | SHOULD | oui | cinq niveaux, partie 017 | défauts à mesurer |
| `T-RND-17` transparence indépendante de l'ordre | SHOULD | oui : mémoire de tuile, WBOIT, et la grille d'extinction écrite par `026` dans ce module (DEC-341, voie hors des revendications) | §3.52 | conçu sans être mesuré (`B-oci-9`) |
| `T-RND-16`, `T-LAT-12` grande plage jusqu'à l'écran, tonalité au pic réel | SHOULD | oui (courbe et crête) ; profils à `present` | §3.63, §3.64 | à vérifier à l'écran de la machine de mesure par le lot L18 |
| `T-RND-47` chaîne finale (histogramme, bloom pyramidal, table 3D neutre, deux courbes, bruit après l'agrandisseur) | SHOULD | oui | §3.58 à §3.69 | à mesurer ici (`B-oci-10`) |
| `T-RND-48` flou, profondeur de champ, grain, éclats éteints, coût nul | SHOULD | oui | §3.66 à §3.68 | à mesurer ici |
| zones de réglages d'image, effets d'image de l'utilisateur, projection Panini | — | oui | §3.72 à §3.74 : évaluées seulement au changement, ancres vides sans coût, Panini sans passe | à mesurer ici (`B-oci-16`, `B-oci-10`) |
| `T-RND-50` scène immobile à coût quasi nul | MUST | oui | gel de chaque domaine | à mesurer ici |
| `T-RND-26` mouillé = vernis d'eau | SHOULD | oui pour l'humidité et les flaques ; la réponse de matière à `015` | §3.43 ; `R-OCI-5` | à mesurer ici (`B-oci-13`) |
| `T-RND-15` matières à couches | SHOULD | sans objet ici : `015` | — | — |
| `T-RND-10` taux d'ombrage variable | SHOULD | non en P3 : aucune passe de ce design n'en profite à coup sûr ; à reprendre si `B-oci-8` montre le volume limité par l'ombrage | — | — |
| `T-RND-18` rendu de référence | SHOULD | oui comme juge : mode de référence de `014` | §3.70, mires | — |
| `T-RND-28` banc de calibration permanent (FLIP à nous) | MUST | oui | mires et bancs | — |
| `T-GPU-8` architecture à tuiles | MUST (tuiles) | oui : `tile_exact`, fusion de `Finish` par la politique mesurée | §3.52, §3.69 bis | conçu sans être mesuré |
| `T-GPU-10` graphe compilé et gardé, rien par image | MUST | oui (par `012`) | §5 | — |
| `T-EFX-4` carte du dessus pour la collision | MUST | oui | §3.42 | à mesurer ici |
| `T-EFX-6` effets transparents par la même méthode | MUST | oui | §3.52 | — |
| `T-EFX-7` masque et vecteur de mouvement des effets | MUST | oui : couche transparente et sa vitesse | §3.54 | — |
| `T-EFX-8` distorsion, copie de la scène partagée | SHOULD | oui (copie) ; la passe de distorsion à `026` | §3.56 | — |
| `T-MON-2` calculs relatifs à la caméra | MUST | oui | §3.13, §3.33, §3.40 | — |
| `T-MON-13` météo et vent déterministes, champ unique | MUST | oui | §3.40, §3.41 | essai sur deux machines |
| `T-FILM-2`, `T-FILM-5` image par image, accumulation | MUST | oui : effets de caméra exacts en accumulation | §3.66, §3.67 ; `R-OCI-16` | — |
| `T-FILM-10` gestion des couleurs | MUST | en partie : espace de travail lu, table ; OpenColorIO plus tard | §3.63 | — |
| `T-CAO-9` unités photométriques, ciel physique | SHOULD | oui : VE100, milieu physique | §3.23, §3.58 | — |
| `T-NON-5`, `T-NON-6`, `T-NON-34` | à ne pas faire | respectés ; T-NON-34 : DEC-341 remplace AVBOIT par une voie à nous, `extinction_grid`, écrite par `026` | §3.38, §3.50, §3.52 | — |

Aucune technique MUST du chantier n'est en écart du fait de ce design.

### État de l'art

Recherches du 2026-12-18, en plus de l'étude du même jour (`002` à `007`). Règle DEC-313.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| table de vue du ciel orientée selon la verticale locale, latitude non linéaire, plusieurs soleils | Hillaire, EGSR 2020, §5.3 et diapositives du cours de 2020 ([W1]) | table refaite au seuil, plus à chaque image : **C-10** | oui, en azimut relatif au soleil ou du monde (§3.25) | `B-oci-5` |
| paramétrisation uniforme en azimut pour plusieurs lumières | implémentation ouverte de l'article, README lu le 2026-12-18 ([W2]) | lune et soleils dans la même table | oui (mode `world`) | `B-oci-5` |
| phases d'aérosols par la théorie de Mie | Schneegans et coll., Eurographics 2024 ([S6]) | ciel plus juste à vitesse comparable : **C-11** | oui, en option par niveau | `B-oci-5` |
| nuages : grille de lumière, champ de distance, couche lointaine étalée | Nubis³, SIGGRAPH 2023 ([S14], notes de tiers) | 10 → 2,2 ms dans leur scène, PS5 (seconde main) : **C-10** | oui | `B-oci-7` |
| nuages 2,5D : carte de couverture, table de profil par météo, cirrus plat | Bauer, *RDR2*, SIGGRAPH 2019 ([W3], [W4]) | sortes de nuages pilotées par la météo : **C-11** | oui, à nous | `B-oci-7`, mire `cloud-kinds` |
| volume de froxels de l'ordre de 160 × 90 × 64 pour l'atmosphère et la météo | Enshrouded, GPC 2025 ([S19]) ; *RDR2* 160 × 88 × 64 ([W4]) | 4,5 fois moins de cellules qu'Unreal au niveau `haut` : **C-10** | oui | `B-oci-8` |
| météo locale et persistante, averses vues de loin, sols qui sèchent à des vitesses différentes | Rockstar, *GTA 6* (Game Informer 2026-09-29, Edge 2026-11, Digital Foundry 2026-11-18 : [W7] à [W9]) | barre de C-11 pour le ciel et la météo | oui, comme **comportements visés** ; la technique de Rockstar n'est pas publiée | `B-oci-13` |
| surfaces mouillées physiques, eau dans les creux d'abord | Lagarde, 2013 ([W6]) | sols mouillés justes : **C-11** | oui (règles pour `015`) | mire `drying-street` |
| carte d'abri défilante comme une cascade | *Project Dark*, GDC 2022 ([W5]) | abri de la pluie sans redessin complet : **C-10** | oui | `B-oci-13` |
| ombre de contact stable en pleine définition | Bend Studio, SIGGRAPH 2023 ([S22], Apache-2.0) | contact sans scintillement : **C-11** | oui, écrite à nous ; code d'origine en étalon | `B-oci-3` |
| atlas d'ombres octaédrique à cache, mises à jour réparties | HypeHype, SIGGRAPH 2025 (`025` §2.3) | une case par ponctuelle : **C-10** | oui | `bench/ombres-foule` |
| transparence exacte en mémoire de tuile | Apple, documentation Metal ([S37]) | ordre exact sans mémoire globale : **C-11** | oui là où la capacité est lue | `B-oci-9` |
| courbe de tonalité à volume de couleur, crête en paramètre ; adaptation à deux échelles de temps | Polyphony Digital, *GT7*, SIGGRAPH 2025 ([S32], presse) | même courbe en SDR et HDR, sans torsion de teinte : **C-11** | oui comme idée, courbe écrite à nous | `B-oci-10`, `B-oci-4` |
| crête EDR lue à chaque image, tonalité par l'application | Apple, « Performing your own tone mapping » ([S31]) | image juste sur tout écran : **C-11** | oui | mire de T-LAT-12 |
| bloom pyramidal à 13 lectures, pondération contre les points isolés | Jimenez, SIGGRAPH 2014 ([S33]) | moins de bande passante : **C-10** | oui | `B-oci-10` |
| réseau qui relumine les nuages | PACM CGIT 2026 ([S16]) | — | non : PSNR de 22 dB, lien avec l'édition coupé | — |
| inférence neuronale du transport de lumière volumique | arXiv 2611.12103 ([S17]) | — | non : DEC-148 | — |
| volumes de réglages d'image à priorité, rayon de fondu et poids | Epic, documentation « Post Process Effects » (lue le 2026-12-19) | même fonction, évaluée seulement au changement : **C-10** | oui comme fonction, écrite à nous (§3.72) | `B-oci-16` |
| projection Panini pour grand angle | Sharpless, Postle, German, Computational Aesthetics 2010 | grands angles sans bords étirés : **C-11** | oui, dans `finish_apply` (§3.74) ; variante à compression verticale non écrite (US 12,657,818) | `panini_zero_is_identity` |
| « diffusion sous la surface rapide » du brouillard d'Unreal 5.8 | annonce ([S21]), méthode non publiée | — | non (inconnue) ; octaves de diffusion multiple à la place | `B-oci-8` |

### Notions tirées de Trillion3D

Étude lue : `015-eclairage-et-matieres/009-…` à `012-…` (vue d'une image, journal des difficultés,
propositions). Rappel de l'étude (DEC-071, T3D-10) : l'architecture d'ombres par pages, le bloom à six
flous, la courbe filmique, les réglages d'exposition et une partie des défauts de Trillion3D viennent de
l'app de référence ; ils ne se reprennent pas. Ce qui sert, ce sont les corrections et les mesures du
mainteneur.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-2 biais en profondeur normalisée : aucune ombre ; correction en mètres (2 cm + 8 cm par unité de pente, plafond 50 cm, 1,5 texel le long de la normale) | **retenu** comme défaut de départ des biais (§3.17) | mire `shadow-acne-grazing`, `B-oci-3` |
| D-3 coutures entre faces d'un cube | **dépassé** : octaèdre à bordure recopiée (§3.15) | `octahedral_tile_has_no_seam` |
| D-4 bandes, D-5 dents sous un soleil rasant | **dépassé** : densité par tranche, bruit bleu fixe | `B-oci-3`, mire à 2° |
| D-6 cascade qui glisse redessinée en entier | **dépassé** : défilement en anneau | `B-oci-2` |
| D-7 ombre qui change avec la distance de la caméra (ouvert) | cas de non-régression neuf | `shadow_does_not_depend_on_camera_distance` |
| D-33 débordement des demi-flottants ; borne de 32 256 par canal | **retenu** comme défaut de `image.exposure.clip` | `B-oci-4` |
| D-35 image fixe jamais calme | **dépassé** : gel exact et bruits fixes | part qui scintille = 0 à l'arrêt |
| D-37 grain au changement de résolution dynamique | **retenu** : reprojeter, ne pas redémarrer | §3.38, §3.50 |
| D-38 boucle bloquée par une capture de ciel | **dépassé** : capture répartie | `sky_capture_is_spread_and_double_buffered` |
| « une scène et une caméra immobiles ne paient rien : l'image est tenue » | **retenu et étendu** à la météo et à l'exposition | `B-oci-1` |
| mesures du mainteneur : bloom 0,81 à 0,82 ms à la résolution d'audit | **point de comparaison** pour `B-oci-10` | `B-oci-10` |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215) | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| visibilité unique, tranches, atlas, contact | réduite | gardée | chemin 1 : Trillion3D a ses propres ombres ; l'export transmet lumières, portées et pénombre en mètres ; chemin 2 : `d32f` si `d16` manque |
| budget d'ombres rang par rang | réduite | gardée | chemin 1 : nombre de lumières à ombre plafonné par l'export, dit |
| milieu, tables, voile lointain | gardée | gardée | les coefficients du milieu passent tels quels ; le moteur web a des tables (étude Trillion3D) |
| lune, étoiles, heure | réduite | gardée | chemin 1 : directions posées, sans éphéméride si la cible n'en a pas, dit |
| couches de nuages | réduite | gardée | chemin 1 : une couche, la plus basse, dit |
| nuages en volume | perdue | réduite | chemin 1 : la cellule devient couverture ; chemin 2 : module éteint par défaut sur le web |
| champ météo, sol mouillé, flaques | réduite | gardée | chemin 1 : l'humidité d'une tuile passe en paramètre de matière, sans persistance ; chemin 2 : identique au natif |
| volume de froxels | gardée | gardée | grille du niveau choisi par l'export |
| transparence `tile_exact` | perdue | perdue | WebGPU n'expose pas l'ordre de tramage (non vérifié) : `weighted` |
| exposition sur la carte, bloom, table, courbe à crête | gardée | gardée | la crête du canevas HDR du navigateur, si elle se lit ; sinon SDR, dit |
| effets de caméra | réduite | gardée | chemin 1 : selon la cible |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Le détail des commandes, de leurs arguments, de leurs
événements, et la table complète des réglages sont dans la partie 017
([017-surface-de-commande-et-reglages.md](017-surface-de-commande-et-reglages.md)). Résumé :

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `shadows.status`, `shadows.lights.list`, `shadows.light.get`, `shadows.budget.status` | `view?`, `light?`, `filter?` | état des ombres | lecture | non | — |
| `shadows.cache.freeze`, `shadows.cache.invalidate` | `frozen` ; `scope`, `dry_run?` | état ; marqués | figer pour inspecter ; refaire | non | `shadows.cache_frozen`, `shadows.invalidated` |
| `shadows.debug.view`, `shadows.atlas.dump` | `view`, `mode` ; `path` | — | diagnostic | non | — |
| `sky.status`, `sky.time.get`, `sky.medium.get`, `sky.cloud_layer.list` | — | état du ciel | lecture | non | — |
| `sky.time.set`, `sky.sun.set`, `sky.medium.set`, `sky.cloud_layer.set`, `sky.ambient.capture` | champs | état posé | écriture datée ou transaction | non | `sky.time_changed`, `sky.medium_changed`, `sky.cloud_layer_changed`, `sky.ambient_captured` |
| `weather.status`, `weather.tile.get`, `weather.cells.list` | — | état de la météo | lecture | non | — |
| `weather.cell.spawn`, `weather.cell.remove`, `weather.climate.set`, `weather.region.set`, `weather.force`, `weather.ground.set`, `weather.lightning.strike` | champs | état posé | écriture datée ou transaction | `weather.cell.remove` : oui (annulable) | `weather.cell_born`, `weather.cell_died`, `weather.forced`, `weather.lightning` |
| `fog.status`, `fog.wake` | `view?` | état ; — | lecture ; réveil | non | `fog.woken` |
| `transparency.status`, `transparency.methods.list` | `view?` | état (les quatre méthodes, `extinction_grid` comprise) | lecture | non | `transparency.method_refused` |
| `image.status`, `image.exposure.measured` | `view?` | état ; exposition relue en différé | lecture | non | — |
| `image.exposure.set`, `image.grading.set`, `camera_effects.lens.set` | champs | état posé | écriture | non | `image.exposure_changed`, `image.grading_changed` |
| `image.capture` | `view`, `stage`, `path` | ticket | image d'une étape écrite hors de l'image | non | `image.captured` |
| `image.zone.list`, `image.zone.explain` | `view?`, `point?`, `field?` | zones qui touchent la vue ; par champ : valeur, zones et poids | lecture | non | — |
| `image.effects.list`, `image.effects.set` | `view?` ; `stack`, champs de `ImageEffectStack` | pile, ancre, état (prêt, sauté), temps de carte ; pile posée | lecture ; écriture (transaction) | non | `image.effect_skipped`, `image.effects_changed` |
| `*.debug.view` | `view`, `mode` | — | vues de diagnostic (builds de développement) | non | — |

Rien n'est accessible uniquement par l'interface graphique.

### Réglages

La table complète (nom, type, défaut et provenance, bornes, unité, portée, prise d'effet, valeur par
niveau) et les constantes gardées en dur sont dans la partie 017
([017-surface-de-commande-et-reglages.md](017-surface-de-commande-et-reglages.md), « Réglages »).

### Dans l'éditeur

Décision : DEC-063. L'éditeur a un panneau « Qualité » (`crates/t3dd_editor/src/panels.rs`,
`QUALITY_SECTIONS`) et un panneau des propriétés (`PanelId::Properties`, sections de la scène et de
l'entité). Ce design y ajoute des sections et des lignes ; il ne crée aucun panneau neuf et ne dessine
aucun champ à la main (DEC-265).

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| l'ombre d'une lumière : échelle, importance, héros, pénombre, contact, couleur ; rang, barreau courant, raison d'une baisse | lignes d'inspecteur de l'entité lumière | `t3dd_editor` (`src/inspector_shadow.rs`) | `ombres-ciel-image-L20-editeur` | `settings.set`, écriture de `LightShadow`, `shadows.light.get` |
| ciel : préréglage du milieu, heure, date, lieu, échelle du temps ; couches de nuages | section « Ciel et météo » des propriétés de la scène | `t3dd_editor` (`src/scene_sky.rs`) | L20 | `sky.time.set`, `sky.medium.set`, `sky.cloud_layer.set`, `sky.status` |
| météo : climat, cellules (liste), « faire pleuvoir ici », humidité du sol | même section | idem | L20 | `weather.climate.set`, `weather.cells.list`, `weather.force`, `weather.ground.set`, `weather.status` |
| soleil dans la vue 3D : poignée qui fait tourner le soleil, heure affichée | outil de la vue 3D | `t3dd_editor` (`src/sun_tool.rs`) | L20 | `sky.sun.set`, `sky.time.set` |
| image : exposition (mode, compensation, mesurée), bloom, étalonnage, courbe | section « Image » des propriétés de la scène et du panneau « Qualité » | `t3dd_editor` (`src/quality_image.rs`) | L20 | `image.exposure.set`, `image.grading.set`, `image.status`, `image.exposure.measured` |
| qualité : ombres, ciel, nuages, brouillard, transparence (budget, densité, tailles, méthode) | sections du panneau « Qualité » | idem | L20 | `settings.set`, `shadows.budget.status`, `transparency.methods.list` |
| diagnostic : vues de diagnostic des cinq domaines, figer le cache d'ombre, capture avant et après la chaîne | section « Diagnostic » du panneau « Qualité » | idem | L20 | `shadows.debug.view`, `sky.debug.view`, `weather.debug.view`, `transparency.debug.view`, `image.debug.view`, `shadows.cache.freeze`, `image.capture` |
| état de gel : ce qui tourne et ce qui dort dans la vue | indicateur de la vue 3D | idem | L20 | `shadows.status`, `sky.status`, `fog.status`, `image.status` |
| caméra : focale, ouverture, mise au point, obturateur | lignes d'inspecteur de la caméra | `t3dd_editor` (`src/inspector_shadow.rs` pour l'entité, lignes du schéma de `CameraLens`) | L20 | `camera_effects.lens.set` |
| volume de brouillard local | lignes d'inspecteur de l'entité, boîte dans la vue | lignes du schéma de `FogVolume` | L20 | écriture du composant |
| zone de réglages d'image : forme, priorité, poids, fondu, valeurs posées ; forme et bande de fondu dans la vue ; « pourquoi cette valeur » | lignes d'inspecteur de l'entité (schéma de `ImageZone`), aides de la vue | `t3dd_editor` (lignes du schéma) | L20 | écriture du composant, `image.zone.explain`, `render.helpers.draw` |
| pile d'effets d'image : ordre, ancre, poids, état, temps | section « Image » des propriétés | `t3dd_editor` (`src/quality_image.rs`) | L20 | `image.effects.list`, `image.effects.set` |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes de la table ci-dessus.

## 10. Stack et dépendances
[018-stack-tests-et-bancs.md](018-stack-tests-et-bancs.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| une passe de projection plein écran par lumière, qui écrit un masque | c'est la forme d'Unreal (`001` §4.2) ; masque réutilisable | une lecture et une écriture plein écran par lumière ; la fonction de visibilité lue dans l'éclairage fait la même chose sans cible |
| un choix d'ombres global au projet | simple | une lumière lointaine paierait comme une proche ; bascule = reconstruction (`001` §4.11) ; DEC-294 (2) veut un choix par lumière et par distance |
| un facteur d'échelle commun à toutes les cartes quand la mémoire déborde | simple à régler | couvert par la revendication 1 de US 12,746,467 ; dégrade aussi les lumières importantes |
| des tranches de soleil ajustées à la profondeur vue chaque image (SDSM) | densité au plus juste | les tranches bougent à chaque image : le cache défilant ne tient plus ; la densité cible par tranche donne la netteté sans perdre le gel (`025` §2.2 les recommande seulement pour les bornes, sans relecture) |
| des cubes de six faces pour les ponctuelles | universel | six faces, cinq tailles, choix de face à la lecture ; l'octaèdre tient une case |
| des ombres à variance (VSM, EVSM) | filtrables | fuites de lumière et coût (`025` §2.2) ; les ombres à moments restent un candidat de banc |
| la mise au carré du résultat filtré | rend l'ombre plus dense | compense un flou au lieu de le régler ; la pénombre en mètres le règle |
| une carte d'opacité de Fourier pour les translucides | indépendante de l'ordre | huit canaux, niveaux de gris, oscillations (`001` §4.3) ; la transmittance RGB multiplicative suffit pour les vitres |
| la table de vue tournée selon l'avant de la caméra | c'est la forme d'Unreal | refaite à chaque image et par vue ; la symétrie autour du soleil (ou l'azimut du monde) la rend indépendante de la caméra |
| répartir le calcul des tables du milieu sur plusieurs images (Frostbite 2016) | pic évité | DEC-331 : refaites d'un coup, répartir retarde les reflets |
| deux voiles, atmosphère et brouillard de hauteur, réglés à la main | familier | double compte (`CL-8`) ; DEC-326 Q-8 veut un seul calcul |
| une seule couche de nuages 2,5D | moins cher | DEC-294 (4) et DEC-334 veulent plusieurs couches et le volume |
| les nuages tracés à 1/16 des pixels à chaque image | coût borné | ne gèle jamais ; traînées (`CL-10`) ; la table lointaine et le gel font mieux |
| une carte d'ombre des nuages de grand rayon | simple à lire | 150 m par texel (`CL-16`) ; la couverture et son bruit donnent l'ombre à la lecture |
| une marche uniforme à travers brouillard et nuages (Snowdrop) | un seul code | coût proportionnel aux pixels, aucun gel possible (étude `005` §6) |
| une météo par préréglages globaux (soleil, pluie, couvert) | simple | ni locale ni persistante : en dessous de la barre de *GTA 6* (DEC-334) |
| simuler l'écoulement de l'eau entre cellules pour les flaques | plus physique | couvert par US 10,685,152 ; un seuil sur la hauteur de la matière donne les creux sans écoulement |
| stocker la lumière réfléchie dans la carte du dessus pour en tirer le rebond du sol | une carte de plus réutilisée | couvert par US 12,263,404 ; hors de ce design |
| écrêtage d'historique par variance dans les froxels ([S30]) | bons résultats publiés | DEC-163 et le brevet US 10,116,916 ; boîte min et max à la place |
| agrandir la grille de froxels avant de produire l'image | brouillard plus net | demandes de Sony ([P6], [P7]) ; la grille du niveau suffit, lue en trilinéaire |
| reprendre AVBOIT tel que publié comme chemin principal | recommandé par l'étude de `015` | DEC-341 : une voie à nous, inspirée, hors des revendications : `extinction_grid` de `026` |
| tri par pixel par listes chaînées | ordre exact | 530 à 754 Mo en 4K (`015` §2.11) ; la mémoire de tuile le fait sans mémoire globale |
| pré-exposition relue par le processeur | valeur connue avant l'image | retard, copies en attente, point de synchronisation (`IMG-F12`) ; le tampon de la carte suffit |
| courbe de sortie cuite dans la table de couleurs | une seule lecture | un changement de crête force un recalcul ; deux crêtes figées chez Unreal |
| bloom par six gaussiennes additives | réglable | énergie non conservée, plus de bande passante (étude `006` §6) |
| flou de mouvement ramené à une cadence cible fixe | même longueur à toutes les cadences | n'est pas un obturateur (`CL-15`) |

## 12. Plan de tests et de mesures
[018-stack-tests-et-bancs.md](018-stack-tests-et-bancs.md)
## 13. Écarts, risques, questions ouvertes
[019-ecarts-demandes-questions-et-lots.md](019-ecarts-demandes-questions-et-lots.md)
## 14. Découpage en lots
[019-ecarts-demandes-questions-et-lots.md](019-ecarts-demandes-questions-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse par
le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune précision à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
