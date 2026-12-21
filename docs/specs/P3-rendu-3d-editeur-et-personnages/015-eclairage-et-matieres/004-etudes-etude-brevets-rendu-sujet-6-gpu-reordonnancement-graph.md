# Étude — brevets et rendu : images générées, ombres, peau, transparence, lumières par tuile, GPU — partie 2/2
Index : [etude-brevets-rendu.md](002-etudes-etude-brevets-rendu.md)

## 8. Sujet 6 — GPU : réordonnancement, graphes de travail, micro-cartes d'opacité, livraison de shaders, visibility buffer

### 8.1 Ce que nos études disent

`etude-gpu-shaders.md` (§ 2.13) : pas de recherche de brevets ; SER (réordonnancement), graphes de
travail (AMD, Microsoft), micro-cartes d'opacité (OMM), Advanced Shader Delivery (ASD) : « régime
de propriété industrielle non lu ». Le moteur n'utilise ces techniques **que par les API**.
DEC-158 : graphes de travail en module optionnel D3D12 ; Metal 4 en voie principale.

### 8.2 Ce que j'ai trouvé

- **SER** : défini dans la spécification D3D (modèle de shader 6.9 : « required part of Shader Model
  6.9 for devices with raytracing support ») **source** (page de spécification Microsoft, lue en
  partie ; la page entière fait 624 000 caractères et je n'en ai lu que les 100 000 premiers) ;
  extension Vulkan multi-constructeurs ratifiée (étude GPU, **source** : registre). Livre blanc de
  NVIDIA sur SER disponible. **Aucun brevet NVIDIA sur SER n'a été trouvé** ; la recherche a renvoyé
  deux faux amis, **à ne pas confondre** : US 11,966,998 (Intel, « Ordering of shader code
  execution », déposé 2020-05-27, ordre d'exécution de **blocs de code indépendants dans un shader**
  par tableau de suivi ; **source**, première page lue : **sans rapport avec SER**) ; US 10,957,095
  (Intel, tracé de rayons programmable avec circuit de tri qui regroupe les données pour remplir les
  unités SIMD ; **résumé seulement**, **non vérifié**) ; US 11,397,615 (« coalescing function calls
  for ray-tracing », titulaire non vu).
- **OMM, graphes de travail, ASD** : **recherches non faites** (budget). Les spécifications D3D les
  nomment (« Opacity Micromaps (OMM) are added to triangle primitives with DXR Tier 1.2 », **source**).
- **Visibility buffer** : introduit par **Burns et Hunt, JCGT 2013** (article, numéro 2 volume 2) et
  repris par Schied et Dachsbacher (HPG 2015) ; **source** (résultats de recherche : adresses de
  JCGT et du KIT). Un brevet **US 2005/0231506 A1** « Triangle identification buffer » (demande
  publiée en 2005 ; **état non lu**) existe : si accordé, il a **expiré vers 2024 ou 2025**
  (20 ans + ajustement ; **inférence**). Des brevets plus récents (US 12,664,715 « Sampler feedback
  for texture space shading » ; US 12,602,856 « Dicing oracle for texture space shading » ; US 12,322,029
  « Using a hierarchical organization of a texture atlas… ») citent le visibility buffer comme
  **mode de réalisation** ; titulaire et revendications **non lus**.

### 8.3 Régime des API et des extensions

- **Pour une extension Vulkan ratifiée**, le cadre de propriété intellectuelle de Khronos
  s'applique aux **implémentations** conformes (les fabricants de GPU), pas à un moteur de jeu qui
  appelle l'API. **Inférence** à partir de ma connaissance du cadre (**non vérifié** : la page du
  cadre n'a rien rendu à la lecture) ; à faire confirmer par la lecture du texte.
- **Pour une API de Microsoft**, le moteur appelle les fonctions du pilote ; la licence de la
  spécification et le droit de brevet sur le matériel relèvent du fabricant. **Inférence**, **non
  vérifié**.
- **Un chemin « maison »** (écrire soi-même un réordonnancement ou des micro-cartes d'opacité en
  logiciel) n'est **pas** couvert par ces raisonnements : un brevet de matériel peut couvrir la
  méthode, pas seulement le circuit. **Non tranché.**

### 8.4 Verdict

| Technique | Verdict | Remarque |
|-----------|---------|----------|
| SER par l'API (D3D12 SM 6.9, extension Vulkan) | **Libre** pour l'usage par l'API (inférence) | Aucun brevet pertinent trouvé ; un chemin maison en logiciel : **non tranché** |
| OMM par l'API | **Libre** pour l'usage par l'API (inférence) | Rien lu |
| Graphes de travail | **Libre** pour l'usage par l'API (inférence) | Module optionnel D3D12 (DEC-158) ; rien lu |
| ASD | **Libre** pour l'usage (inférence) | Rien lu ; c'est un service de livraison, pas un algorithme |
| **Visibility buffer** | **Libre** | Article de 2013 ; demande de 2005 expirée si accordée (inférence) ; les brevets récents de texture-space shading sont à lire avant d'écrire **ce** morceau |

## 9. Tableau d'ensemble : sujet → verdict

| # | Sujet | Brevets lus (source) | Verdict | Expiration (calcul) |
|---|-------|----------------------|---------|---------------------|
| 1a | Reprojection de rotation + marge | Microsoft 9,514,571 (rev. 1 lue) | **Libre** | 2033-12 |
| 1b | Interpolation entre images | NVIDIA 12,568,184 (rev. 1 lue) | **À contourner** | 2040-07 |
| 1c | Extrapolation avec profondeur | Meta 11,783,533 (rev. 1 lue) | **À contourner** | 2042-02 |
| 1d | Vecteurs d'encodeur vidéo | Valve 10,733,783 (rev. dépendantes lues) | **À écarter** | 2038-10 |
| 1e | Décalage de position, remplissage | Microsoft 10,129,523 (résumé) | **Non tranché** | — |
| 2 | Ombres (virtuelles, PCSS, SDSM, MSM, débruiteurs) | aucun trouvé | **Libre** (virtuelles, provisoire) ; **non tranché** (le reste) | — |
| 3a | Peau : profil de Burley | Disney 9,659,404 (rev. 1 lue) | **À écarter** | 2035-03 |
| 3b | Peau : somme de gaussiennes | NVIDIA 8,064,726 (rev. 1 lue) | **À écarter** | 2030-09 |
| 3c | Peau : séparable de Jimenez | aucun brevet trouvé | **À contourner** (noyau tabulé) + avis | — |
| 3d | Cheveux, sheen LTC, LTC | non cherchés | **Non tranché** | — |
| 4 | OIT : WBOIT, MBOIT, AVBOIT | aucun trouvé ; Sunfish 8,633,948 (autre technique) | **Libre** (provisoire) | (8,633,948 : 2030-11) |
| 5 | Tirage de lumières par tuile à réservoirs | NVIDIA 12,039,633 (résumé lu) ; 11,663,773 et 12,299,801 (étude précédente) | **À contourner** (listes + un tirage par pixel) | 2041-06 |
| 6a | SER, OMM, graphes de travail, ASD par l'API | aucun trouvé | **Libre** pour l'usage par l'API | — |
| 6b | Visibility buffer | demande 2005 (état non lu) | **Libre** | — |

## 10. Ce qui change dans les recommandations des études

1. **`etude-matieres-eclairage.md`, § 2.6 et question 4 « Peau »** : corriger la lecture du brevet
   de Burley (la revendication 1 est large ; l'inverse de la répartition est la dépendante 2) ;
   **expiration 2035-03 et non « vers 2033 »** ; **ajouter US 8,064,726** (sommes de gaussiennes,
   jusqu'en 2030-09), qui touche **aussi** la voie « diffusion séparable à nous » si le noyau est
   construit comme une somme de gaussiennes. Recommandation révisée : **noyau tabulé ajusté sur
   mesures**, module de peau éteint par défaut jusqu'à l'avis.
2. **`etude-matieres-eclairage.md`, § 2.4** : le tirage « par tuile avec réservoirs » de HypeHype
   est **à contourner** (deux étages tirés par cellule) ; garder listes déterministes + un tirage
   par pixel ; ajouter US 12,039,633 aux brevets voisins.
3. **`etude-affichage-latence.md`, R5 et § 2** : la reprojection de rotation seule est **libre** au
   vu du seul brevet fondateur (revendication 1 liée à un afficheur qui décale lui-même les pixels) ;
   **toujours pas** de décalage de position avec remplissage ; l'interpolation s'écrit avec vecteurs
   « vers l'arrière » et un indice de confiance continu, pas deux masques à poids imposés.
4. **`docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md`** : aucun changement de technique ; ajouter la lecture de la demande
   Warner Bros US 2022/0262060 et une recherche sur les moments et les variances.
5. **`etude-gpu-shaders.md`, § 2.13** : remplacer « brevets non lus » par : aucun brevet pertinent
   trouvé sur SER, OMM, graphes de travail, ASD **par l'API** ; chemin maison non tranché ; deux faux
   amis à ne pas confondre (US 11,966,998 d'Intel n'est pas SER).
6. **`docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`** : rien à corriger ; ajouter US 12,039,633 à la famille 3.1 (la
   « mère » non lue de la lumière : **déposée 2021-03-17, accordée 2024-07-16**).

## 11. Ce que les designs doivent prévoir dès maintenant

Aucun design ne change dans P1 : aucune de ces techniques n'est dans les designs de P1. Pour P2 et
au-delà (**inférence**) :

- **Design de l'affichage (P2) :** le module « reprojection de rotation » s'écrit avec une marge de
  bord réglable ; le module « génération d'images » expose un **indice de confiance par pixel**
  (réglage), jamais deux masques binaires ; les vecteurs viennent du jeu seulement.
- **Design des matières (P3) :** le module de peau est un module à part (DEC-101), éteint par
  défaut ; le noyau est une **table** chargée, pas une formule en dur (« tout est réglable »).
- **Design de l'éclairage (P3) :** deux étages : liste déterministe par tuile, puis un tirage par
  pixel ; aucun tampon de réservoirs.
- **Design GPU (P2) :** SER, OMM et graphes de travail par les API seulement ; aucun chemin maison
  avant lecture.

## 12. Bancs de préparation proposés

Aucun n'est écrit ; ils se lancent sur la machine de référence, plus tard, un seul à la fois, et ils
mesurent des **temps et des erreurs**, pas la légalité.

| Banc | Mesure | Sert à |
|------|--------|--------|
| B-peau-1 « noyau tabulé » | erreur contre un profil de référence (hors temps réel), ms à 1440p, nombre d'échantillons | choisir le noyau qui contourne les revendications sans perdre en qualité (§ 5.4) |
| B-gen-1 « interpolation sans masques » | erreur contre la vérité terrain, artefacts aux bords d'objets, ms, latence ajoutée (DEC-155) | comparer confiance continue et masques binaires (§ 3.5) ; **on n'écrit pas** la version à masques pour la comparer |
| B-lum-1 (étude des brevets de la lumière) étendu | listes déterministes contre arbre, avec un tirage par pixel | départager (§ 7.3) |
| B-repro-1 « rotation + marge » | ms par image, largeur de marge nécessaire, trous restants | régler la marge (§ 3.5) |

**Ce qu'un banc ne prouvera pas.** Que notre solution est hors de la revendication : seul un conseil
le dit. Les chiffres publiés par les autres (HypeHype, Jimenez, Meta) sont les leurs, sur un autre
matériel.

## 13. Questions pour le mainteneur (recommandation en premier)

1. **Peau : comment traiter les deux brevets (Burley jusqu'en 2035-03, sommes de gaussiennes jusqu'en
   2030-09) ?**
   a. **Recommandé :** écrire le **noyau tabulé** nôtre, **module de peau éteint par défaut**, et le
      faire lire par un conseil avant toute vente ; la peau préintégrée par la courbure comme voie par
      défaut.
   b. Attendre l'expiration de 2030-09 pour la voie gaussienne.
   c. Accepter le risque et livrer la diffusion séparable standard.
2. **Génération d'images : que livre-t-on en P2 ?**
   a. **Recommandé :** reprojection de **rotation seule** (libre), module de génération d'images
      écrit avec vecteurs « vers l'arrière » et indice de confiance continu, **éteint par défaut**,
      aucun décalage de position avec remplissage avant avis.
   b. Écrire aussi le décalage de position, éteint, pour le banc.
   c. Ne rien écrire de la génération d'images avant l'avis du conseil.
3. **Terminer la recherche de brevets ?** Les trous sont listés au § 14 (SER/OMM/graphes de travail
   par brevet, cartes d'ombre, cheveux, LTC, AMD, Sony, Qualcomm, Intel).
   a. **Recommandé :** relever la limite de recherche web de la session
      (`CLAUDE_CODE_MAX_WEB_SEARCHES_PER_SESSION`) et relancer cette étude une fois, pour environ
      80 recherches.
   b. Laisser les verdicts « non tranché » pour le conseil.
4. **Conseil en propriété industrielle :** faire une relecture **avant la sortie commerciale**, sur
   la liste des ≈ 15 brevets cités ici et dans `docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`, pays de vente à l'appui.
   a. **Recommandé :** oui, avant la sortie (DEC-154 reportait déjà une relecture analogue).
   b. Après la première vente seulement.

## 14. Ce qui n'est pas vérifié

- **Environ 25 recherches** faites sur les 150 prévues ; les verdicts « non tranché » viennent de
  là.
- **Aucune page de Google Patents lue** (réponse 503) ; les statuts « actif », les familles
  étrangères et les citations postérieures sont donc inconnus. Les dates d'expiration sont **mes
  calculs** sur les premières pages des scans.
- **Revendications non lues :** la revendication 1 de Valve US 10,733,783 ; toutes les autres
  revendications indépendantes de tous les brevets cités ; les suites de Microsoft (US
  2016/0343172) ; NVIDIA US 12,574,521, US 10,776,688 ; Meta US 10,595,000 et 10,979,690 ;
  Microsoft US 10,129,523 et ses voisins ; Qualcomm US 11,455,705 ; Intel US 9,024,959 ; la demande
  Warner Bros US 2022/0262060 ; NVIDIA US 12,039,633 (revendication 1 non lue), US 9,305,324 ;
  Sunfish US 8,633,948 ; US 8,538,183 ; US 6,989,840 ; EP 2662837 ; US 2005/0231506 ; US
  12,664,715, 12,602,856, 12,322,029.
- **Sujets sans recherche :** brevets sur SER, OMM, graphes de travail et ASD ; cartes d'ombre
  par moments, variance, PCSS, SDSM, débruiteurs ; cheveux (Marschner, d'Eon, Chiang) ; sheen LTC
  et LTC (Heitz, Zeltner) ; AMD, Sony, Qualcomm pour l'interpolation ; Meta et Oculus pour l'ASW
  (autres que deux brevets) ; Valve en dehors du brevet lu ; Intel pour l'adaptive transparency ;
  la méthode de Jimenez (brevet d'Activision).
- **Le cadre de propriété intellectuelle de Khronos** et la licence de la spécification D3D :
  non lus (page vide, page trop longue).
- **Dates d'articles** : Fernando 2001, Lefohn 2007, Penner 2011, Marschner 2003, d'Eon 2011,
  Chiang 2016, Heitz 2016, Zeltner 2022, McGuire et Bavoil 2013, Münstermann 2018 sont données de
  mémoire ou d'après l'étude précédente ; les dates de **première publication** de Meta ASW et du
  billet d'Abrash sont **non vérifiées**.
- **Antériorité :** je n'ai pas analysé si des articles publiés **empêchent** les revendications
  1 de Burley, de NVIDIA (sommes de gaussiennes) ou d'autres de tenir : ce n'est pas une voie
  recommandée (étude précédente, même raison).
- **Les taxes de maintien, recours, licences croisées, renonciations terminales** : non vérifiés.
- **Les brevets des pays hors États-Unis** : non lus.
- **Les coûts en ms** des remplacements : aucun chiffre mesuré chez nous ; les chiffres cités
  sont des mesures **des auteurs** (sources dans les études).

## 15. Sources

Brevets (scans du bureau américain des brevets, `image-ppubs.uspto.gov/dirsearch-public/print/
downloadPdf/<numéro>`, consultés le 2026-11-18, lus comme images) : 9659404 ; 12568184 ; 11783533 ;
10733783 ; 9514571 ; 8064726 ; 8538183 ; 8633948 ; 12039633 ; 11966998.

Brevets **vus par résumé seulement** (moteur de recherche, 2026-11-18) : US 10,776,688 ; 12,574,521 ;
12,670,543 ; 12,614,245 ; 10,595,000 ; 10,979,690 ; 10,129,523 ; 10,114,454 ; 10,410,349 ; 11,954,786 ;
10,237,531 ; 11,455,705 ; 11,363,247 ; 9,024,959 ; 6,989,840 ; EP 2662837 ; GB2700937A ; US
2022/0262060 ; US 2016/0343172 ; US 2005/0231506 ; US 9,305,324 ; US 10,957,095 ; US 11,397,615 ;
US 12,664,715 ; US 12,602,856 ; US 12,322,029.

Documentation et publications : Microsoft DirectX-Specs, page « Raytracing » (microsoft.github.io/
DirectX-Specs/d3d/Raytracing.html, lue sur 100 000 caractères) ; blog développeurs de Meta, « ASW and
Passthrough+ with NVIDIA Optical Flow » ; documentation AMD FidelityFX, interpolation d'images (GPUOpen) ;
guide développeur Intel XeSS-FG ; Blur Busters, « Frame Generation Essentials » ; Carmack,
« Latency Mitigation Strategies » (2013, copie archivée) ; Activision Research, AVBOIT (SIGGRAPH 2025) et
rapport ATVI-TR-16-02 ; Intel, « Adaptive Transparency » (HPG 2011) ; JCGT 2013 (visibility buffer) et
2016 (culling stochastique) ; arXiv 2110.08805, 2406.18551, 2407.17501 ; thèses et articles sur les
cartes d'ombre virtuelles (université technique de Prague 2025 ; CESCG 2025) ; blog HypeHype « devlog
local lights » ; notes « stb lighting » de SIGGRAPH 2025 ; fil de discussion de three.js sur AVBOIT.

Études du dépôt lues : `docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`, `etude-gpu-shaders.md`,
`etude-affichage-latence.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md`.

> **Rappel.** Ceci n'est pas un avis juridique. Les revendications citées sont celles que j'ai lues ;
> les autres peuvent être plus larges. Avant une vente, un conseil en propriété industrielle lit
> les brevets complets, pays de vente à l'appui.
