# Étude — lumière indirecte sans rayons : l'état de l'art au 2026-12-19

| | |
|---|---|
| **Sujet** | sondes d'éclairage dynamiques et précalculées, codage de l'irradiance, fuites, occlusion à l'écran, reflets d'écran, sondes de reflets, plans de réflexion, occlusion des personnages, brevets |
| **Spec couverte** | `001-etude-reference.md` de ce dossier (lecture de l'app de référence, version 5.8), sections 13 et 14 |
| **Décisions qui cadrent** | DEC-138 (lumière indirecte dynamique sans rayons dès P3), DEC-149 (pas de réservoirs), DEC-294 (7) (précalcul par la même interface), DEC-364 (pas de champ de distance en P3 ; reflets d'écran en P3 ; précalcul par le même code de sondes ; un réglage par terme) |
| **Date** | 2026-12-19 |
| **Méthode** | recherche sur internet (articles, présentations, documentation, bases de brevets) ; chaque fait porte sa source et la date de lecture ; ce qui n'est pas lu est dit |

## 1. La question

L'app de référence n'a, hors rayons et hors champs de distance, que de l'indirect cuit, un seul ciel
et un éclairage global à l'écran obsolète (`001` §13). DEC-138 demande une lumière indirecte
**dynamique** dès P3, sans unité de rayons : la machine de mesure (M2 Max) n'en a pas. DEC-364
interdit un champ de distance en P3. Il reste donc trois familles :

1. les **sondes** dont la lumière se recalcule sans tracer de rayons dans la scène ;
2. les **passes à l'écran** (occlusion, rebond proche, reflets) ;
3. le **précalcul**, par le même code de sondes, poussé à la convergence (DEC-364).

## 2. Sondes dont la lumière se recalcule sans rayons

### 2.1 Sondes à surfaces capturées puis rallumées

- **Ubisoft Massive, *The Division*, GDC 2016** (Stefanov). Les sondes, à environ 4 m, ne gardent
  pas de lumière : elles gardent des **points de surface** (surfels) capturés une fois. Chaque image
  rallume une partie de ces points, puis somme leur lumière dans des textures 3D. La lumière directe
  peut venir de sources entièrement dynamiques. Intérieurs et extérieurs ont des volumes séparés.
  Sources : session GDC Vault 1023273 ; notes d'Insomniac « GI - The Division » (lues le
  2026-12-19). Le chiffre « 56 points par sonde » est une estimation de tiers : **non vérifié**.
- **Unreal Summit 2016, *Project A1*** : des sondes de reflets capturées **sans** lumière, puis
  rallumées par le soleil, les harmoniques du ciel et une irradiance en cache. Source : diapositives
  « Lighting the planetary world of Project A1 » (lues le 2026-12-19).
- **Square Enix, *Final Fantasy XV*, SIGGRAPH 2016** : les auteurs citent la « mini-image de
  surfaces par cube, rallumée à l'exécution » comme une voie connue, et en choisissent une autre
  (cubes compressés par heure et météo). Source : Elcott et coll., « Rendering Techniques of Final
  Fantasy XV », SIGGRAPH 2016 Talks (lu le 2026-12-19).

**Ce que cela donne ici.** Une sonde capture une petite image des surfaces autour d'elle **par
tramage**, avec le pipeline de `014`. Elle la rallume ensuite par calcul, sans rayon : lumière directe
par la bibliothèque de `015`, ombre par la visibilité de `024`, ciel pour les directions qui
s'échappent, rebond par les sondes de l'image d'avant. La géométrie fixe se capture rarement ; la
lumière, l'heure et le ciel changent sans recapture. C'est le chemin principal retenu.

### 2.2 Sondes d'irradiance avec visibilité (DDGI)

- Majercik, Guertin, Nowrouzezahrai, McGuire, « Dynamic Diffuse Global Illumination with Ray-Traced
  Irradiance Fields », JCGT 2019 ; Majercik, Marrs, Spjut, McGuire, « Scaling Probe-Based Real-Time
  Dynamic Global Illumination for Production », JCGT 2021 (arXiv 2009.10796). Grille de sondes,
  irradiance et **moments de distance** par sonde (test de visibilité de Tchebychev), mise à jour
  par rayons ; la version de 2021 ajoute le déplacement et le classement des sondes.
- **Brevet.** La demande US 2021/0012562 A1 (NVIDIA ; Luebke, Majercik, McGuire), « Probe-based
  dynamic global illumination », revendique le calcul de l'irradiance **et** des statistiques de la
  distribution des distances, leur codage en atlas, un codage « exponentiel perceptuel ».
  **Statut : abandonnée** (Google Patents, fiche lue le 2026-12-19 : rejet final le 2021-09-08,
  statut « Abandoned »). Aucune autre demande de la famille n'est listée. **À revérifier** dans Patent
  Center de l'USPTO (dossier 16/926529) : Google Patents n'est pas la source officielle. L'étude de brevets de
  `P10/022` (`002`) la disait « accord non trouvé » : ce point est levé. Ce n'est pas un avis
  juridique.
- **Ce que cela donne ici.** La visibilité par moments de distance, tirée de la **capture** et non de
  rayons, réduit les fuites. Le codage d'irradiance, lui, est le nôtre (§3).

### 2.3 Reconstruction locale précalculée

Silvennoinen et Lehtinen, « Real-time Global Illumination by Precomputed Local Reconstruction from
Sparse Radiance Probes », SIGGRAPH Asia 2017 (ACM TOG 36(6), art. 230). Sondes de radiance éparses à
l'exécution ; un opérateur local précalculé reconstruit l'indirect de chaque point à partir de
quelques sondes, **visibilité mutuelle comprise**. Source : page du projet (lue le 2026-12-19).
**Ce que cela donne ici** : une piste pour le précalcul de la pondération entre sondes ; trop lourde
pour le chemin dynamique de P3. Retenue comme alternative mesurée (spec §11).

### 2.4 Précalcul qui garde un peu de dynamique

Seyb, Sloan, Silvennoinen, Iwanicki, Jarosz, « The design and evolution of the UberBake light baking
system », ACM TOG 39(4), 2020. Un précalcul classique étendu pour suivre quelques changements de
lumière à l'exécution, utilisé dans plusieurs grands jeux. Source : page de Dartmouth et
d'Activision (lues le 2026-12-19). Le détail n'est lu que par résumé : **non vérifié**.
**Ce que cela donne ici** : le mode « capturé » (surfaces précalculées, lumière refaite) est le même
esprit, par le même code que le dynamique.

### 2.5 Volumes de sondes adaptatifs

Unity, « Adaptive Probe Volumes » (Unity 6, documentation lue le 2026-12-19) : sondes rangées en
**briques** de densité variable, outils contre les fuites (décalage virtuel des sondes enterrées,
dilatation, volumes d'ajustement, couches de rendu), mode « Performance » (coordonnées déformées,
une lecture) et « Quality » (une à trois lectures), **occlusion du ciel** précalculée pour suivre
l'heure (billet Unity du 2024-07-11). Toute modification de l'occlusion du ciel demande de tout
recuire. **Ce que cela donne ici** : les briques adaptatives pour le précalcul ; nous faisons mieux
sur un point : l'occlusion du ciel vient des surfaces capturées, et une heure qui change ne
demande aucun recuit.

### 2.6 Voxels et cascades

- Godot, « HDDAGI » : remplace le champ de distance de SDFGI par une hiérarchie de voxels parcourue
  par un DDA hiérarchique ; demande de fusion ouverte, gain annoncé de 2,4 à 0,9 ms sur une
  GeForce 1650 (source de seconde main, lue le 2026-12-19) : **non vérifié**.
- Cascades de radiance (Sannikov 2023 ; Freeman, Sannikov, Margel, « Holographic Radiance Cascades
  for 2D Global Illumination », arXiv 2505.02041, 2025) : convaincantes en 2D ; en 3D, la mémoire
  grandit trop (résumé du même article). Deux mémoires de Chalmers (2025) essaient l'écran et le
  monde en 3D. **Ce que cela donne ici** : une structure de voxels parcourue serait un traceur de
  scène, c'est-à-dire le travail de `P10/022` et de son champ (DEC-349, DEC-364). Écarté en P3.

## 3. Codage de l'irradiance

- **Harmoniques d'ordre 2** : 27 coefficients pour trois canaux, erreur moyenne sous 3 % sur
  l'irradiance (Ramamoorthi et Hanrahan 2001, cité par le mémo d'Activision « HemiLighting »,
  ATVI-TR-24-01, lu le 2026-12-19).
- **ZH3** : Roughton, Sloan, Silvennoinen, Iwanicki, Shirley, « ZH3: Quadratic Zonal Harmonics »,
  ACM CGIT 7(1), art. 11, I3D 2024 (meilleur article, deuxième place). Les harmoniques linéaires plus
  **un terme zonal quadratique** sur un axe : 15 coefficients pour trois canaux avec un axe de
  luminance commun ; une variante « hallucinée » déduit ce terme des harmoniques linéaires, sans le
  stocker. Sources : page d'Activision Research et PDF (lus le 2026-12-19).
- **Trillion3D** (étude `015/011`, D-10) : les harmoniques linéaires seules donnaient 15,4 % d'écart à
  la référence ; il visait l'ordre 2 (44 flottants par sonde avec la visibilité).
- **Déringage** : Sloan, « Deringing Spherical Harmonics » (Activision, 2017, PDF lu par son titre et son
  résumé le 2026-12-19) : une fenêtre sur les bandes évite les valeurs négatives d'un ciel à soleil fort.
- **Brevet** : aucun brevet trouvé sur ZH3 (recherche du 2026-12-19). Un brevet de Sloan
  (US 8,462,157 B2, 2013, titre lu partiellement : « Computing the irradiance from a… ») est sans
  lien établi : **non vérifié**.

**Retenu** : ZH3 stocké (15 demi-flottants, 30 octets par sonde) par défaut ; ordre 2 (27) aux
niveaux hauts et au précalcul ; le banc B-li-1 tranche contre la référence.

## 4. Occlusion à l'écran et rebond proche

- **GTAO** : Jimenez, Wu, Pesce, Jarabo, « Practical Realtime Strategies for Accurate Indirect
  Occlusion », mémo ATVI-TR-16-01 (Activision, 2016) : intégrale de visibilité par horizons, terme à
  rebonds multiples selon l'albédo, occlusion spéculaire par intersection de cônes. Source : PDF
  d'Activision (lu le 2026-12-19).
- **XeGTAO** (Intel, licence MIT, dépôt `GameTechDev/XeGTAO`) : trois passes de calcul (préfiltre de
  profondeur, passe principale, débruitage), normale courbée en option (+25 % de coût), réglée contre
  une référence tracée ; environ 1,4 ms en 3840×2160 sur RTX 3070 au préréglage haut (chiffre du
  dépôt). Le dépôt n'est **plus maintenu**. Lu le 2026-12-19.
- **Masque de visibilité** : Therrien, Levesque, Gilet, « Screen Space Indirect Lighting with
  Visibility Bitmask », *The Visual Computer* 2023 (arXiv 2301.11376). Un champ de bits par tranche
  remplace les deux angles d'horizon : la lumière passe derrière une surface d'épaisseur donnée ; la
  même passe donne occlusion, normale courbée et **rebond diffus proche** ; peu de bruit, coût faible.
  Limites : surfaces fines, lumière hors de l'écran. Lu le 2026-12-19.
- **Brevet actif** : US 8,878,849 B2, NVIDIA, « Horizon split ambient occlusion », actif, échéance
  ajustée **2032-02-02**, taxe de la douzième année payée le 2026-04-22 (Google Patents, lu le
  2026-12-19). Ses revendications combinent un **terme d'occlusion d'horizon** et un **terme
  d'occlusion de normale** calculés séparément. Le masque de visibilité ne sépare pas ainsi : il
  compte des secteurs. Aucun brevet d'Activision trouvé sur GTAO (recherche du 2026-12-19, non
  exhaustive).

**Retenu** : une seule passe à masque de visibilité, qui donne occlusion, normale courbée et rebond
proche ; le terme à rebonds multiples de GTAO ; jamais la séparation « horizon + normale ».

## 5. Reflets

### 5.1 Reflets d'écran

- AMD FidelityFX SSSR 1.5 (licence MIT) : parcours **hiérarchique** de la profondeur (pyramide de
  profondeur), rayons tirés selon la rugosité, cadence pleine pour les miroirs jusqu'au quart pour
  les reflets flous, débruiteur spatial et temporel. Documentation GPUOpen lue le 2026-12-19.
- Stachowiak, « Stochastic Screen-Space Reflections », SIGGRAPH 2015 (Frostbite) ; tirage des normales
  visibles (Heitz, JCGT 2018) : connus, publics.
- **Brevets** : EA, US 10,621,774 (Uludag, accordé le 2020-04-14) et US 10,796,474 (2020-10-06),
  « Systems and methods for rendering reflections » : marche dans la profondeur réduite, puis **lancer
  de rayons** quand la marche échoue. Statut de maintien **non vérifié**. Notre repli de P3 va aux
  sondes et au ciel, jamais à un rayon ; `P10/022` doit relire ces revendications avant un repli par
  rayons.

### 5.2 Sondes de reflets

- Correction de parallaxe par boîte ou sphère : Lagarde et Zanuttini, « Local Image-based Lighting
  With Parallax-corrected Cubemap », SIGGRAPH 2012 (connu, public).
- Filtrage rapide : Manson et Sloan, « Fast Filtering of Reflection Probes », EGSR 2016, CGF 35(4)
  119–127 : deux passes (récurrence de B-spline quadratique, puis tables de placement) ; plusieurs
  fois plus rapide que les méthodes d'avant. Page d'Activision lue le 2026-12-19. Le chiffre
  « 160 à 730 µs pour un cube de 128 sur GTX 980 » vient d'un résumé : **non vérifié**.
- Normalisation par l'irradiance locale : Unity garde « Occlusion Only Reflection Normalization »
  pour réduire les fuites (documentation APV lue le 2026-12-19).
- Rallumage des captures (§2.1, *Project A1*) : les sondes de reflets suivent l'heure.

### 5.3 Plans de réflexion

Cichocki, « Optimized pixel-projected reflections for planar reflectors », SIGGRAPH 2017 Advances :
reflets d'écran contraints aux plans, par dispersion des pixels, lancement indirect. Environ 0,95 ms
contre 20,6 ms pour un reflet d'écran en force brute (mesures de l'auteur, autre matériel). Limites :
pas de flou, plans seuls, pas de carte de normales. Diapositives lues le 2026-12-19. Aucun brevet
trouvé ; recherche non exhaustive.

## 6. Occlusion des personnages

Iwanicki, « Lighting Technology of The Last of Us », SIGGRAPH 2013 : le personnage est approché par
des **sphères** ; l'occlusion ambiante est analytique (part de l'hémisphère cachée par une sphère) ;
la part directionnelle teste l'intersection avec un cône dont l'angle règle la pénombre ; chaque
sphère a une portée bornée ; les objets rigides complexes gardent une table 3D précalculée.
Source : PDF de la conférence (archive SIGGRAPH 2013), lu le 2026-12-19.

## 7. Le sol qui renvoie la lumière : un brevet à éviter

US 12,263,404 B2 (Take-Two, accordé le 2025-04-01) : une carte vue d'en haut qui stocke la lumière
réfléchie, plus une profondeur, pour calculer le rebond du sol par pixel. Relevé par `024` (§3.42,
demande R-OCI-13). Nos sondes ne stockent aucune carte vue d'en haut : elles gardent leurs surfaces
capturées autour d'un point.

## 8. Ce que cette étude recommande

| # | Recommandation | Source | Banc |
|---|----------------|--------|------|
| R1 | Sondes à surfaces capturées par tramage, rallumées par calcul sans rayon ; rebond par les sondes de l'image d'avant | §2.1 | B-li-1, B-li-2 |
| R2 | Visibilité par moments de distance tirés de la capture ; sondes enterrées déplacées ou éteintes | §2.2, §2.5 ; Trillion3D D-12 | B-li-4 |
| R3 | Codage ZH3 par défaut, ordre 2 aux niveaux hauts | §3 | B-li-1 |
| R4 | Précalcul = la même boucle, plus de sondes, plus de rebonds, jusqu'à convergence ; trois modes de volume (dynamique, capturé, cuit) | DEC-364 ; §2.4 | B-li-9 |
| R5 | Une passe d'occlusion à masque de visibilité, avec rebond proche | §4 | B-li-5, B-li-8 |
| R6 | Reflets d'écran hiérarchiques sur l'image résolue d'avant, repli sondes puis ciel | §5.1 ; DEC-364 | B-li-6 |
| R7 | Sondes de reflets rallumées, filtrées vite, normalisées par l'irradiance | §5.2 | B-li-7 |
| R8 | Plans de réflexion : reflets projetés par pixel d'abord, vue miroir en option | §5.3 | B-li-6 |
| R9 | Occlusion des personnages par sphères et capsules | §6 | B-li-8 |
| R10 | Ni réservoir (DEC-149), ni séparation horizon + normale (US 8,878,849), ni carte du dessus de lumière réfléchie (US 12,263,404), ni repli par rayon en P3 (US 10,621,774) | §4, §5.1, §7 | revue à chaque lot |

## 9. Ce qui n'est pas vérifié

- Les revendications complètes et l'état de maintien des brevets d'EA ; l'absence de brevet sur ZH3,
  sur le masque de visibilité, sur les reflets projetés par pixel et sur les surfaces rallumées.
- Le détail interne de *The Division* et d'UberBake (lus par résumé).
- Les chiffres de coût cités : tous mesurés sur d'autres matériels ; aucun sur la machine de mesure.
- Un conseil en propriété industrielle confirme avant la vente, comme pour `P10/022` (DEC-149).

## 10. Sources

- GDC Vault, session 1023273 (Stefanov, *The Division*, 2016) ; https://insomniacgames.github.io/0x00/bsprentall/GI%20-%20The%20Division.html
- https://www2.slideshare.net/KiHyunwoo/unreal-summit-2016-seoul-lighting-the-planetary-world-of-project-a1
- https://history.siggraph.org/wp-content/uploads/2022/09/2016-Talks-Elcott_Rendering-Techniques-of-Final-Fantasy-XV.pdf
- https://arxiv.org/abs/2009.10796 ; https://patents.google.com/patent/US20210012562A1/en
- https://arisilvennoinen.github.io/Projects/RTGI/index.html
- https://cs.dartmouth.edu/wjarosz/publications/seyb20uberbake.html
- https://unity.com/blog/engine-platform/new-ways-of-applying-global-illumination-in-unity-6 ; https://docs.unity3d.com/Manual/urp/probevolumes-troubleshoot-light-leaks.html
- https://arxiv.org/abs/2505.02041 ; https://odr.chalmers.se/items/9e42007a-bb60-440f-ba28-04410822758f/full
- https://research.activision.com/publications/2024/05/ZH3_QUADRATIC_ZONAL_HARMONICS ; https://www.activision.com/cdn/research/HemiLighting-1.pdf
- https://www.activision.com/cdn/research/Deringing_Spherical_Harmonics_PPS_V2.pdf
- https://www.activision.com/cdn/research/Practical_Real_Time_Strategies_for_Accurate_Indirect_Occlusion_NEW%20VERSION_COLOR.pdf ; https://github.com/GameTechDev/XeGTAO
- https://arxiv.org/abs/2301.11376 ; https://patents.google.com/patent/US8878849
- https://gpuopen.com/manuals/fidelityfx_sdk/techniques/stochastic-screen-space-reflections/
- https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10621774 ; https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10796474
- https://research.activision.com/publications/archives/fast-filtering-of-reflection-probes
- https://www.advances.realtimerendering.com/s2017/PixelProjectedReflectionsAC_v_1.92.pdf
- https://history.siggraph.org/learning/lighting-technology-of-the-last-of-us-by-iwanicki
- https://patents.justia.com/patent/12263404 (cité par `024`)
