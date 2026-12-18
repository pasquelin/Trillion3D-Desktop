# Étude de recherche : ombres, ciel et image — partie 5/5 : brevets, licences, bancs, non vérifié, sources
Index : [étude](002-etudes-etude-ombres-ciel-et-image.md)

Les marques : **source**, **inférence**, **non vérifié**.
Les brevets sont décrits **sans avis juridique** (DEC-161, DEC-199). Je n'ai lu que la **revendication 1** (la première), sur les pages de Google Patents, le 2026-12-18. Les dates d'expiration sont celles que calcule Google Patents (« expiration ajustée » ou « anticipée ») : ce sont des estimations, pas des faits de droit.

## 1. Brevets lus (revendication 1 entière)

| Id | Numéro | Titulaire | Dates | Revendication 1, résumée | Ce que cela touche chez nous | Voie d'évitement (inférence) |
|----|--------|-----------|-------|--------------------------|------------------------------|------------------------------|
| P1 | **US 12,746,467 B2** (publiée US 2023/0149811 A1) | Activision Publishing | déposé 2022-11-07 ; publié 2023-05-18 ; **accordé 2026-09-29** ; expiration ajustée 2044-09-29 | moduler la résolution des cartes d'ombre de plusieurs lumières d'une scène de jeu ; fixer une quantité de mémoire ; calculer la taille de chaque carte, la taille totale ; un facteur d'échelle composite par lumière ; **pendant l'exécution, appliquer uniformément le facteur composite à toutes les cartes** quand la taille totale dépasse un pourcentage de la mémoire fixée | DEC-294 (1) : budget mémoire et repli ; atlas de DEC-160 | repli **ordonné par lumière** (rang, palier, fréquence, méthode), jamais un facteur commun à toutes les cartes |
| P2 | **US 12,315,068 B2** « Efficient real-time shadow rendering » | Warner Bros Entertainment | déposé 2024-02-15 ; **accordé 2025-05-27** ; expiration anticipée 2040-07-27 | allouer des cartes d'ombre discrètes à **résolutions différentes** par lumière ; **les comprimer en quantifiant chaque texel** ; les ranger dans une structure pour un **groupe de fils de calcul par tuiles** ; les afficher | atlas à tailles variables, profondeur 16 bits, éclairage par tuiles | ne pas **comprimer par quantification** des cartes d'ombre pour les lire dans un groupe de fils par tuiles ; lecture du conseil sur « 16 bits » (**non tranché**) |
| P3 | **US 11,810,241 B2** (publiée US 2023/0316630 A1) | Electronic Arts | déposé 2022-03-31 ; **accordé 2023-11-07** ; expiration ajustée 2042-06-02 | carte d'ombre pour trouver les pixels à l'ombre ; moyenne de luminosité des voisins ; ensemble de pixels de **bord proches d'un occulteur** (sous une distance seuil) ; pour eux, **tracé de rayon** vers la lumière ; ces pixels prennent la valeur du rayon, les autres celle de la carte | ombres hybrides de `025 §2.5` (rayons aux pixels incertains) ; ombre de contact | ne pas tracer de rayon de scène **seulement aux pixels de bord proches d'un occulteur** après une carte ; l'art antérieur d'AMD (2021, `025 §2.5`) précède la priorité de 2022 : validité **non tranchée** |
| P4 | **US 11,308,684 B2** « Ray-tracing for auto exposure » | NVIDIA | priorité 2020-08-17 ; accordé 2022-04-19 ; expiration anticipée 2040-08-17 ; suite US 19/011,060 déposée 2025-01-06 | tirer des rayons depuis la caméra ; trouver des sujets ; placer des **posemètres virtuels** ; échantillonner la lumière incidente par rayons depuis eux ; en tirer une exposition ; rendre avec | exposition (partie 4, §5) | rester sur l'histogramme et les sondes ; pas de posemètres par rayons |
| P5 | **US 9,582,929 B2** « Dynamic skydome system » | Confetti Interactive (cédé à W. Engel en 2021) | déposé 2014-06-02 ; accordé 2017-02-28 ; expiration ajustée 2035-02-10 | accumuler dans une texture GPU profondeur et poids par objet avec trois formules de mélange (`DepthAcc`, `DepthWeightAcc`, profondeur finale = rapport) ; lecture lissée par interpolation bilinéaire ; reconstruction de profondeur ; éclairage de tous les objets accumulés en une passe | nuages, transparence (profondeur moyenne pondérée) | ne pas écrire ces trois formules de mélange ; la profondeur moyenne de Frostbite est calculée dans la marche, non par ces formules (risque **faible**) |
| P6 | **GB2643037A** ; **EP4687106A1** ; US 19/284,557 | Sony Interactive Entertainment | priorité 2024-07-30 ; publié 2026-02-04 ; **demandes** | échantillonner un effet volumétrique sur une grille 3D à une première résolution ; **agrandir par interpolation entre échantillons** vers une résolution plus haute ; produire l'image avec le résultat. Dépendantes : froxels, bicubique, tranches de profondeur | brouillard volumétrique (partie 3, §3.7) | ne pas agrandir une grille de froxels vers une grille plus fine ; lire en trilinéaire est l'usage ordinaire |
| P7 | **GB2643549A** ; US 19/301,780 | Sony Interactive Entertainment | priorité 2024 (date exacte non lue) ; demande | idem, mais l'agrandissement est fait par un **modèle d'apprentissage** | idem | aucun réseau pour les froxels |
| P8 | **US 7,710,418 B2** | Linden Acquisition (Windward Mark) | déposé 2005-02-04 ; accordé 2010-05-04 ; **expiré** (état « Expired – Lifetime », expiration 2026-04-10) | simulation en temps réel du phénomène d'éclairage atmosphérique (Rayleigh, Mie) par un moteur de simulation | atmosphère | aucun risque aujourd'hui |
| P9 | **US 8,009,168 B2** ; **US 8,190,403 B2** | Microsoft | déposés 2007 ; accordés 2011 et 2012 ; état « Expired – Fee Related » | milieu diffusant par modèle de fonctions radiales ; harmoniques sphériques | brouillard | aucun risque aujourd'hui |
| P10 | **US 9,761,001 B2** « Filtered shadow mapping » | Intel | déposé 2014-09-25 ; accordé 2017-09-12 | résumé seulement : ombres floutées par le mouvement avec couches ; **revendication 1 non lue** | non concerné d'après le résumé | — |
| P11 | **US 8,648,856 B2** « Omnidirectional shadow texture mapping » | NVIDIA | priorité 2002-07-10 | revendication 1 non lue ; carte d'ombre en cube | cubes d'ombre | échéance de 20 ans passée (**inférence**) |
| P12 | **US 2018/0357780 A1** (US 10,650,544 B2) | Sony Interactive Entertainment | priorité 2017-10-06 | deux cartes d'ombre (haute et basse résolution), **zone fovéale** ; hors de la zone, rendre avec la seconde carte | seulement si l'on suit le regard (VR) | non concerné tant qu'aucune fovéation |

**Ce que je n'ai pas lu.** L'état juridique réel, les paiements de maintien, les familles hors des États-Unis, les revendications 2 et suivantes sauf pour P6. Google Patents a refusé plusieurs pages (503) ; elles ont été relues par une seconde requête. **non vérifié** : tout ce qui n'est pas la revendication 1.

**Brevets déjà connus du dossier et qui restent dans la règle** : US 10,116,916 B2 (NVIDIA, écrêtage par variance), US 11,783,455 B2 (écrêtage d'historique pour le débruitage, **non lu**), les brevets d'Activision sur les décalques (US 12,064,688) et sur la transparence à voxels adaptatifs (T-NON-34). Voir `032` §3.1 et `015/003-…` §6.

## 2. Recherches de brevets sans résultat utile

- **Cascades de cartes d'ombre** (découpe, cache) : une recherche n'a rendu que P1, P2 et des demandes chinoises sur le cache de cascades en tuiles (CN117765151B, titre vu seulement). Aucune revendication lue. **non vérifié**.
- **Nuages volumétriques temps réel** : aucun brevet de jeu trouvé (les résultats étaient hors sujet ou anciens). **non vérifié**.
- **Tonalité HDR adaptative à la crête** : de nombreuses familles de Dolby (« display management ») apparaissent. Aucune lue. **non vérifié**. Un nom à surveiller : le brevet couvre en général le **transport de métadonnées** et des courbes précises, non l'idée générale d'une courbe paramétrée. **inférence**.
- **Exposition par histogramme dans un jeu** : un brevet chinois (CN114359021A) et des brevets d'édition d'image ; rien lu en détail. **non vérifié**.
- **Atmosphère à tables** (Bruneton, Hillaire) : pas de brevet trouvé. **non vérifié** (absence dans une recherche).

## 3. Licences des codes et des données

La liste blanche de `deny.toml` : MIT, Apache-2.0 (et avec exception LLVM), BSD-2-Clause, BSD-3-Clause, ISC, Zlib, CC0-1.0, Unicode-3.0. MPL-2.0 et CDLA-Permissive-2.0 sont refusées (DEC-061).

| Élément | Licence relevée | Recommandable ? | Source |
|---------|-----------------|-----------------|--------|
| Code de Bruneton (atmosphère précalculée) | BSD-3-Clause, © 2017 É. Bruneton | **oui** | [S3] |
| Code d'exemple de Hillaire (Epic) | MIT, © 2020 Epic Games | **non** à cause de DEC-071 (code de l'éditeur de l'app de référence) : on lit l'article | [S4] |
| Implémentation Rust de Bevy | dépôt Bevy ; licence **non relue** | lecture de comparaison seulement, tant que la licence n'est pas lue | [S5] |
| CosmoScout VR (atmosphère de Mie, réfraction, éclipses) | MIT ; fichiers de Bruneton en BSD-3 | **oui** (code) | [S8] |
| Modèle de Prague (code) | Apache-2.0 | **oui** (code) ; l'usage prévu est un étalon de banc | [S9] |
| Modèle de Prague (fichiers de coefficients) | **non vérifiée** | non, tant que non lue | [S9] |
| Ombres de contact de Bend Studio | Apache-2.0, © 2023 Sony Interactive Entertainment | **oui** (code), avec avis et brevet P3 à faire lire | [S22] |
| Exemple de code de Gran Turismo 7 | MIT d'après la presse ; **non vérifié** à la source | à confirmer | [S32] |
| Textures de bruit bleu de C. Peters | CC0 | **oui** | [S35] |
| Masques de bruit bleu spatio-temporels (Wolfe 2022) | **non vérifiée** | non, tant que non lue | [S35] |
| Paquet de nuages de Nubis³ (voxels, bruit, champ de distance) | **aucun fichier de licence** | **non** | [S14] |
| Gaia DR3 | **contradiction** : CC BY-NC 3.0 IGO (page d'archive d'ESA) contre CC BY-SA 3.0 IGO (autres pages d'ESA) | **non** avant lecture par le conseil | [S11] |
| NASA Deep Star Maps 2020 | produit NASA ; dérivé de Hipparcos-2, Tycho-2 et Gaia DR2 ; licence effective **non vérifiée** | **non** avant lecture | [S12] |
| Débruiteur d'ombres du fabricant | licence fermée | **non** | `025 §2.6` |

## 4. Bancs de préparation proposés

Un banc à la fois, sur la machine de mesure du moment (DEC-148 : ce n'est pas une référence). Les noms `B-oci-n` ne reprennent pas ceux de `025` (B-om-n) ni de `032` (B1 à B18).

| Banc | Mesure | Compare | Sert à |
|------|--------|---------|--------|
| `B-oci-1` gel | passes enregistrées et ms d'ombres, ciel, nuages, brouillard, exposition sur une scène fixe, puis avec un soleil lent | l'état d'Unreal de `001 §4.10` (calculé, jamais mesuré) | valider « rien recalculé quand rien ne change » |
| `B-oci-2` cascades | ms par image selon la vitesse de caméra ; texels par pixel par tranche | cache à défilement contre redessin complet | cache de cascade et repli de bande neuve |
| `B-oci-3` filtrage | erreur FLIP et du masque de visibilité contre le rendu de référence ; coût | PCF en unités du monde, ombres moments, noyau 5 × 5 d'Unreal | pénombre stable ; décider les ombres moments au loin |
| `B-oci-4` exposition | images trop claires ou sombres, pompage, marge de plage lors d'un saut de lumière | tampon GPU sans copie processeur, avec et sans valeur a priori | DEC-294 (5) |
| `B-oci-5` ciel | erreur contre le modèle de Prague ; ms ; seuil de changement du soleil ; transmittance par pixel contre teinte unique | tables de Hillaire, avec et sans phase par Mie | ciel, lumière du ciel |
| `B-oci-6` perspective aérienne | bandes visibles, voile lointain compté deux fois | tranches linéaires contre non linéaires ; profondeur adaptée au monde | `EX-10` |
| `B-oci-7` nuages | ms, mémoire, erreur FLIP, traînées | grille de lumière et saut du vide contre 80 échantillons d'ombre ; 2,5D contre voxels | choix de représentation (Q2) |
| `B-oci-8` brouillard | ms, mémoire, scintillement, erreur | grille de 160 × 90 × 64 contre 240 × 135 × 128 ; historique par min/max contre aucun | un seul volume ; historique sans brevet |
| `B-oci-9` transparence | ms, mémoire, erreur | mémoire de tuile sur Apple contre WBOIT | étend le banc B7 de `015` |
| `B-oci-10` fin d'image | ms, bande passante, énergie | bloom pyramidal contre six gaussiennes ; exposition locale ; bruit bleu | `032` B6, B8, B9 |
| `B-oci-11` licences | lecture des licences de Prague (données), du code GT7, de Gaia, de la NASA, du bruit spatio-temporel | — | levée des points « non vérifié » de la partie 2 et de la partie 4 |
| `B-oci-12` repli d'ombres | qualité et coût d'un repli ordonné par lumière contre un facteur commun | deux politiques de repli | éviter P1 |

## 5. Ce qui n'est pas vérifié

**Budget.** Environ 55 recherches web, environ 25 pages lues en entier ou en grande partie, 13 pages de brevets ouvertes. Je n'ai pas eu le budget pour tout ce qui suit.

**Outils.** Mon outil de lecture ne lit pas les fichiers PDF. Les diapositives de Nubis³, de Gran Turismo 7 et l'article de Hillaire (2020) n'ont donc pas été lus. J'ai utilisé des résumés, des notes de tiers ou des extraits de recherche, marqués comme tels.

**Techniques et chiffres.**
- Article de Hillaire (2020) : coûts, paramétrage de la table de vue du ciel, dépendance à l'orientation de la caméra.
- Nubis³ : tous les chiffres sont de **seconde main** (notes d'un projet tiers qui cite les diapositives).
- Gran Turismo 7 : le contenu vient d'un article de presse et d'un extrait ; la licence MIT n'est pas confirmée à la source.
- Ombres moments : licence du code de référence ; absence de brevet seulement dans une recherche.
- Ombres de contact de Bend : coût en ms ; largeur d'onde de calcul sur les GPU Apple ; aucun chiffre ni ici ni dans `025`.
- Papier « leak tracing » (2024) : lieu de publication, code, licence, coût.
- Papiers de 2026 sur les ombres, les nuages : lus par résumé seulement ; matériel des chiffres non lu.
- Unreal 5.8 : « Prefiltered Distant », FSSS : notes de version seulement. Rien lu sur Unreal 6.
- Snowdrop, Microsoft Flight Simulator 2024 : aucune source technique.
- Éphéméride (position du soleil et de la lune), météo (pluie, neige), surfaces mouillées : **non cherchés**.
- Exposition locale : aucun état de l'art récent lu.
- Windows, Vulkan et Linux pour le HDR : détails **non vérifiés** (sources tierces ou aucune).
- Matériel : aucun chiffre sur la machine de mesure (M2 Max) pour ces techniques. Aucun banc lancé.
- Papier « What is HDR? » et papier de tonalité perceptuelle temps réel : titres seulement.

**Brevets.** Voir §1 : revendication 1 seule ; états juridiques non vérifiés ; Dolby, cascades, nuages : rien de lu.

## 6. Sources

Les pages lues le 2026-12-18 portent « lu ». Les « extraits » viennent des résultats de recherche sans ouvrir la page. Une page de forum, de blog ou de dépôt personnel est une **source faible**.

- **S1** Hillaire, « A Scalable and Production Ready Sky and Atmosphere Rendering Technique », Computer Graphics Forum 39(4), p. 13–22, juillet 2020. https://onlinelibrary.wiley.com/doi/10.1111/cgf.14050 (résumé lu). PDF : https://sebh.github.io/publications/egsr2020.pdf (illisible par l'outil).
- **S2** Hillaire, « Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite », SIGGRAPH 2016, cours Physically Based Shading. https://slideshare.net/slideshow/physically-based-sky-atmosphere-and-cloud-rendering-in-frostbite/78314147 (diapositives et notes, lu) ; PDF d'EA : https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf.
- **S3** Bruneton et Neyret, « Precomputed Atmospheric Scattering », CGF 27(4), 2008 ; code https://github.com/ebruneton/precomputed_atmospheric_scattering (BSD-3-Clause, © 2017 É. Bruneton, extrait de recherche).
- **S4** Licence du dépôt d'exemple de Hillaire : https://raw.githubusercontent.com/sebh/UnrealEngineSkyAtmosphere/master/LICENSE (lu : MIT, © 2020 Epic Games).
- **S5** Bevy 0.18, 2026-01-13 : https://bevy.org/news/bevy-0-18 (lu) ; code : https://github.com/bevyengine/bevy/blob/main/crates/bevy_pbr/src/atmosphere/mod.rs (lu).
- **S6** Schneegans, Zeumer, Gilg, Gerndt et coll., « Physically Based Real-Time Rendering of Atmospheres using Mie Theory », CGF, Eurographics 2024. https://onlinelibrary.wiley.com/doi/10.1111/cgf.15010 (extraits lus) ; diapositives : https://cgvr.informatik.uni-bremen.de/papers/cgf24/1076_full.pdf.
- **S7** Schneegans, Gilg, Ahlers, Zachmann, Gerndt, « Physically Based Real-Time Rendering of Eclipses », CGF 44(2), 12 avril 2025. https://onlinelibrary.wiley.com/doi/full/10.1111/cgf.70017 (extraits lus, tables 1 et 2).
- **S8** CosmoScout VR : https://github.com/cosmoscout/cosmoscout-vr (MIT) ; version 1.10.0, 2025-01-27 : https://zenodo.org/records/14748678 ; plugin d'atmosphères : `plugins/csp-atmospheres/README.md` (fichiers de Bruneton en BSD-3), extraits lus.
- **S9** Prague Sky Model : https://github.com/PetrVevoda/pragueskymodel (Apache-2.0, extrait) ; Wilkie et coll. 2021 ; Vevoda et coll. 2022, https://cgg.mff.cuni.cz/wp-content/uploads/2022/09/vevoda_2022_infrared_sky.pdf (extrait).
- **S10** Jensen, Durand, Stark, Premoze, Dorsey, Shirley, « A Physically-Based Night Sky Model », SIGGRAPH 2001. https://graphics.stanford.edu/~henrik/papers/nightsky/nightsky.pdf (extrait).
- **S11** Licences de Gaia DR3 : https://esdcdoi.esac.esa.int/doi/html/data/astronomy/gaia/DR3.html (CC BY-NC 3.0 IGO, extrait) ; https://cosmos.esa.int/web/gaia/iow_20230613 (CC BY-SA 3.0 IGO pour des images, extrait) ; paquet PyPI `gaia-catalog` (extrait).
- **S12** NASA SVS, « Deep Star Maps 2020 » : https://svs.gsfc.nasa.gov/4851 (extrait).
- **S13** `pl-sky`, prototype d'atmosphère à petites tables : https://github.com/hoffstadt/pl-sky (extrait ; **source faible**).
- **S14** Schneider, « Nubis³ », SIGGRAPH 2023, Advances in Real-Time Rendering. https://guerrilla-games.com/read/nubis-cubed (lu, 2023-08-05). Diapositives : https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf (non lues). Notes d'un projet tiers : https://raw.githubusercontent.com/pmndrs/clouds/main/docs/research/nubis-sources.md (lu ; **source secondaire**). Licence du paquet : https://raw.githubusercontent.com/pmndrs/clouds/main/assets/nubis-voxel-clouds/NOTICE.md (lu).
- **S15** Li, Li, Zhang, « Rendu temps réel de nuages volumétriques par frustum temporel », Journal of Sichuan University (Natural Science) 63(6), novembre 2026 (résumé anglais lu) : http://science.scu.edu.cn/rc-pub/front/front-article/download/170514519/lowqualitypdf/ (extrait).
- **S16** Olajos, Doggett, Goswami, « Environmental Volumetric Neural Shading of Clouds for Real-Time Rendering », PACM CGIT 9(4), art. 59, 2026-06-29. https://doi.org/10.1145/3820020 (extrait) ; diapositives HPG 2026.
- **S17** Leonard, Westermann, « Real-Time Volumetric Light Transport Inference without a Path », arXiv 2611.12103, 2026-11-09 (extrait).
- **S18** Peters, « Jackknife Transmittance and MIS Weight Estimation », SIGGRAPH Asia 2025, ACM TOG 44(6), art. 204. http://momentsingraphics.de/SiggraphAsia2025.html (extrait).
- **S19** Krause, « The Fog Is Lifting: Volumetric Rendering in Enshrouded », Graphics Programming Conference 2025. https://static.graphicsprogrammingconference.com/public/2025/talks/the-fog-is-lifting-volumetric-rendering-enshrouded/Krause-the-fog-is-lifting-volumetric-rendering-enshrouded.pdf (extrait) ; résumé : https://resources.proceduralpixels.com/resource/r476 (lu).
- **S20** « MegaLights: Stochastic Direct Lighting in Unreal Engine 5 », SIGGRAPH 2025, Advances. https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf (extrait).
- **S21** Unreal Engine 5.8 : https://unrealengine.com/news/unreal-engine-5-8-is-now-available (extrait) ; Looman, https://tomlooman.com/unreal-engine-5-8-performance-highlights (lu ; mis à jour le 2026-08-27).
- **S22** Aldridge (Bend Studio), « Screen Space Shadows », SIGGRAPH 2023. https://www.bendstudio.com/siggraph ; blog https://bendstudio.com/blog/inside-bend-screen-space-shadows (extrait) ; en-tête de licence lu dans un port : https://github.com/alandtse/open-shaders (fichier `bend_sss_gpu.hlsli`, extrait).
- **S23** Peters, Klein, « Moment Shadow Mapping », I3D 2015 : http://momentsingraphics.de/Media/I3D2015/MomentShadowMapping.pdf (extrait) ; thèse de Peters, Bonn : https://bonndoc.ulb.uni-bonn.de/xmlui/handle/20.500.11811/7309 (extrait) ; JCGT « Improved Moment Shadow Maps… », 2017 : https://jcgt.org/published/0006/01/03/ (extrait) ; HPG 2017 : https://momentsingraphics.de/Media/HPG2017/32BitMSMSlides.pdf (extrait) ; « Beyond Hard Shadows… » (extrait).
- **S24** Facepunch s&box : https://github.com/Facepunch/sbox-public/commit/8f20bf944f72b0e527e818a54ea936449fc9dc32 ; `ShadowMapper.FarCascade.cs` (extraits ; **source faible**, licence non lue).
- **S25** Documentation de petits moteurs : https://docs.awaken3d.dev/render/shadows ; https://mowoengine.com/docs/rendering/shadows ; https://github.com/Mainframe-Games/mainframe-engine/blob/main/memory/decisions/0167-shadow-quality-staggered-pcss-contact-far.md (extraits ; **sources faibles**).
- **S26** « Real-Time Pixel-Perfect Hard Shadows with Leak Tracing », TU Clausthal, 2024-06 : http://www2.in.tu-clausthal.de/~cgstore/publications/2024_Real-Time_Pixel-Perfect_Hard_Shadows_with_LeakTracing.pdf (extrait).
- **S27** Rock, Giesa, Selgrad, « Denoiser-Friendly Tile-Distributed Visibility and Shading for Real-Time Rendering of Many Light Sources », actes d'Eurographics, 2026-11-05 : https://diglib.eg.org/server/api/core/bitstreams/b57bd034-7b55-4e2e-b6e8-09f5436db934/content (extrait).
- **S28** « Occlusion-Point Reuse for Ray-Traced Ambient Occlusion and Shadow », arXiv 2607.23122, 2026-07-25 (extrait).
- **S29** Zhang, Lin, Wyman, Yuksel, « Many-Light Rendering Using ReSTIR-Sampled Shadow Maps », Eurographics 2025, doi 10.1111/cgf.70059 (titre).
- **S30** « Temporal Anti-Aliasing for Real-Time Froxel-Based Volumetric Rendering », mémoire de l'université de Göteborg : https://gupea.ub.gu.se/items/e05613c2-e1d4-48b0-b41e-c32f4b0ecbae (résumé, extrait).
- **S31** Apple, « Performing your own tone mapping » : https://developer.apple.com/documentation/metal/performing-your-own-tone-mapping (lu, © 2026) ; WWDC21 10161 « Explore HDR rendering with EDR » (titre) ; notes d'un développeur : https://yuazi.github.io/notes/graphics/hdr-and-edr-on-macos (lu, 2026-11-05 ; **source faible**).
- **S32** Polyphony Digital, « Driving Toward Reality… Gran Turismo 7 », SIGGRAPH 2025 PBS : https://blog.selfshadow.com/publications/s2025-shading-course/pdi/s2025_pbs_pdi_slides.pdf (non lu) ; GTPlanet, 2025-09-02 : https://gtplanet.net/why-gran-turismo-7-graphics-look-20250902 (lu).
- **S33** Jimenez, « Next Generation Post Processing in Call of Duty: Advanced Warfare », SIGGRAPH 2014 : https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare (extraits).
- **S34** Documentation d'Unreal sur l'exposition automatique : https://dev.epicgames.com/documentation/unreal-engine/auto-exposure-in-unreal-engine (extrait).
- **S35** Textures de bruit bleu CC0 : https://momentsingraphics.de/BlueNoise.html (extrait) ; Wolfe et coll., « Spatiotemporal Blue Noise Masks », EGSR 2022 (extrait).
- **S36** Windows HDR : https://support.microsoft.com/en-us/windows/hardware/display-graphics/hdr-settings-in-windows (extrait) ; documents de projets ouverts qui lisent `MaxLuminance` et le niveau de blanc SDR (extraits ; **sources faibles**).
- **S37** Apple, « Implementing order-independent transparency with image blocks » : https://developer.apple.com/documentation/metal/implementing-order-independent-transparency-with-image-blocks (extrait) ; « Tailor your apps for Apple GPUs and tile-based deferred rendering » (extrait).
- **S38** Tsopouridis et coll., « A Spatio-Temporal Acceleration Framework for Order-Independent Transparency », affiche Pacific Graphics 2026 : https://tobias-franke.eu/publications/tsopouridis26stafoit/tsopouridis26stafoit.pdf (extrait).
- **S39** Unity 2019.1, pré-exposition : https://unity.com/blog/engine-platform/introducing-unity-2019-1 (extrait) ; exemples d'exposition GPU sans lecture processeur dans des projets ouverts (extraits ; **sources faibles**).
- **S40** Spencer, Shirley, Zimmerman, Greenberg, « Physically-Based Glare Effects for Digital Images », SIGGRAPH 1995 (résumé, extrait).
- **S41** Chen et coll., « What is HDR? Perceptual Impact of Luminance and Contrast in Immersive Displays », SIGGRAPH 2025 : https://github.com/NYU-ICL/what-is-hdr (extrait).
- **S42** Patney et coll., « RTX HDR » et « RTX Dynamic Vibrance », 2026 : https://anjulpatney.com/docs/papers/2026_Patney_RNF.pdf (extrait).
- **S43** Notes d'implémentation d'ACES 2.0 : https://github.com/imazen/zentone/issues/14 (extrait ; estimation non mesurée) ; réunion ACES Central du 2025-03-05 (extrait).
- **S44** Hillaire, « Physically Based and Unified Volumetric Rendering in Frostbite », SIGGRAPH 2015 (titre vu dans une liste ; **non lu**).
- **S45** Digital Foundry, « Avatar: Frontiers of Pandora — the big developer tech interview », 2023 : https://eurogamer.net/digitalfoundry-2023-avatar-frontiers-of-pandora-and-snowdrop-the-big-developer-tech-interview (extrait).
- **P1 à P12** Pages Google Patents lues le 2026-12-18 : `https://patents.google.com/patent/<numéro>/en` pour US12746467B2, US12315068B2, US11810241B2 (via US20230316630A1), US11308684B2, US9582929B2, GB2643037A, EP4687106A1, GB2643549A, US7710418B2, US8009168B2, US8190403B2, US20180357780A1, US20230149811A1.
