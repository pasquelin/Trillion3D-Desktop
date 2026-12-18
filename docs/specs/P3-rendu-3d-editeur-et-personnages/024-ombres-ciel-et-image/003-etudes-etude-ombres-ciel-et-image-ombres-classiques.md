# Étude de recherche : ombres, ciel et image — partie 1/5 : ombres classiques
Index : [étude](002-etudes-etude-ombres-ciel-et-image.md)

Les marques : **source** (page ou papier nommé, daté dans la partie 5), **inférence** (mon raisonnement pour notre moteur), **non vérifié**.
Les références `[S#]` renvoient à la liste de la partie 5. Les références `001 §` renvoient à `001-etude-reference.md` de ce dossier.
Aucun chiffre n'est une mesure de notre moteur. Les chiffres d'Unreal viennent de la lecture de son source (`001`), jamais d'une mesure.

## 1. Ce que cette partie couvre, et ce qu'elle renvoie

Cette partie couvre les ombres classiques : cascades du soleil, cache, filtrage, cartes des lumières locales, ombres de contact, ombres des translucides, ombres lointaines, et le gel quand rien ne change.

Elle ne refait pas ce qui existe déjà. Voici où le lire :

| Sujet | Où | Ce que cette partie ajoute |
|-------|----|----------------------------|
| Pages virtuelles, clipmap, minimum atomique 32 bits, trois chemins de rendu de page | `P10-rendu-avance/025-ombres-detaillees/003-etudes-etude-ombres-ce-que-le-mainteneur-a-decide-et-l.md` §2.1 | rien |
| Cascades stables, SDSM (cascades ajustées à la profondeur vue), ombres moments | même fichier §2.2 | cache à défilement, gel, pénombre en unités du monde |
| Atlas à cache, octaèdre, HypeHype | même fichier §2.3 | budget par priorité, région sale, brevets |
| Ombres de contact : principe, Bend, id Software | même fichier §2.4 | licence et brevet de la méthode Bend |
| Pénombre physique, rayons dans la carte, ombres hybrides | même fichier §2.5 | rien |
| Débruiteurs d'ombre, champs de distance, cheveux, nuages, foule de lumières, grands mondes | même fichier §2.6 à §2.12 | trois papiers de 2026 |
| Brevets des cartes virtuelles, de la transparence, des matières | `P3-…/015-eclairage-et-matieres/003-etudes-etude-brevets-rendu-la-question.md` §4 et §6 | trois brevets d'ombres accordés ou publiés depuis |

## 2. Ce que fait Unreal (rappel, source : `001`)

- Quatre cascades de même résolution (2 048 au niveau 3), profondeur 16 bits, `001 §4.2`.
- Cache des cascades éteint par défaut, et inactif avec les ombres virtuelles, `001 §4.3`, `CL-2`.
- Filtre 5 × 5 de taille fixe en texels, sans réglage par tranche, `001 §4.2`, `CL-17`.
- Boucle CPU par lumière et par primitive à chaque image, `001 §11`, `IMG-F1`.
- Une lumière locale jette tout son cache dès qu'un décor statique change, `001 §4.3`, `CL-3`.
- Ombre de contact par défaut : 8 pas décalés par un bruit qui change, à demi-résolution, `001 §4.4`.
- Ombre des translucides : carte d'opacité de Fourier, en niveaux de gris, `001 §4.3`, `CL-19`.

## 3. Cascades du soleil

### 3.1 Cache à défilement et gel

**Ce que c'est.** Une cascade est une carte d'ombre pour une tranche de distance. Un cache garde les ombres des casseurs immobiles. Quand la caméra avance, la carte « défile » : on redessine seulement la bande neuve.

**Ce que font les autres.**
- Le dépôt ouvert du moteur s&box garde le cache de la cascade lointaine dans une grille : « la translation de la caméra expose de nouvelles bandes, un changement de casseur salit des cellules isolées, les casseurs mobiles se dessinent par-dessus le cache à chaque image » **source** [S24] (en-tête de `ShadowMapper.FarCascade.cs`, lu par extrait de recherche ; date et licence **non vérifiées**).
- Trois petits moteurs documentent la même forme : une couche statique en cache, une couche dynamique par image, des cascades alignées sur les texels, des cascades lointaines mises à jour à tour de rôle (une image sur deux) **source** [S25] (documentation de moteurs peu connus : **source faible**).
- Un livre cité par un extrait de recherche attribue la mise à jour « toroïdale » (le contenu défile en boucle dans la texture) à Acton 2012 **non vérifié** (livre non lu).
- Ubisoft rafraîchit une seconde carte lointaine en roulement sur 16 images (déjà dans `025 §2.1`, point 7).

**Ce que fait Unreal.** Il a le défilement (recouvrement de 0,75 au moins), mais éteint par défaut et inactif avec les ombres virtuelles **source** (`001 §4.3`).

**Comment battre Unreal.**
1. Cache de cascade **allumé d'office**, à défilement par texels entiers, avec une bande neuve par axe. Gain attendu : le soleil, le décor et la caméra immobiles coûtent **zéro passe d'ombre**. Unreal redessine tout (`001 §4.10`). **inférence**.
2. Un compteur de version des ombres décide du gel (même mécanisme que `025 §2.1`, point 4, étendu aux cascades). **inférence**.
3. Un casseur statique qui change salit seulement ses cellules, jamais toute la cascade. **inférence**, avec l'exemple de la grille de s&box [S24].
4. Quand la caméra va très vite, la bande neuve grandit : le design doit dire le repli (redessin partiel d'une cascade, puis plein). **inférence**.

**Piège.** Un défilement par fraction de texel fait trembler les bords. Le défilement se fait en texels entiers, ce qui oblige à aligner la carte sur la grille (pratique courante des moteurs de [S25]). **inférence**.

### 3.2 Densité de texels par tranche

`025 §2.2` traite la découpe et les bornes de profondeur lues sans retour processeur. Je n'ajoute qu'un point.

Unreal donne la même résolution à chaque cascade (`001 §4.2`, point 4). La densité de texels par pixel tombe donc avec la distance. Une cible de densité par tranche, et non une taille unique, répond à l'exigence `EX-5` de `001`. **inférence**.

## 4. Filtrage et pénombre

**Ce que c'est.** Filtrer une carte d'ombre, c'est moyenner plusieurs tests de profondeur pour adoucir le bord. La pénombre est la zone floue entre ombre et lumière.

**Ce que fait Unreal.** Noyau de 5 × 5 texels au plus, résultat mis au carré, aucun réglage par tranche (`001 §4.2`, `CL-17`, `IMG-F16`). La pénombre grandit donc en unités du monde avec la distance de la tranche.

**Options relevées.**
- **Ombres moments** (Peters et Klein, I3D 2015). Quatre moments de puissance sont stockés dans 64 bits par texel. On les filtre comme une texture. **source** [S23] (résumé de la thèse de Bonn et article). L'article JCGT dit qu'ils se filtrent comme les ombres à variance, avec une qualité nettement supérieure **source** [S23].
- Le même auteur note qu'avec quatre moments en 32 bits flottants, le texel coûte 128 bits, « assez cher ». Il propose une quantification non linéaire à 64 ou 32 bits (HPG 2017) **source** [S23] (diapositives, extrait).
- **Calcul d'ordre de grandeur** : une carte de 4 096 × 4 096 en profondeur 16 bits pèse 32 Mo (`001 §4.3`). En 64 bits par texel, elle pèserait 128 Mo (4 096² × 8 octets). **inférence** (calcul).
- La pénombre qui grandit avec la distance à l'occulteur relève de `025 §2.5` (estimation d'occulteur, rayons dans la carte aux seuls pixels incertains). Je n'y ajoute rien.

**Brevets.** Aucun brevet n'a été trouvé sur les ombres moments. Une recherche sur « filtered shadow mapping » a rendu le brevet d'Intel US 9,761,001 B2, dont le résumé parle d'ombres floutées par le mouvement avec des couches. **source** (résumé). Il ne concerne pas les ombres moments. Sa revendication 1 n'a pas pu être lue (page refusée). **non vérifié**.

**Comment battre Unreal.**
1. Définir le rayon de pénombre **en unités du monde** (réglage lisible), converti en texels par tranche. Unreal l'exprime en texels. Gain : la pénombre ne change plus d'aspect au raccord de deux tranches. **inférence** (le défaut est dans `001`).
2. Pour les tranches lointaines, tester les ombres moments au banc (`B-oci-3`). Leur coût de filtrage ne dépend plus de la taille du noyau. Leur coût en mémoire est quatre fois celui de la profondeur 16 bits. **inférence** (calcul ci-dessus). Conclusion identique à `025 §2.2` : ce n'est qu'un candidat.
3. Ne pas mettre le résultat au carré. Ce choix d'Unreal sert à compenser un flou jugé trop fort (`001 §4.2`, point 8). **inférence**.

## 5. Cartes des lumières locales

`025 §2.3` décrit l'atlas à cache (HypeHype, SIGGRAPH 2025), la projection octaédrique et les mises à jour réparties. La décision DEC-160 le retient. Je ne le refais pas.

**Ce que fait Unreal.** Un cube de six faces par ponctuelle, cinq tailles, arrondi à la puissance de deux inférieure. Un cache statique et dynamique, 150 Mo au plus, budget de mises à jour illimité, invalidation de toute la lumière au moindre changement statique (`001 §4.3`).

**Ce que j'ajoute.**
1. **Un budget par priorité.** Le moteur s&box limite le nombre de cartes locales redessinées par image. Il traite d'abord les lumières les plus « périmées », pondérées par leur taille à l'écran. Les lumières neuves, déplacées ou redimensionnées se mettent toujours à jour **source** [S24] (message de livraison, lu par extrait).
2. **Une région sale par lumière.** Si un casseur statique change, seule la partie de la carte qu'il touche se redessine. Unreal jette toute la lumière (`CL-3`). **inférence**.
3. **Une carte en deux couches** (statique, dynamique) avec recopie, comme Unreal, mais sans jeter la couche statique à chaque changement lointain. **inférence**.

**Brevets lus (revendication 1 entière).** Deux brevets touchent ce sujet. Je les décris dans la partie 5 (§1). En bref :
- **US 12,746,467 B2** (Activision, accordé le 2026-09-29) : moduler la résolution des cartes de plusieurs lumières ; fixer une quantité de mémoire ; calculer la taille de chaque carte et leur taille totale ; calculer un facteur d'échelle composite par lumière ; **l'appliquer uniformément à toutes les cartes** quand la taille totale dépasse un pourcentage de la mémoire fixée. **source** [P1].
- **US 12,315,068 B2** (Warner Bros, accordé le 2025-05-27) : allouer des cartes à résolutions différentes par lumière ; **les comprimer en quantifiant chaque texel** ; les ranger dans une structure pour un groupe de fils de calcul par tuiles ; les afficher. **source** [P2].

**Lien avec nos décisions.** DEC-294 (1) demande un budget en temps et en mémoire, avec un repli ordonné (netteté, fréquence, méthode, ombre de contact). Un repli **ordonné par lumière** (chaque lumière a son rang et son palier) diffère d'un facteur commun appliqué à toutes les cartes. **inférence**, pas un avis juridique. À faire lire par le conseil (question Q1 de l'index).

**Cube ou octaèdre.** Le brevet NVIDIA US 8,648,856 (carte d'ombre en cube, priorité du 2002-07-10) aurait expiré depuis longtemps (20 ans). **inférence** (date seule ; revendications non lues).

## 6. Ombres de contact

**Ce que c'est.** Pour chaque pixel, un rayon court est marché dans la profondeur de l'écran vers la lumière. Il rattrape les petits détails que la carte rate. `025 §2.4` donne le principe et le piège de l'épaisseur.

**Ce que j'ajoute : licence et brevet.**
- Le code de Bend Studio (Graham Aldridge, SIGGRAPH 2023) est sous **Apache-2.0**. Le fichier porte « Copyright 2023 Sony Interactive Entertainment. Licensed under the Apache License, Version 2.0 » **source** [S22] (en-tête lu dans un port tiers ; page de l'auteur : aucun texte de licence lu). Apache-2.0 est dans la liste blanche de `deny.toml`.
- Le code a servi au soleil dans Days Gone (`025 §2.4`). Des mods de jeux tiers l'ont porté (Valheim, SnowRunner, d'après des extraits de recherche) **source** [S22] ; ces ports ne prouvent rien sur la qualité.
- Le brevet **US 11,810,241 B2** (Electronic Arts, accordé le 2023-11-07, publié US 2023/0316630 A1) décrit des « ombres de contact tracées par rayons » : une carte d'ombre donne les pixels à l'ombre ; pour les pixels de bord proches d'un occulteur (sous une distance seuil), on **trace un rayon** vers la lumière ; ces pixels prennent la valeur du rayon, les autres celle de la carte **source** [P3] (revendication 1 lue en entier).
- Le tracé de Bend marche dans la profondeur de l'écran. La revendication parle de « ray tracing » depuis le point de l'objet. Savoir si une marche dans la profondeur entre dans ce mot : **non tranché**. À faire lire (Q1).

**Ce que fait Unreal.** Jitter à 8 pas, demi-résolution, un bruit qui change à chaque image ; l'autre méthode (60 pas, pleine résolution) est éteinte (`001 §4.4`).

**Comment battre Unreal.**
1. Pleine résolution, une méthode stable à bruit fixe quand rien ne change. Gain : plus de scintillement de contact à l'arrêt. **inférence** ; le coût de Bend en millisecondes **non vérifié** (aucun chiffre lu, ni ici ni dans `025`).
2. Le contact est le repli de tout palier (DEC-160, `EX-8`).
3. La taille d'onde de calcul (64 pour Bend) doit être lue sur la machine : les GPU Apple ont une autre largeur. **inférence** ; la largeur exacte **non vérifiée** ici.

## 7. Ombres des translucides

**Ce que fait Unreal.** Une carte d'opacité de Fourier : deux surfaces couleur à demi-résolution, huit canaux par texel, trois harmoniques, **niveaux de gris**, avec des oscillations autour des bords (`001 §4.3`, `CL-19`).

**Options.**
- Les ombres moments gèrent des occulteurs translucides : titre « Beyond Hard Shadows: Moment Shadow Maps for Single Scattering, Soft Shadows and Translucent Occluders » **source** [S23] (résumé lu, lieu de publication **non vérifié**).
- La transmittance **colorée** d'une vitre mince se calcule sans ordre : le produit des transmittances ne dépend pas de l'ordre. On peut l'écrire par mélange multiplicatif dans une carte RGB en espace lumière. **inférence**. Piège : un récepteur entre deux vitres reçoit une valeur fausse. Pour la fumée et les volumes, il faut une représentation avec la profondeur (`015 §2.11`, extinction en voxels ; `025 §2.9`).
- Gain attendu : l'ombre d'un vitrail devient colorée, ce qu'Unreal ne fait pas. Mémoire : une carte RGB 8 bits à demi-résolution coûte 4 octets par texel, contre 8 canaux chez Unreal (`001 §4.3`). **inférence** (comptage de formats).

## 8. Ombres lointaines : ce qu'Epic fait en 5.8

Unreal 5.8 ajoute en mode expérimental un chemin « Prefiltered Distant » : les casseurs lointains se dessinent dans la clipmap à bien plus basse résolution, avec un préfiltrage et une reprojection temporelle ; le résultat « souvent plus proche de la vérité que SMRT » **source** [S21] (Looman, notes de version, mis à jour le 2026-08-27 ; lu par un tiers). Le même texte dit que la 5.8 est la dernière version d'Unreal 5 avant le travail sur Unreal 6 [S21].

**Lecture.** Epic reconnaît que le filtrage classique fonctionne mal au loin. Notre réponse (champ de distance global ou niveau de page plus grossier) est dans `025 §2.7`. **inférence**. Le coût et la qualité du chemin d'Epic : **non vérifiés** (notes seulement).

## 9. Papiers de 2024 à 2026 lus

| Papier | Ce que c'est | Pour nous | Marque |
|--------|--------------|-----------|--------|
| « Real-Time Pixel-Perfect Hard Shadows with Leak Tracing », TU Clausthal, juin 2024 [S26] | ombres dures exactes ; un masque temporel de 3 bits par lumière ; la partie statique de la carte se réutilise et se met à jour par endroits ; marche avec la géométrie dynamique et les lumières lentes (soleil) | piste pour le gel et les nombreuses lumières ; lieu de publication, code, licence, coût : **non vérifiés** | **source** (résumé) |
| « Denoiser-Friendly Tile-Distributed Visibility and Shading… », TH Nürnberg, actes d'Eurographics, 2026-11-05 [S27] | une sous-liste de lumières par pixel dans l'éclairage par tuiles, bruit adapté au débruiteur ; 2 800, 7 700 et 41 000 lumières ; erreur d'image réduite de 14 à 41 % face à la meilleure autre méthode | foule de lumières sans réservoir (DEC-149) ; relève de `025 §2.10` ; brevet : **non lu** | **source** (résumé) |
| « Occlusion-Point Reuse for Ray-Traced AO and Shadow », arXiv 2607.23122, 2026-07-25 [S28] | réutilise les points d'occultation premiers pour l'AO et les ombres de lumières surfaciques ; matériel de rayons | relève de `025 §2.6` | **source** (résumé) |
| « Many-Light Rendering Using ReSTIR-Sampled Shadow Maps », Eurographics 2025 [S29] | échantillonnage par réservoirs des cartes d'ombre | **écartée** : DEC-149 interdit les réservoirs | **source** (titre) |

## 10. Comment battre Unreal : tableau

| # | Technique | Gain attendu | Source | Marque |
|---|-----------|--------------|--------|--------|
| O1 | Cache de cascade allumé d'office, défilement par texels entiers, compteur de version | 0 passe d'ombre à l'arrêt, contre un redessin complet par image (`001 §4.10`) | [S24], [S25], `001` | **inférence** ; mesure `B-oci-1` |
| O2 | Région sale par lumière et par cascade | un décor lointain qui change ne jette plus toute la carte (`CL-3`) | [S24] (cascade) | **inférence** |
| O3 | Budget d'ombres par priorité de lumière, repli non uniforme | coût plafonné et lisible ; évite le facteur commun du brevet [P1] | [S24], [P1] | **inférence** ; avis du conseil |
| O4 | Pénombre en unités du monde, sans mise au carré | pénombre stable d'une tranche à l'autre (`CL-17`) | `001` | **inférence** |
| O5 | Ombres moments pour les tranches lointaines (candidat) | filtrage dont le coût ne dépend pas du noyau ; mémoire × 4 | [S23] | **source** pour la technique ; gain **à mesurer** (`B-oci-3`) |
| O6 | Ombre de contact stable et pleine résolution (méthode Bend, Apache-2.0) | plus de scintillement à l'arrêt | [S22] | **source** (licence) ; **inférence** (gain) |
| O7 | Ombre colorée des translucides par transmittance RGB | vitrail coloré ; 4 octets par texel contre 8 canaux | `001`, [S23] | **inférence** |

## 11. À la mode, mais ne convient pas

- **ReSTIR et ses cartes d'ombre échantillonnées** [S29] : interdit par DEC-149.
- **Cartes d'ombre en cube de six faces par défaut** : elles ne sont pas fausses, mais l'atlas octaédrique de `025 §2.3` coûte une seule texture. **inférence**.
- **Débruiteur d'ombre du fabricant** : licence fermée, voir `025 §2.6`.
