# Étude R&D : séquenceur et rendu de film (pistes, instant arbitraire, temps, caméras, image par image, accumulation, sorties, reprise, monde isolé)
Index : [spec de référence](004-etude-reference.md) ; étude de Trillion3D : [001](001-trillion3d-sequenceur-et-navigation.md) à [003](003-trillion3d-sequenceur-et-navigation-ce-qui-vient-d-app-de-reference-ne-se-repre.md)

> Date : 2026-12-18. Chaque affirmation porte **[source]** (lien et date), **[inférence]** (mon raisonnement) ou
> **[calcul]** (refait le 2026-12-18) ou **[non vérifié]**. « Unreal » nomme l'app de référence : le concurrent à battre,
> jamais un modèle (DEC-323). Ce qui vient de la lecture de son code est cité par la spec `004`, section et ligne.
> DEC-332 : on n'emploie jamais une technique brevetée ; on s'en inspire pour faire mieux par une autre voie.
> Ce texte n'est pas un avis juridique : le conseil de DEC-172 lit les revendications avant tout design.
> Budget (DEC-164) : 12 recherches web, plus environ 70 pages lues en direct (documentation, dépôts, interfaces publiques
> de GitHub, de crates.io et de Google Patents). Le budget de 90 n'est pas épuisé. Le §8 dit ce qui reste non lu.
> La navigation n'est pas dans cette étude (DEC-357).

## 1. Ce qui est décidé, et ce que l'étude tranche

| Décision | Ce qu'elle impose ici |
|----------|-----------------------|
| DEC-181 | cadence rationnelle, code temporel, mode image par image, horloge extérieure : déjà dans `core` (`Rate`, `RationalTime`, `Timecode`) |
| DEC-182, DEC-357 | séquenceur et film en P6 ; la séquence écrit avant l'animation et la physique à un point déclaré ; séquence et clip jouent sur une copie de la scène ; un plan vise une vue réglable ; le film se calcule sur un monde isolé et reprend à l'image |
| DEC-201 | effets image par image : identiques au bit près sur une machine ; entre deux GPU, tolérance FLIP bornée |
| DEC-313, DEC-323 | état de l'art vérifié ; Unreal à battre ; un doublon fait échouer la spec |
| DEC-332 | aucune technique brevetée ; encodeurs C ou C++ par pont natif seulement après le dossier de DEC-083 |
| DEC-335, DEC-339, DEC-349 | un seul outil de séquence et de clip ; événements en messages triés ; courbes à clés évaluées dans `t3dd_scene` ; ordre stable des particules en film |

Techniques déjà retenues, donc **non répétées** : `T-FILM-1` à `T-FILM-12` (`03-techniques-de-pointe/03-physique.md`).

| Sujet | Où il est déjà traité |
|-------|-----------------------|
| temps rationnel, code temporel, horloge murale | `core` §3.13 (`P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-…`) |
| séquence et clip, enregistrement, piste de squelette compilée, film image par image côté animation | `019-animation/017` §3.36 à §3.46 |
| son rendu hors ligne, daté sur le temps de séquence | `020-audio/015` |
| passes d'identifiants, mode de référence, tri ordonné | `014-rendu-de-la-scene` §3.19 |
| flou de mouvement, profondeur de champ, accumulation d'effets de caméra | `024-ombres-ciel-et-image` §3.66, §3.67 |
| résolution fixe pour le film, historique | `032-image-temporelle-et-montee-en-resolution` (DEC-336) |
| particules : ordre stable en film | `026-particules` (DEC-349) |
| revue des formats ouverts, OpenTimelineIO, EXR, ACES, ProRes, AV1 (premier tour) | `P7-code-de-jeu/023-jeu-livre-au-joueur/013-etudes-etude-usages-hors-jeu-…` §2, §6, §7 |

**La question que l'étude tranche.** Comment le séquenceur et le film font mieux qu'Unreal, par une preuve ou un banc.
Elle donne une recommandation pour chaque question de la section 14 de `004` que DEC-357 ne tranche pas : Q-4, Q-5, Q-7, la part « effet à état » de Q-8, la part « mécanisme » de Q-9.

## 2. L'état de l'art, point par point

### 2.1 Le temps d'une séquence et de ses sous-échantillons

**Ce que c'est.** Un instant de séquence doit tomber juste sur chaque image et chaque échantillon audio, sur 24 heures.

- **Unreal.** 24 000 pas par seconde ; une image à 29,97 vaut 800,8 pas ; limite de 24,8 h **[source : `004` §9 CL-1, CL-2, lecture de code]**. Calcul : 2^31 / 24 000 = 89 478 s = 24,86 h **[calcul]**.
- **OpenTimelineIO 0.18.1** (2025-11-09, Apache-2.0, https://pypi.org/pypi/OpenTimelineIO/json) : valeur et cadence sont des `double` **[source : classe `RationalTime` du dépôt ASWF, branche principale]**. Une demande de cadence entier sur entier date du 2017-12-06 **[source : https://github.com/AcademySoftwareFoundation/OpenTimelineIO/issues/190]**. Un cas signalé le 2025-08-22 donne 172 800 images pour 2 h à « 23,976 » **[source : issue 1927]**. Sa cause est un 23,976 tronqué, pas le `double` seul **[source : réponse d'un mainteneur dans la même issue]**. Le piège reste : la cadence NTSC vaut 24000/1001.
- **Flicks** (Facebook, dépôt créé le 2017-02-28, aujourd'hui archivé) : 1/705 600 000 s ; l'image NTSC à 23,976 vaut 29 429 400 flicks **[source : https://github.com/facebookarchive/Flicks]**. Je l'ai recalculé : exact pour 23,976, 29,97, 47,952, 59,94, 119,88, 24, 25, 30, 48, 50, 60, 72, 90, 100, 120, 144, 240, 360 Hz. **Faux pour 165 Hz** (47 040 000 / 11) **[calcul]**.
- **`core` (DEC-181).** Entier de 64 bits et cadence en fraction ; comparaison exacte par produit croisé en 128 bits ; arrondi toujours nommé **[source : `core` §3.13]**. Aucune des limites ci-dessus.
- Dérive en `f64` : sommer 1001/24000 pendant 24 h donne −3,3 µs **[calcul]**. Un `f32` de secondes absolues à 24 h a un pas de 7,8 ms **[calcul]** : c'est pourquoi la sous-trame flottante d'Unreal (`004` CL-2) est un piège sur un long temps.

**Ce qui est neuf ici (sans refaire `core`).** Un échantillon d'obturateur est un `RationalTime` à une **cadence fille exacte** : cadence × nombre d'échantillons. Exemple : 8 échantillons à 23,976 donnent 192000/1001 Hz **[calcul]**. Un obturateur de 180° à 8 échantillons demande un demi-flick : la fraction l'exprime, le flick non **[calcul]**. Le code temporel à images sautées est fixé par `core` à 29,97 et 59,94. La norme de haute cadence (ST 12-3) n'est pas lue **[non vérifié]**.

**Battre Unreal.** Aucune image perdue ni déplacée sur 24 h, à toute cadence de la liste de EX-1, instants d'obturateur compris. Banc : `prep-temps-rationnel` (déjà prévu) plus `prep-film-temps-sous-echantillons`.

### 2.2 Le modèle de pistes et l'échange

- **Unreal** : plus de quarante types de piste **[source : `004` Q-4]**.
- **Unity Timeline 1.8.13** : un asset de timeline et une instance ; cinématiques, séquences de jeu, audio, particules **[source : https://docs.unity3d.com/Packages/com.unity.timeline@1.8/manual/index.html, lu le 2026-12-18]**. Liste des types de piste et type du temps : **[non vérifié]**.
- **OpenUSD 26.11.1** (2026-10-21, GitHub) : valeurs datées par échantillons, décalage et facteur de temps par couche, splines depuis 25.08 **[source : `023-…/013` §2.1, blog AOUSD]**. La caméra USD garde l'obturateur en temps relatif à l'image : « frame relative shutter open time in UsdTimeCode units » **[source : https://openusd.org/release/api/class_usd_geom_camera.html, lu le 2026-12-18]**. Crate Rust `openusd` 0.9.0, MIT, 2026-11-20 **[source : crates.io, API lue le 2026-12-18]**.
- **OpenTimelineIO** : timeline, pistes, clips, vides, marqueurs, transitions ; JSON ; 0.18.1. Les crates Rust nommées « opentimelineio » sont des **réservations vides** (0.1.0, 2020) ; des crates tierces en Rust pur existent (`quercus-otio` 0.7.2, 2026-11-14) mais je ne les ai pas jugées **[source : crates.io]**. On écrit notre lecteur et notre écrivain (`T-EDI-17`).
- **Blender 5.x** : le plan se lie à un marqueur de la ligne de temps **[source : résumé tiers https://irendering.net/blender-output-path-templates-multiple-cameras, 2026-11-06 ; manuel non relu]**.

**Leçon.** Chaque type de piste est du code à tester, à compiler en lots, à éditer. Une piste de **propriété** générique couvre tout champ réfléchi, comme USD anime tout attribut **[inférence]**. `019` §3.41 compile déjà la piste de squelette en programme.

**Battre Unreal.** Huit genres de piste au lieu de quarante, tous compilés en lots, tous écrits à partir de la même courbe à clés (voir Q-4, §4). Moins de code, donc moins de défauts ; chaque genre a son banc.

**Échange.** Écrire une cadence NTSC dans OpenTimelineIO oblige à sérialiser un nombre flottant ; il faut calculer le quotient 24000/1001 avant d'écrire **[source : note de pratique https://github.com/remotion-dev/skills/blob/main/skills/remotion-best-practices/remotion-render/opentimeline.md]**. À la lecture, on rattrape une cadence proche d'une cadence de télévision (OpenTimelineIO le fait lui-même à 0,1 image par seconde près **[source : code de `RationalTime`, dépôt ASWF, branche principale]**). Test : aller-retour sur des montages publics (`T-FILM-4`).

### 2.3 Évaluer à un instant arbitraire, sur un monde isolé

**Ce que c'est.** L'image N est une fonction du document et de l'instant. Elle ne dépend pas des images d'avant.

- **Unreal** : le film rejoue le jeu, avec réchauffe et saut ; l'image N ne se refait pas seule (`004` `SEQ-F1`). Sauter des images garde un tick du monde : « les différences de qualité viennent de l'historique temporel », fonction « expérimentale » **[source : https://dev.epicgames.com/documentation/unreal-engine/cinematic-rendering-image-quality-settings-in-unreal-engine, option « Output Frame Step », lue le 2026-12-18]**. La 5.8 ajoute des « réchauffes de couche », avec « un impact substantiel sur le temps de rendu » **[source : notes de version 5.8, https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-5-8-release-notes, lues le 2026-12-18 ; version sortie le 2026-06-17, forum Epic]**.
- **Blender** : le graphe de dépendances évalue **toujours une copie** des données ; le rendu F12 a son propre graphe ; deux vues peuvent montrer deux états de la même scène **[source : https://developer.blender.org/docs/features/core/depsgraph, lu le 2026-12-18]**. Coût : plus de mémoire **[source : notes de version 2.80]**. Le commit du 2018-02-20 dit qu'un graphe neuf est créé avant chaque image rendue, sans persistance des données **[source : https://archive.blender.org/lists/bf-blender-cvs/2018-February/105107.html ; état actuel non relu]**. Les données ne sont dupliquées que si elles changent **[source : https://code.blender.org/2016/12/dependency-graph-proposal, 2016-12-23]**.
- **Unity Recorder 5.1.8** (2026-11-09) : fonctionne en mode Play de l'éditeur seulement ; « ne fonctionne pas en mode batch » ; l'accumulation exige un seul enregistreur **[source : https://docs.unity3d.com/Packages/com.unity.recorder@5.1/manual/KnownIssues.html ; https://docs.unity3d.com/Packages/com.unity.recorder@5.1/manual/RecorderMovie.html ; changelog https://github.com/needle-mirror/com.unity.recorder/blob/master/CHANGELOG.md]** et la vue de jeu visible **[source : résumé tiers https://deepwiki.com/needle-mirror/com.unity.recorder/8.1-accumulation-and-temporal-effects]**.
- **Houdini (husk)** : rend une image d'une scène USD ; sait s'arrêter à 25 % des échantillons et reprendre depuis un point de contrôle **[source : https://www.sidefx.com/docs/houdini/ref/utils/husk.html]**.

**Battre Unreal.** Notre film évalue la séquence **à l'instant t, sur la copie isolée** (DEC-357). Gains : (1) l'image N se refait seule ; (2) des processus ou des machines se partagent une plage d'images, sans rejeu ; (3) l'éditeur reste libre pendant le rendu, comme dans Blender ; (4) aucune image jetée pour l'historique du rendu, car le mode de référence n'a pas d'historique (`014` §3.19). Le pari à mesurer : le coût de la copie, par copie à l'écriture. Banc : `prep-film-evaluation-pure` (image N seule contre image N après lecture de 0 à N, au bit près).

### 2.4 Les caméras de cinéma

- **USD** : ouvertures en dixièmes d'unité de scène, obturateur relatif à l'image **[source : page de `UsdGeomCamera` ci-dessus]**.
- **OpenTrackIO 1.0.1** (SMPTE RiS-OSVP) : protocole ouvert qui envoie à chaque image la pose de caméra, le modèle d'objectif et des métadonnées ; modèle de distorsion « OpenLensIO », avec la conversion depuis le modèle OpenCV **[source : https://www.opentrackio.org/, lu le 2026-12-18]**. Licence de la spécification : **[non vérifié]**. Le suivi de caméra est traité en `023-…/013` §4.2 et au chantier P9.
- **Unreal** : capteur, focale, ouverture, lames du diaphragme, valeurs en configuration (`004` §13).
- **Brevet** : US 11,508,116 B2 (Unity), revendication 1 : changer l'orientation d'une caméra pour garder une partie du sujet dans une **zone cible**, avec une **zone de bord douce** qui contient la zone cible **[source : Google Patents, lu le 2026-12-18]**. Il touche un cadrage automatique à deux zones imbriquées, pas la caméra de cinéma. **Autre voie** : si un cadrage automatique existe un jour, il suit une erreur d'angle avec un amortisseur, sans zone douce imbriquée **[inférence]**.

**Battre Unreal.** Une seule structure de caméra, en unités du monde réel, avec capteurs et objectifs **en données** (règle n°4). L'obturateur s'écrit en temps relatif exact (§2.1). La distorsion vient d'un modèle ouvert, convertible, et sert aussi la production virtuelle. Un plan vise une vue réglable (DEC-357). Banc : aller-retour des grandeurs d'une caméra suivie (`T-FILM-12`).

### 2.5 Le rendu image par image reproductible

Causes de variation connues, et notre réponse :

| Cause | Ce que fait Unreal | Notre réponse | Source |
|-------|--------------------|---------------|--------|
| ordre des atomiques, ordre de l'élimination | non garanti : « aucune garantie de reproductibilité » dans le code (`004` `SEQ-F2`) | élimination ordonnée par somme préfixe, déterminisme sur un appareil | `014` §3.19, DEC-201 |
| hasard lié à l'indice d'image du moteur | l'indice est forcé « pour aider » le lissage temporel (`004` §4.2) | hasard par hachage de (image, pixel, échantillon) ; PCG 32 bits comme défaut | `030-terrain-et-vegetation` (Jarzynski et Olano, JCGT 2020, page relue par cette étude) |
| arithmétique rapide du compilateur de shaders | non lu **[non vérifié]** | mode de calcul `safe` de Metal pour les shaders du film ; le mode `fast` « peut violer IEEE 754 » | https://developer.apple.com/documentation/metal/mtlmathmode (lu le 2026-12-18) |
| chargement progressif des ressources | purge forcée de gestionnaires de streaming par variables de console ; des plantages liés à ces réglages sont signalés | résidence complète au niveau le plus fin avant chaque image du film | forum Epic 2022-04-14, réponse du 2023-05-18 ; `017` (chargement) **[inférence]** |
| pipelines compilés en retard | non lu | attente des pipelines avant l'image (`wait_offline`) | `014` §3.19 |
| historique du lissage temporel | 32 images de rendu jetées, puis flou, rendu, refroidissement (`004` §4.2) | mode de référence sans historique ; aucune image jetée | `014` §3.19 |
| son | rendu en parallèle ; argument de lancement exigé (`004` §4.2) | rendu hors ligne daté sur la séquence | `020-audio/015` |

**Battre Unreal.** Pas de réchauffe du rendu, donc pas de coût caché par plan (Unreal : jusqu'à 32 images jetées par défaut, `004` §4.2). Une **empreinte de recette** écrite dans chaque fichier : version du moteur, empreinte de la scène, réglages, instant exact, graine. Une image se **vérifie** en la refaisant. Banc : `prep-film-math-sure` (deux lancements, mêmes octets ; coût de `safe` contre `fast`).

### 2.6 L'accumulation (flou de mouvement, anticrénelage, profondeur de champ)

- **Unreal** : échantillons temporels × spatiaux ; lecture GPU puis accumulation sur le CPU (`004` §4.2). Un défaut de la 5.7 perd des images après le premier plan quand le plan commence **entre** deux images avec plus d'un sous-échantillon **[source : https://forums.unrealengine.com/t/movie-render-queue-stops-writing-frames-after-first-shot-when-changing-sequencer-fps-ue-5-7/2677837, 2025-11-23 ; réponse du 2025-12-15]**. La 5.8 ajoute la profondeur de champ par accumulation : plusieurs points de vue d'ouverture rendus en différé **[source : https://www.unrealengine.com/news/unreal-engine-5-8-is-now-available, 2026-06-23 ; résumé https://cginterest.com/2026/06/18/…]**.
- **Unity Recorder** (HDRP seulement) : intervalle d'obturateur, **profil d'obturateur** (poids par sous-image), nombre d'échantillons ; accumulation aussi pour le tracé de chemin **[source : https://docs.unity.cn/Packages/com.unity.recorder@5.1/manual/RecordingAccumulationMotionBlur.html]**. Gigue de Hammersley, d'après un résumé tiers **[source : https://deepwiki.com/needle-mirror/com.unity.recorder/8.1-accumulation-and-temporal-effects, 2025-05-23 ; code non relu]**.
- **Houdini (husk)** : arrêt à un pourcentage d'échantillons, reprise depuis le point de contrôle pour affiner **[source : page husk ci-dessus]**.

**Battre Unreal.**

1. L'échantillon *k* de l'image *n* a un instant, un décalage de pixel et un point d'ouverture qui sont des **fonctions pures** de (*n*, *k*). Un plan qui commence entre deux images ne change rien **[inférence]**.
2. On garde l'accumulateur en **somme et poids** de 32 bits, la division n'arrive qu'à la sortie. On peut donc **ajouter des échantillons plus tard** et obtenir les mêmes octets que N+M échantillons d'un coup, si l'ordre de somme est fixe **[inférence]**. Unreal ne sait pas affiner un plan fini ; husk le sait.
3. L'accumulation se fait sur la carte graphique : aucune lecture par échantillon **[inférence ; à mesurer]**.
4. Le profil d'obturateur est une courbe à poids rationnels, lue dans la caméra (§2.4).

Choix de la suite de points (Hammersley, hachage PCG, Owen sur Sobol de Burley, JCGT 2020) : **banc**, aucun choix sur papier. La page de Burley n'a pas pu être relue ici **[non vérifié]**. Banc : `prep-film-accumulation`. Le rapport à l'image de référence est celui de `T-FILM-5`.

### 2.7 Les effets à état (particules, tissu, fluides, physique)

**Ce que c'est.** Un effet à état dépend de ses pas passés. C'est le seul cas où « évaluer à l'instant t » ne suffit pas.

- **Unreal** : réchauffe de moteur, puis jusqu'à 32 images de rendu jetées ; des réchauffes de couche ; des fuites de mémoire signalées sur de longues séquences (2 à 3 h à 1080p) **[source : https://forums.unrealengine.com/t/movie-render-queue-long-sequence-memory-leak-crashes-after-2-3-hours-ue5-6-1080p-64gb-ram/2636773, 2025-08-10 ; cause non établie]**.
- **Houdini, simulations** : l'option « Save Checkpoints » écrit chaque image sur disque ; la simulation ne cuit que les images **après le dernier point de contrôle valide**. Exemple de la page : un cache à l'image 50, saut à l'image 100, la cuisson reprend à 50. Un nœud « File » doit lire les 50 premières **[source : https://www.sidefx.com/docs/houdini/nodes/obj/dopnet.html, lu le 2026-12-18]**.

**Battre Unreal.** Trois classes d'effet, déclarées par l'effet lui-même :

| Classe | Définition | Saut à l'instant t | Exemple |
|--------|------------|--------------------|---------|
| pure | position = f(graine, âge, t) | aucun coût | émetteurs analytiques |
| à points de contrôle | état copié toutes les K images ; ordre stable (DEC-349) | restaurer le plus proche, rejouer sans rendre | tissu, particules à collisions |
| en cache | fichier cuit à l'avance | lecture | fluides lourds |

**Reprise** : le point de contrôle d'état est sur disque avec l'image (§2.10). Rejouer des pas sans rendre coûte une fraction d'une image rendue **[inférence ; à mesurer]**. Banc : `prep-film-points-de-controle` (octets et ms par point selon K ; saut contre rejeu depuis 0).

### 2.8 Sorties d'image et couleur

- **OpenEXR** : 3.4.0 (2025-09-05) ajoute HTJ2K sans perte (royalty-free, norme ITU T.814) ; 3.4.18 (2026-11-08) corrige un excès de mémoire à l'écriture, surtout avec DWA **[source : https://openexr.com/en/latest/news.html ; https://github.com/AcademySoftwareFoundation/openexr/releases/tag/v3.4.18]**. Un guide tiers dit que la 3.5 (2026-09) ajoute LJ2K (HTJ2K avec perte) et ZSTD **[source : https://mint.gg/guides/what-is-an-exr-file, 2026-12-08 ; version non confirmée par l'ASWF : non vérifié]**.
- **HTJ2K, mesures** : plus petit que ZIP et PIZ sur la suite SPARKS_ACES de Netflix **[source : Lemieux et Smith, ASWF, 2024-09, résumé]** ; mais « ne dépasse pas ZIP, ZIPS, PIZ » en taux et en vitesse avec OpenJPH **[source : https://github.com/MatsValgaeren/gradwork-HTJ2K-OpenEXR, 2026-02-02]** ; légèrement meilleur taux, décodage 2 fois plus lent, sur MacBook Pro M4 Max **[source : https://aras-p.info/blog/2025/07/08/Lossless-Float-Image-Compression, 2025-07-08]**. Conclusion de la source : ZIP par défaut.
- **Crate `exr` 1.74.3** (2026-11-09, BSD-3-Clause, « sans aucun unsafe », « actively-developed ») : RLE, ZIP, PIZ, PXR24, B44 ; DWAA et DWAB lus depuis 1.74.1 (2026-07-08), **écrits depuis 1.74.2 (2026-07-10)** ; transformée DWA 50 fois plus rapide sur NEON en 1.74.3 ; HTJ2K « pas encore supporté » ; données profondes : lecture seulement RLE et ZIP **[source : https://docs.rs/crate/exr/latest/source/CHANGELOG.md et https://docs.rs/exr/latest/exr/compression/enum.Compression.html]**. La page de l'énumération dit encore « encodage DWA non implémenté » : elle est en retard sur le journal. **À trancher par banc.**
- **Unreal 5.8** ajoute DWAA et DWAB aux nœuds EXR du graphe **[source : notes de version 5.8]**.
- **OpenColorIO 2.6.0** (2026-10-01) : lecture et écriture du format CLF SMPTE ST 2136-1, configurations ACES intégrées, base de la plate-forme de référence VFX 2027 **[source : https://github.com/AcademySoftwareFoundation/OpenColorIO/releases/latest]**. On lit les configurations et on écrit les opérateurs en Rust (`T-FILM-10`, DEC-155).

**Battre Unreal.** EXR multicouche en 32 bits, **écrit par un code Rust sans `unsafe`**, sur toutes les plateformes. Défaut ZIP, DWAB pour les aperçus, HTJ2K seulement si un banc le justifie. La recette (§2.5) est dans l'en-tête : décoder une image, c'est savoir la refaire.

### 2.9 Sorties vidéo, licences et brevets

| Sortie | Licence ou brevet | Plateformes | Décision |
|--------|-------------------|-------------|----------|
| suite d'images EXR, PNG, JPEG | formats libres | toutes | **base**, toujours écrite |
| WAV | libre | toutes | **base** |
| H.264, HEVC | pools de brevets à redevance **[source : https://www.via-la.com/licensing-2/avc-h-264/]** ; échéances **[non vérifié]** | VideoToolbox, Media Foundation, VAAPI | encodeur **du système** seul |
| AV1 | licence AOM sans redevance entre ses membres **[source : https://aomedia.org/license/patent-license]** ; pool Sisvel : 1 941 brevets, 21 titulaires, environ la moitié du marché, 0,32 € ou 0,24 € par produit grand public **[source : https://www.sisvel.com/insights/sisvel-has-licensed-half-the-av1-market-while-bringing-much-needed, 2025-07-31 ; tarifs recopiés par https://bendenpatent.com/programs/sisvel-av1]** ; Sisvel : la promesse ne lie pas les tiers **[source : https://www.sisvel.com/insights/a-new-codec-is-not-another-layer-of-the-onion, 2026-11-05]** | Vulkan Video : extension d'encodage AV1 **ratifiée** le 2024-09-23, « aucune revendication connue » **[source : https://registry.khronos.org/vulkan/specs/latest/man/html/VK_KHR_video_encode_av1.html]** ; Apple : M2 Max code H.264, HEVC et ProRes, pas AV1 **[source : communiqué 2023-01-17 ci-dessous]** ; M3 et M4 : décodage AV1 seul **[source : https://support.apple.com/en-us/121553 et https://support.apple.com/en-us/117736]** | encodeur du système seul ; **ni `rav1e` ni SVT-AV1 livrés** |
| ProRes | fermé ; Apple liste les produits autorisés (Unreal y figure) et dit que les mises en œuvre non autorisées, FFmpeg compris, « peuvent » donner des erreurs **[source : https://support.apple.com/en-us/118584, 2026-11-06]** | M2 Max : deux moteurs de codage ProRes **[source : https://www.apple.com/newsroom/2023/01/apple-unveils-m2-pro-and-m2-max-next-generation-chips-for-next-level-workflows, 2023-01-17]** | macOS, encodeur du système seul. Il gagne 1 à 3,4 dB de PSNR sur `prores_ks` à profil égal **[source : https://github.com/AcademySoftwareFoundation/EncodingGuidelines/blob/main/EncodeProres.md]** |
| APV (OpenAPV) | code BSD-3-Clause, ASWF, poussé le 2026-11-10 ; le README dit « sans redevance », techniques de plus de 20 ans ; **brevets non lus** **[source : https://github.com/AcademySoftwareFoundation/openapv]** | processeur, NEON et AVX | **module facultatif éteint**, après le conseil (Q-C) |
| DNxHR | **[non vérifié]** | — | non étudié |

- **Crates Rust** : `rav1e` 0.8.1 (2025-06-16, BSD-2-Clause ; dépôt actif, poussé le 2026-12-14, 271 issues ouvertes) ; `mp4` 0.14.0 (2023-08-01, MIT : **abandonné**) ; `openh264` 0.9.10 (BSD-2-Clause, 2026-11-10 : le code est libre, mais la licence de brevets de Cisco ne couvre que ses binaires **[non vérifié]**) ; `vk-video` 0.3.1 (MIT, 2026-04-27) **[source : crates.io et GitHub, API lues le 2026-12-18]**. SVT-AV1 v4.3.1 (2026-11-19) : licence **[non vérifié]**.
- **Brevet** : US 11,539,979 B2 (B1 Institute, dans la liste Sisvel d'AV1), revendication 1 : décoder une image en lisant **un seul indice** qui choisit une division de bloc parmi non-division, deux divisions en quatre, division binaire, division ternaire ; échéance 2037-10-13 **[source : Google Patents, lu le 2026-12-18]**. Écrire un codeur ou un décodeur AV1 dans notre moteur nous met dans ce champ. **Autre voie (DEC-332)** : le moteur écrit des images ; la vidéo vient du système, dont le fabricant tient la licence **[inférence]**.

**Conteneur.** L'encodeur du système rend des échantillons ; un conteneur MP4, MOV ou MKV les range. Les API du système le font (AVAssetWriter, Media Foundation) **[inférence : connaissance, non relue]**. Aucune crate de muxage saine n'est retenue ici **[non vérifié]**.

**Battre Unreal.** Unreal demande un greffon par codec (ProRes, DNx) et n'écrit le MP4 intégré que sous Windows (`004` `SEQ-F9`, **[source : https://dev.epicgames.com/documentation/en-us/unreal-engine/cinematic-render-settings-and-formats-in-unreal-engine]**). Chez nous : un seul chemin lancé sans fenêtre ; les suites d'images partout ; la vidéo par le meilleur encodeur du système ; **le repli est visible** (EX-16). Banc : `prep-film-codecs-systeme` (débit par codec ; présence par plateforme ; mesurable sur macOS seulement).

### 2.10 La reprise après coupure

- **Blender** : « Overwrite » éteint saute les images dont le fichier existe ; « Placeholders » crée un fichier vide au début de chaque image. Après un plantage, le fichier vide reste, et **toutes les machines sautent cette image pour toujours** **[source : https://docs.blender.org/manual/en/latest/render/output/properties/output.html, 2026-12-10 ; effet : https://fxrender.com/blog/blender-render-multiple-computers, 2026-11-28 ; https://superrendersfarm.com/article/where-does-blender-save-renders, 2026-12-15]**. Les films vidéo ne reprennent pas **[source : https://github.com/tdoukinitsas/RenderQ, outil tiers]**.
- **Unreal** : on a signalé « tuer la fenêtre, relancer le travail » **[source : forum Epic, 2020-12-09]** ; la reprise n'est pas lue (`004` §4.2) ; un travail de rendu à haute résolution reprend à la première image manquante dans un outil **tiers** **[source : https://knowledge.offworld.live/en/articles/5627387-resume-or-re-render-part-of-a-render, 2026-11-27]**. Cela dit que le besoin existe.
- **macOS** : `fsync` ne garantit pas l'écriture sur le disque ; il faut `F_FULLFSYNC` **[source : page de manuel Apple `fsync(2)`, https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fsync.2.html ; SQLite, https://www.sqlite.org/pragma.html : « seul Mac OS X le prend en charge »]**.

**Battre Unreal.** Protocole : (1) écrire l'image dans un fichier temporaire ; (2) `fsync` (`F_FULLFSYNC` sous macOS) ; (3) renommer en nom final ; (4) ajouter une ligne au manifeste : numéro d'image, empreinte du contenu, empreinte de la recette. Une image est **valide** quand son fichier et sa ligne se vérifient. Un fichier vide ou partiel n'est jamais pris pour une image **[inférence]**. L'empreinte de recette interdit de mélanger deux versions d'un travail. Banc : `prep-film-reprise` (tuer à 100 instants au hasard ; mêmes octets à la fin) et `prep-film-ecriture-atomique` (coût de `F_FULLFSYNC` à 4K).

### 2.11 Production virtuelle : ce qui touche le séquenceur

Le suivi de caméra, le mur de LED, la synchronisation de machines sont traités en `023-…/013` §4 et par P9. Ce qui reste au séquenceur : une **horloge extérieure** (code temporel, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16), des noms de plan et de prise, et le même rendu sur un mur de plusieurs machines. Unreal 5.8 ajoute nDisplay au graphe de rendu et passe Live Link Hub en « prêt pour la production » **[source : https://forums.unrealengine.com/t/unreal-engine-5-8-released/2729274, 2026-06-17]**. Notre avantage : une séquence qui est une fonction pure de l'instant donne **la même image sur chaque machine du mur** sans rejeu **[inférence ; banc de P9]**.

### 2.12 Brevets du séquenceur : revendication 1 lue

Les dates viennent de Google Patents, lues le 2026-12-18. Je ne lis que la revendication 1.

| Brevet | Titulaire, dates | Revendication 1, résumée | Autre voie pour nous |
|--------|------------------|---------------------------|----------------------|
| **US 6,686,918 B1** | Avid ; priorité 1997-08-01, déposé 1998-03-27, accordé 2004-02-03 | montage non linéaire d'animations 3D : éléments en clips sur des pistes ; recomposition ; nouveau rendu **indépendant** selon l'étendue de chaque modification | **Expiré** : vingt ans après le dépôt, donc 2018-03-27 **[inférence]**. Ceci corrige `013` (« déposé vers 1999-2000 ») |
| **US 8,134,558 B1** | Adobe ; déposé 2007-12-06, accordé 2012-03-13 ; état « actif », échéance estimée **2030-12-20** | outil d'animation : paires de **clés « non errantes »**, chaque clé comportant **une image** de l'objet ; on forme une **unité éditable en temps** ; changer sa durée repositionne les clés en gardant la proportion | Nos clés portent des **valeurs de propriété**, jamais une image. L'échelle d'une sélection de clés est un geste qui réécrit des instants ; aucune unité persistante n'est formée **[inférence]**. Ceci corrige `013` (« vers 2027 ») |
| **US 11,508,116 B2** | Unity IPR ; priorité 2017-03-17 | caméra virtuelle qui garde le sujet dans une zone cible avec une zone de bord douce autour | voir §2.4 |
| **US 11,539,979 B2** | B1 Institute (liste Sisvel d'AV1) ; priorité 2016-10-04 ; échéance 2037-10-13 | décodage d'une image par un indice unique de division de bloc | voir §2.9 : pas de codec dans le moteur |

**Recherche sans résultat** : sur les séquenceurs d'Epic et d'Unity, avec l'interface publique de Google Patents (requêtes par titulaire, mots-clés « sequence », « tracks », « render queue »), je n'ai trouvé aucun brevet pertinent. **Une recherche ratée ne prouve rien** : à confier au conseil de DEC-172, avec la liste ci-dessus.

### 2.13 Les bancs publiés : matériel et limites

| Banc | Matériel et conditions | Ce qu'il prouve | Limite |
|------|------------------------|-----------------|--------|
| Aras Pranckevičius, compression de flottants, 2025-07-08 | MacBook Pro M4 Max ; clang 16.1, version Release ; ses propres images | ZIP par défaut tient ; HTJ2K : meilleur taux, plus lent | ses données ; avant la sortie de la 3.4 |
| Valgaeren, HTJ2K dans OpenEXR, 2026-02-02 | matériel **non lu** | OpenJPH ne dépasse pas ZIP, ZIPS, PIZ | travail d'étude ; matériel non dit |
| Lemieux et Smith, HTJ2K, 2024-09 | matériel **non lu** ; suite SPARKS_ACES de Netflix | HTJ2K le plus petit des sans-perte testés | résumé seul lu |
| `exr` 1.74.3, journal, 2026-11-09 | « ARM NEON » ; modèle **non dit** | transformée DWA environ 50 fois plus rapide | chiffre du mainteneur, sans protocole |
| ASWF, guide ProRes | FFmpeg 6.1.6, 9.0.2, 9.1 ; matériel **non dit** | `prores_videotoolbox` : 1 à 3,4 dB de PSNR de plus que `prores_ks` | PSNR ; VMAF presque égal |
| Forum Epic, 2025-08-10 | PC à 64 Go de RAM, 1080p, 1 500 à 2 000 images ; une personne | la mémoire monte, plantage après 2 à 3 h (5.6) | témoignage, pas un banc |

Aucun banc publié ne compare la reprise ou la reproductibilité de deux moteurs. Nos bancs du §7 comblent ce vide.

## 3. Ce qui fera de nous les meilleurs : la combinaison

**Ce que les autres font bien, et que nous gardons.**

| Qui | Ce qu'il fait bien |
|-----|--------------------|
| Unreal 5.8 | graphe de rendu « prêt pour la production », couches de rendu, isolation de lumières par couche, nommage par jetons, versions automatiques |
| Blender | un graphe d'évaluation sur copie ; une ferme sans coordinateur avec deux cases à cocher |
| Houdini | points de contrôle d'état, reprise d'un rendu progressif |
| Unity | profil d'obturateur en courbe ; enregistreur lancé depuis la ligne de temps |
| USD | obturateur relatif à l'image ; échange de l'animation |
| OpenTimelineIO | échange du montage |

**Ce qui est à la mode et ne convient pas.** HTJ2K par défaut : plus lent que ZIP aujourd'hui (§2.8). Un encodeur AV1 livré : pool de brevets (§2.9). Le « flick » comme type de temps : faux à 165 Hz et pour la demi-image (§2.1) ; `core` fait mieux. Les fichiers vides de Blender : promesse sans preuve (§2.10).

**Les cinq techniques qui battent Unreal.**

| # | Technique | Ce qu'Unreal fait | Gain | Source ou preuve | Banc |
|---|-----------|-------------------|------|------------------|------|
| 1 | **Évaluation pure à l'instant t sur un monde isolé**, plus points de contrôle d'état | rejeu du jeu, réchauffe, saut ; image N non refaisable seule | image N seule ; plages sur N processus ; aucune image jetée ; éditeur libre | Blender (graphe sur copie) ; Houdini (points de contrôle) ; `004` `SEQ-F1` | `prep-film-evaluation-pure`, `prep-film-points-de-controle` |
| 2 | **Instants exacts et échantillons d'obturateur rationnels** | 24 000 pas, 800,8 pas par image NTSC, 24,8 h | zéro image déplacée sur 24 h ; plan entre deux images sans défaut | §2.1 **[calcul]** ; `004` CL-1, CL-2 ; défaut 5.7 (§2.6) | `prep-temps-rationnel`, `prep-film-temps-sous-echantillons` |
| 3 | **Reprise par image, écriture atomique et recette dans l'en-tête** | pas de reprise lue ; Blender : fichier vide pris pour fini | reprise sûre ; image vérifiable en la refaisant | §2.10 ; Apple `fsync(2)` | `prep-film-reprise`, `prep-film-ecriture-atomique` |
| 4 | **Accumulation par échantillons purs, somme et poids en 32 bits, extensible** | CPU, lecture par échantillon, plan figé | affiner plus tard sans refaire ; mêmes octets que d'un coup | husk (reprise) ; Unity (profil d'obturateur) **[inférence]** | `prep-film-accumulation` |
| 5 | **Sorties : EXR Rust sans `unsafe`, vidéo par le système, repli visible, sans fenêtre** | un greffon par codec ; MP4 intégré sous Windows seulement ; Unity : pas de mode batch | même film sur toute plateforme ; aucun codec à brevet dans le moteur | §2.8, §2.9 ; DEC-184, DEC-332 | `prep-film-exr`, `prep-film-codecs-systeme` |

**Paris à mesurer** : coût de la copie de la scène ; coût d'un point de contrôle ; HTJ2K ; surcoût de `F_FULLFSYNC` ; précision de l'accumulation sur la carte graphique ; part de rejeu d'un effet à points de contrôle.

## 4. Une recommandation prouvée pour chaque Q-# ouverte

| Q | État | Recommandation en une ligne | Preuve |
|---|------|------------------------------|--------|
| Q-1 | tranchée (DEC-357) | la navigation sort du dossier 367 | — |
| Q-2 | tranchée (DEC-357) | la séquence écrit avant l'animation et la physique, à un point déclaré | — |
| Q-3 | tranchée (DEC-357, DEC-335) | copie de la scène | Blender évalue toujours une copie (§2.3) |
| **Q-4** | **ouverte** | Première version : **8 genres** : propriété (courbe sur tout champ réfléchi ; couvre transformation, visibilité, matière, lumière, fondu), plan de caméra, clip de squelette (`019` §3.36), événement, commande datée, audio (`020`), sous-séquence, apparition d'un objet dans la copie. Tout autre genre = propriété + événement | `T-FILM-3` exige déjà propriété, plan, événement, commande, sous-séquence ; `019` §3.41 compile le clip ; USD anime tout attribut par échantillons (§2.2) **[inférence]** ; banc `prep-pistes` |
| **Q-5** | **ouverte** | **Cycle refusé à l'édition ET au chargement** (parcours en profondeur avec ensemble « en cours », O(n)) ; **profondeur 16** en réglage ; la mère compose décalage et échelle en **une** transformation affine rationnelle par sous-séquence, à la compilation | la composition d'affines rationnelles reste une affine exacte en 128 bits **[calcul de principe]** : le coût d'exécution ne dépend pas de la profondeur ; la limite ne sert qu'à borner la pile de l'éditeur ; `004` CL-7 : Unreal ne refuse le cycle qu'à l'édition |
| Q-6 | tranchée (DEC-357) | vue réglable, première par défaut | — |
| **Q-7** | **ouverte** | Ordre total : **(instant, indice de piste, indice de section, indice d'événement dans la piste)** ; en arrière, **exactement l'inverse** ; chaque événement sort **une fois** par intervalle semi-ouvert (a, b] en avant, [b, a) en arrière ; un saut n'en émet aucun (`019` §3.41) | Unreal : tri non stable (`004` CL-5) ; la clé est totale, donc stable par construction ; essai de propriété : la liste avant, retournée, égale la liste arrière, sur 10^6 plages (`prep-film-ordre-evenements`) |
| **Q-8** (part « état ») | **partie ouverte** | Monde isolé tranché ; effet à état : **trois classes** (pure, à points de contrôle toutes les K images, en cache), déclarées par l'effet ; K par défaut = une seconde de film, réglable ; un effet **sans** classe est refusé en film | Houdini ne cuit que depuis le dernier point valide (§2.7) ; Unreal rejoue 32 images de rendu (§2.7) ; DEC-349 donne déjà l'ordre stable |
| **Q-9** (part « mécanisme ») | **partie ouverte** | Unité = image écrite (DEC-357) ; mécanisme : fichier temporaire, `fsync`, renommage, ligne de manifeste avec empreinte ; **recette** dans l'en-tête | Blender : fichier vide pris pour fini (§2.10) ; Apple : `F_FULLFSYNC` |
| Q-10, Q-11 | sorties du dossier (DEC-357) | navigation : spec à part | — |

## 5. Ce que les designs déjà écrits doivent prévoir

| Design, section | Demande |
|-----------------|---------|
| `core` §3.13 | un helper « cadence fille » : `Rate × n` exact, et le rejet d'un arrondi caché pour un instant d'obturateur |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 | `sample_at` accepte un `RationalTime` ; le mode image par image n'a aucun historique de rendu ; point d'écriture de la séquence déclaré (DEC-357) |
| `019-animation/017` §3.41, §3.46 | la piste de squelette est une fonction pure de t sur la copie ; la copie porte les points de contrôle de la classe A |
| `014-rendu-de-la-scene` §3.19 | profil « film » : `render.cull.ordered`, mode de calcul `safe`, résidence complète avant l'image, accumulateur somme et poids |
| `024-ombres-ciel-et-image` §3.66, §3.67 | échantillon *k* de l'image *n* : instant, pixel, ouverture = fonctions pures ; profil d'obturateur en courbe rationnelle |
| `032-…` (DEC-336) | résolution fixe en film : déjà dit ; aucune demande |
| `026-particules` | classe de l'effet (pure, points de contrôle, cache) et sérialisation de son état |
| `020-audio/015` | l'horloge du film date le son ; aucune demande de plus |
| `017`, `018` (chargement, registre) | « tout résident au plus fin avant l'image » pour le film |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `render.job.*` : soumettre, suivre, annuler, **reprendre**, **vérifier une image** |

## 6. Où le reste se range dans le plan

| Chantier | Ce qui y va |
|----------|-------------|
| P1 | déjà fait : temps, horloge, mode image par image |
| P3 | passes d'identifiants, mode de référence, caméra physique (en cours) |
| **P6, séquenceur et film** | les cinq techniques ; les huit genres de piste ; le jeu de commandes `render.job.*` |
| P7, P8 | formats d'export du jeu livré ; aucun film |
| P9 | horloge extérieure, mur de machines, suivi de caméra par OpenTrackIO |
| P10 | niveau à rayons du film ; accumulation à rayons sur les mêmes échantillons purs |

## 7. Bancs de préparation à écrire avant de choisir

| Banc | Il décide | Mesure |
|------|-----------|--------|
| `prep-film-temps-sous-echantillons` | forme des instants d'obturateur | exactitude sur 10^6 images à 119,88 et 59,94 ; coût par instant |
| `prep-film-evaluation-pure` | copie à l'écriture de la scène | image N seule = image N après lecture 0 à N, au bit près ; coût de la copie |
| `prep-film-points-de-controle` | valeur de K ; format | octets et ms par point ; saut contre rejeu |
| `prep-film-accumulation` | suite de points ; somme et poids | erreur contre l'image de référence selon le nombre d'échantillons ; extension de N à N+M |
| `prep-film-math-sure` | mode `safe` de Metal | deux lancements, mêmes octets ; coût contre `fast` |
| `prep-film-exr` | défaut de compression | débit d'écriture ZIP, PIZ, DWAB sur M2 Max avec `exr` ; relecture identique ; HTJ2K si disponible |
| `prep-film-codecs-systeme` | repli de la vidéo | débit VideoToolbox ; ce qui existe sur chaque plateforme (mesurable ici : macOS) |
| `prep-film-reprise` | protocole d'écriture | 100 coupures au hasard ; mêmes octets |
| `prep-film-ecriture-atomique` | coût du `F_FULLFSYNC` | ms par image 4K sur le disque interne |
| `prep-film-ordre-evenements` | clé d'ordre | propriété avant = inverse arrière, 10^6 plages |

## 8. Ce qui n'est pas vérifié

- **Unity Timeline** : liste des types de piste et type du temps non lus ; seul l'index de la documentation est lu.
- **Blender** : liaison caméra-marqueur par résumé tiers ; cadences fractionnaires et séquenceur vidéo non lus.
- **Houdini, Solaris** : seule la page de `husk` et celle des simulations sont lues ; Hydra et Karma non lus.
- **OpenEXR 3.5** (LJ2K, ZSTD) : seulement un guide tiers. **HTJ2K de Lemieux et Smith** : résumé seul.
- **Burley (Owen sur Sobol, JCGT 2020)** : page non relue (rendue par script). Jarzynski et Olano : relus par l'étude `030`.
- **Norme ST 12-3** (code temporel haute cadence), **OpenTrackIO** (licence de la spec) et **DNxHR** : non lus.
- **H.264, HEVC** : échéances des brevets non lues. **SVT-AV1**, **`openh264`** (brevets de Cisco) : licences non relues. **Encodage AV1 sur Apple** : un guide tiers parle d'encodage sur M5 ; la page d'Apple ne le dit pas ; je retiens « pas d'encodage » sur la machine de mesure.
- **Muxage de conteneur** : aucune crate saine retenue ; API du système non relues.
- **OpenAPV** : brevets non lus ; le README dit « sans redevance », rien d'autre.
- **Unreal 5.9** : une page de documentation porte ce numéro ; elle n'est pas relue. **Causes** des fuites de mémoire du forum : non établies.
- **Brevets** : revendications 2 et suivantes non lues ; recherche par titulaires d'Epic et d'Unity sans résultat utile ; échéances = estimation de Google ou calcul de vingt ans.
- **Aucune mesure** : tout gain de ce texte est une cible. Les calculs de §2.1 sont les seuls chiffres refaits.

## 9. Questions pour le mainteneur (la recommandation en premier, DEC-088)

1. **Q-A. Le moteur livre-t-il un encodeur vidéo logiciel (AV1) ?** A (recommandé) : non ; suites d'images, plus les encodeurs du système, repli visible : évite le pool Sisvel (1 941 brevets) et DEC-332 ; B : oui, `rav1e` en module éteint, après l'avis du conseil.
2. **Q-B. Un effet sans classe d'état est-il refusé en film ?** A (recommandé) : oui, il doit se déclarer pure, à points de contrôle ou en cache : sans cela, aucune reprise ni saut exact ; B : il se rejoue depuis 0, avec avertissement.
3. **Q-C. OpenAPV (BSD-3-Clause, ASWF) en module facultatif pour les plateformes sans ProRes ?** A (recommandé) : oui, éteint, après lecture des brevets par le conseil : codec intra libre de redevance d'après son README ; B : non.
4. **Q-D. Compression EXR par défaut du film ?** A (recommandé) : ZIP sans perte, DWAB pour les aperçus : choix de l'auteur du banc de 2025 et mesures de 2026-02-02 ; B : HTJ2K dès qu'une crate l'offre.

## Sources (lues le 2026-12-18 sauf mention)

- Unreal 5.8 : notes de version https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-5-8-release-notes ; annonce https://www.unrealengine.com/news/unreal-engine-5-8-is-now-available (2026-06-23) ; forum https://forums.unrealengine.com/t/unreal-engine-5-8-released/2729274 (2026-06-17) ; réglages de qualité https://dev.epicgames.com/documentation/unreal-engine/cinematic-rendering-image-quality-settings-in-unreal-engine ; formats https://dev.epicgames.com/documentation/en-us/unreal-engine/cinematic-render-settings-and-formats-in-unreal-engine.
- Forums Epic : 2025-11-23 (défaut 5.7), 2025-08-10 (mémoire), 2022-04-14 (streaming), 2020-12-09 (arrêt).
- Unity : Recorder 5.1.8 (2026-11-09), accumulation, limites ; Timeline 1.8.13.
- Blender : manuel 5.3 (2026-12-10) ; graphe de dépendances (documentation du développeur, notes 2.80, commit 2018-02-20, billet 2016-12-23).
- Houdini : `husk`, nœud `dopnet`. USD : OpenUSD 26.11.1 ; `UsdGeomCamera`. OpenTrackIO 1.0.1. OpenColorIO 2.6.0.
- OpenTimelineIO : 0.18.1 ; code de `RationalTime` (dépôt ASWF) ; issues 190 et 1927. Flicks : dépôt archivé (2017-02-28).
- OpenEXR : actualités, notes 3.4.0 à 3.4.18 ; crate `exr` 1.74.3 (journal, docs.rs) ; Aras Pranckevičius (2025-07-08) ; Valgaeren (2026-02-02).
- Vidéo : Apple (ProRes autorisés 2026-11-06 ; M2 Pro et M2 Max 2023-01-17 ; M3 2023-10-30 ; M4 Max) ; Sisvel (2025-07-31, 2026-09-10, 2026-11-05) ; AOM licence de brevets 1.0 ; Khronos `VK_KHR_video_encode_av1` ; ASWF guide ProRes ; OpenAPV ; crates.io (`rav1e`, `mp4`, `openh264`, `vk-video`, `openusd`) ; Via LA (AVC).
- Apple `fsync(2)` ; SQLite `PRAGMA fullfsync` ; Metal `MTLMathMode`.
- Brevets (Google Patents) : US 6,686,918 B1 ; US 8,134,558 B1 ; US 11,508,116 B2 ; US 11,539,979 B2.
- Dépôt : « Choix du mainteneur » des specs (DEC-181, 182, 201, 313, 323, 332, 335, 339, 349, 357) ; `03-techniques-de-pointe/03-physique.md` (`T-FILM-1` à `T-FILM-12`) ; `core` §3.13 ; `014` §3.19 ; `019` §3.36 à §3.46 ; `030` (hachage).
