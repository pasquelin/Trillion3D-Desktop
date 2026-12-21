# Étude de recherche : ombres, ciel et image — partie 2/5 : ciel, atmosphère et nuages
Index : [étude](002-etudes-etude-ombres-ciel-et-image.md)

Les marques : **source**, **inférence**, **non vérifié**. Les `[S#]` renvoient à la partie 5. Les `001 §` renvoient à `001-etude-reference.md`.
Les chiffres d'Unreal viennent de la lecture de son source. Aucun n'est une mesure. Les chiffres des autres moteurs viennent de leurs auteurs, avec leur matériel.

## 1. Ce que cette partie couvre, et ce qu'elle renvoie

Couvre : atmosphère physique, perspective aérienne, soleil, lune, étoiles, lumière du ciel, nuages volumétriques.

| Sujet voisin | Où | Pourquoi je ne le refais pas |
|--------------|----|------------------------------|
| Ombre des nuages, nuages comme occulteurs | `025 §2.9` | question unique de visibilité déjà posée |
| Brouillard volumétrique, volumes locaux | partie 3 de cette étude, et `015 §2.13` | un seul volume pour tout voile (EX-10) |
| Nuages et historique dans l'agrandisseur | `032` (`001` de 032, ligne « accumulations ») | l'agrandisseur y est traité |
| Lumière du ciel pour l'indirect (sondes) | `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (P3), `illumination-globale` (P10) | le ciel n'est que la source |
| Météo (pluie, neige), surfaces mouillées | particules (`026`), matières (`015`) | **non cherché ici** : budget |

## 2. Ce que fait Unreal (rappel, source : `001 §4.5`, `§4.6`)

- Deux tables à longue vie (transmittance, diffusion multiple), refaites seulement si le milieu change.
- Trois tables recalculées **à chaque image et par vue** : vue du ciel (192 × 104), volume de perspective aérienne (32 × 32 × 8 à 32 tranches sur 96 km), ciel lointain 1 × 1 (`IMG-F3`).
- Une transmittance **en niveaux de gris** sert à mélanger le ciel avec ce qu'il y a derrière (`001 §4.5`, point 3).
- La teinte du soleil se calcule sur le processeur, une fois par scène, en 15 pas (`CL-18`).
- Capture temps réel de la lumière du ciel : cycle de 16 images, sans test de changement.
- Pas de lune, pas d'étoiles, pas de phases (`IMG-F7`).
- Nuages : une seule couche, un rayon sur 16 pixels par image, jusqu'à 768 pas et 80 échantillons d'ombre par pas, aucune valeur de qualité par niveau (`IMG-F4`).

## 3. Atmosphère

### 3.1 Les modèles connus

**Ce que c'est.** L'atmosphère diffuse la lumière du soleil (Rayleigh pour l'air, Mie pour les poussières et gouttes). Pour la rendre vite, on précalcule des tables (« LUT » : table de consultation) et on les lit.

| Modèle | Idée | Code et licence | Source |
|--------|------|-----------------|--------|
| Bruneton et Neyret, 2008 | tables à 4 dimensions de diffusion multiple, ombre de la Terre, rayons de lumière | **BSD-3-Clause**, © 2017 Éric Bruneton, dépôt `ebruneton/precomputed_atmospheric_scattering` (licence lue le 2026-12-18) | [S3] |
| Hillaire, 2020 (Epic) | tables à 2 et 3 dimensions, aucune table haute, approximation de la diffusion multiple, perspective aérienne en volume | code d'Epic sous **MIT**, © 2020 Epic Games (licence lue) | [S1], [S4] |
| Hillaire, Frostbite 2016 | variante d'EA : tables, ozone, volume 32 × 32 × 16, nuages | diapositives d'EA | [S2] |
| Bevy 0.18 (Rust, janvier 2026) | implémentation Rust de l'article de 2020, avec un asset « milieu de diffusion » | dépôt Bevy ; licence **non relue ici** | [S5] |
| Schneegans et coll., 2024 et 2025 | Bruneton généralisé : théorie de Mie, réfraction, éclipses | CosmoScout VR, **MIT** (fichiers de Bruneton en BSD-3) | [S6], [S7], [S8] |
| Modèle de Prague (Wilkie 2021, Vevoda 2022) | ciel **spectral et polarisé**, soleil sous l'horizon, grande plage de longueurs d'onde | code **Apache-2.0** ; données de coefficients à part, licence **non vérifiée** | [S9] |

**Règle DEC-071.** Le code d'Epic sous MIT [S4] vient de l'éditeur de l'app de référence. Nous écrivons à partir de **l'article** [S1] et des diapositives d'EA [S2], jamais à partir du code d'Epic. Le code de Bruneton [S3] est indépendant d'Epic. **inférence** (lecture de la règle).

**Limite.** L'article de 2020 [S1] n'a pas pu être lu en entier (PDF illisible par mon outil). Seul son résumé l'a été. Les chiffres de coût de l'article : **non vérifiés**.

### 3.2 Chiffres publiés

| Mesure | Valeur | Matériel et date | Source |
|--------|--------|------------------|--------|
| Mise à jour des tables, ordre de diffusion 4, en une image | 3,50 ms par image | Xbox One, 720p, SIGGRAPH 2016 | [S2], diapositive 21 |
| Même mise à jour étalée sur 19 images | 0,22 ms par image en moyenne | idem | [S2], diapositive 21 |
| Volume de perspective aérienne 32 × 32 × 16 | 0,05 ms | idem | [S2], diapositive 21 |
| Ciel et perspective aérienne, image principale | 0,42 ms | idem | [S2], diapositive 21 |
| Atmosphère vue de l'espace, Full HD, sans réfraction | 1,38 ms (GTX 1650 Ti) ; 0,72 ms (RTX 4070 Super) | Eurographics 2025 | [S7], table 2 |
| Même vue avec réfraction | 1,74 ms ; 0,76 ms | idem | [S7], table 2 |
| Surface lunaire, Full HD, sans puis avec l'ombre d'éclipse | sans : 0,28 ms (GTX 1650 Ti), 0,048 ms (RTX 4070 Super) ; avec : 0,33 ms, 0,052 ms | idem | [S7], table 1 |

Ces chiffres sont **anciens** (2016) ou **d'une autre classe de machine** (cartes NVIDIA, 2025). Ils bornent l'ordre de grandeur. Aucun n'est une mesure de notre moteur ni de la machine de mesure.

### 3.3 Ce qu'il faut recalculer, et quand

- **Tables de milieu** (transmittance, diffusion multiple) : seulement si le milieu change. Unreal le fait déjà (`INV-5`). Frostbite répartit le calcul sur plusieurs images et interpole le dernier résultat pendant ce temps (3,50 ms → 0,22 ms par image, [S2]). **source**. Gain pour nous : une transition de météo ne crée plus de pic de 3,5 ms. Le matériel de 2016 interdit d'en tirer un chiffre pour nous. **inférence**.
- **Tables de vue** (vue du ciel, perspective aérienne) : Unreal les refait à chaque image et par vue (`IMG-F3`). Ce qu'il faut : les refaire si le soleil bouge au-delà d'un seuil réglable, si la hauteur du point de vue change, ou si le milieu change (DEC-294 (3)). **inférence**.
- **La vue du ciel dépend-elle de l'orientation de la caméra ?** Unreal la tourne vers l'avant de la caméra (`001 §4.5`, point 2). Dans le modèle de Hillaire, le ciel a une symétrie autour de l'axe du soleil : la table pourrait être indexée sans l'orientation de la caméra. **inférence** ; **non vérifié** dans l'article (illisible). Si c'est vrai, tourner la caméra ne coûte plus aucun recalcul.
- **Plusieurs vues** (écran partagé, captures) : partager les tables du milieu, ne refaire que celles qui dépendent de la hauteur de la vue (`CL-6`). **inférence**.

### 3.4 Soleil, transmittance par pixel et ciel derrière l'atmosphère

- Frostbite applique la transmittance de l'atmosphère **par pixel** à la luminance du soleil. Sans cela, le disque est trop clair **source** [S2], diapositives 24 et 25.
- Unreal teinte la lumière du soleil par **une seule valeur par scène**, calculée au processeur depuis 500 m d'altitude (`CL-18`). Un sommet et une vallée ont la même teinte.
- Comment battre Unreal : lire la transmittance par pixel dans la table (une lecture de texture par pixel) et garder l'éclairement hors atmosphère sur la lumière. Gain : le coucher de soleil change de teinte avec l'altitude et la vue. **inférence**.
- **Transmittance en couleur.** Unreal mélange le ciel avec une transmittance en niveaux de gris (`001 §4.5`, point 3). Une étoile ou la lune vue derrière l'air bas ne rougit donc pas. Une transmittance à trois canaux le permet. Bevy range lui aussi une transmittance **moyenne** (un canal) dans l'alpha de sa table de perspective aérienne [S5] : la solution n'existe donc pas déjà faite. **inférence** ; le gain visuel reste à voir au banc.
- Assombrissement du bord du disque solaire : Frostbite le modélise (Hestroffer 1998) **source** [S2], diapositive 57. Unreal : non lu dans `001`. **inférence** : à vérifier avant de le compter comme un écart.

### 3.5 Perspective aérienne : profondeur et répartition

- Unreal répartit les tranches linéairement : 96 km divisés par le nombre de tranches (`001 §4.5`, point 2, `CL-7`).
- Bevy répartit aussi linéairement ses 32 tranches sur 32 km **source** [S5] (valeurs par défaut du code lu le 2026-12-18).
- Frostbite 2016 : 16 tranches **source** [S2].
- Comment battre Unreal : répartition non linéaire (beaucoup de tranches près de la caméra) et profondeur maximale tirée de la taille du monde et de la visibilité (`EX-10`). **inférence** ; la répartition non linéaire est déjà celle du brouillard (`001 §4.7`) ; banc `B-oci-6`.
- Un seul voile : les diapositives de Frostbite font coïncider le brouillard de hauteur avec le ciel en lisant la luminance diffusée à l'horizon (« transition ciel et brouillard sans couture ») **source** [S2], diapositive 56. Unreal laisse un réglage manuel (`CL-8`, `IMG-F9`). Bevy introduit un asset « milieu de diffusion » qui décrit des côtes brumeuses ou des planètes sans changer de code **source** [S5]. **Inférence** : une seule description de milieu nourrit l'atmosphère, le brouillard de hauteur et les volumes locaux.

### 3.6 Théorie de Mie, réfraction, éclipses

- Schneegans et coll. remplacent la phase approchée des aérosols par une phase tirée de la **théorie de Mie** : taille des particules, densité, indice de réfraction de chaque constituant. Ils étendent Bruneton, simulent la diffusion multiple, et jugent le résultat « plus réaliste aussi pour notre propre atmosphère » **source** [S6] (résumé). La présentation conclut que la vitesse d'exécution est comparable aux méthodes précédentes **source** [S6] (diapositives). Le calcul est un précalcul, une fois par corps céleste.
- Le même groupe ajoute la **réfraction** (l'horizon se déplace, le soleil se déforme au coucher) et les **éclipses** (le bord rouge de la Terre vu depuis la Lune) **source** [S7].
- Leur code est sous MIT, avec des fichiers de Bruneton sous BSD-3 [S8]. Il date de la version 1.10.0 du 2025-01-27 [S8].
- Pour Hillaire 2020, les auteurs écrivent que la théorie de Mie « pourrait s'y intégrer », mais ne l'ont pas fait **source** [S6]. **Inférence** : on peut précalculer des phases tabulées (Mie) puis les consommer dans une architecture à la Hillaire ; **non vérifié** en pratique.
- Gain contre Unreal : poussières, brume de mer, planètes non terrestres, éclipses, sans réglage manuel de phases. Coût : un précalcul hors exécution. **inférence**.
- Modèle de Prague [S9] : outil d'**étalon** pour mesurer l'erreur de notre ciel au banc (`B-oci-5`), non un chemin d'exécution. **inférence**. La licence des données : **non vérifiée**.

## 4. Lune, étoiles, Voie lactée

Le point (3) « Moteur de ciel » de DEC-138 inclut « heure du jour, soleil, lune et étoiles » dans le moteur de ciel. DEC-146 (2) fixe la Voie lactée. Unreal n'a rien de tout cela (`IMG-F7`).

**Sources utiles.**
- **Lune et étoiles dans Frostbite** : rayon angulaire de la lune d'environ 0,24 à 0,28°, luminance d'environ 2 500 cd/m², la lune sert de seconde source de diffusion ; luminance des étoiles et rayon : « ? » (non résolu en 2016) **source** [S2], diapositive 58.
- **Modèle de ciel nocturne** : Jensen et coll., SIGGRAPH 2001, « A Physically-Based Night Sky Model » : lune simulée par un modèle géométrique éclairé par le soleil, avec cartes d'altitude et d'albédo mesurées ; positions et radiométrie astronomiques **source** [S10] (résumé lu).
- **Étoiles dans le ciel de CosmoScout** : la version 1.10.0 (2025-01-27) rend un sous-ensemble du catalogue Gaia, jugé bien meilleur que Tycho-2 **source** [S8].
- **Rendu en post-effet** : le code de Bevy compose l'atmosphère **par-dessus** un ciel étoilé existant, ce qui montre les étoiles automatiquement selon l'heure **source** [S5] (commentaire du code lu).

**Licences des données (point bloquant).**
- Gaia DR3 : la page d'ESA des archives scientifiques dit **CC BY-NC 3.0 IGO** (usage non commercial). D'autres pages d'ESA et un paquet PyPI disent **CC BY-SA 3.0 IGO** (partage à l'identique). **Contradiction non levée.** **source** [S11]. Aucune des deux n'est dans une liste blanche de données à nous.
- NASA « Deep Star Maps 2020 » : une carte du ciel prête, fabriquée à partir de Hipparcos-2, Tycho-2 et Gaia DR2 d'après la page de la NASA **source** [S12]. Un projet tiers l'écarte parce que Gaia DR2 serait sous CC BY-NC 3.0 IGO **source** [S12] (extrait de recherche). **non vérifié** : la licence exacte du produit de la NASA.
- DEC-146 (2) impose une carte de la Voie lactée **à nous**, fabriquée à partir de données à licence admise. La licence des catalogues de départ (Hipparcos, Tycho-2, Bright Star) : **non vérifiée** (budget). Question Q3 de l'index.

**Éphéméride** (position du soleil et de la lune selon la date et le lieu) : aucun algorithme lu. **non vérifié**.

## 5. Lumière du ciel

**Ce que fait Unreal.** Un cube de 128 capturé par un cycle de 12 états sur 16 images, sans test de changement ; harmoniques d'ordre 2 pour le diffus (`001 §4.5`, point 6, `IMG-F3`).

**Ce que disent les autres.**
- Frostbite capture le ciel sans le disque solaire et l'intègre en lumière ambiante ; il met à jour l'environnement quand le soleil bouge **source** [S2], diapositives 20 et 60.
- Un prototype ouvert (`pl-sky`) revendique le rendu du ciel et de la perspective aérienne avec de petites tables générées sur le GPU, sans grande table à plusieurs dimensions **source** [S13] (extrait de recherche). Il ne dit rien sur des harmoniques sphériques calculées depuis les tables. **non vérifié** : aucune source trouvée qui calcule les harmoniques **directement** depuis les tables, sans passer par un cube.

**Comment battre Unreal.** Le seuil de changement du soleil (DEC-294 (3)) décide si la capture se refait. Entre deux captures, rien ne coûte. **inférence**. Banc : `B-oci-5`.

## 6. Nuages

### 6.1 Familles de méthodes

| Famille | Idée | Qui | Source |
|---------|------|-----|--------|
| Couches 2,5D | un profil vertical par pixel de la carte de météo ; marche de rayons dans la couche | Horizon Zero Dawn (2015, 2017) ; Frostbite 2016 ; Unreal | [S2], [S14] (historique) |
| **Voxels avec champ de distance** | densité en voxels, champ de distance compressé pour sauter le vide, grille de lumière précalculée | **Nubis³**, Horizon Forbidden West : Burning Shores, SIGGRAPH 2023 | [S14] |
| Neuronal | un réseau relumine le nuage | 2026 : voir 6.6 | [S16], [S17] |

Le texte de présentation de Guerrilla dit qu'il laisse les méthodes 2,5D « largement adoptées » au profit des voxels. Il cite : accélération de la marche par champs de distance compressés, modélisation par simulation de fluides, un moyen d'élever la résolution des voxels sans goulot de mémoire, accélération du calcul de lumière, et de nouvelles approximations des bords sombres et de l'éclat intérieur **source** [S14] (page de Guerrilla, 2023-08-05).

### 6.2 Chiffres publiés

**Frostbite 2016** (couche de nuages marchée à 640 × 360 avec reprojection, Xbox One, vers l'horizon) : 0,835 ms au total à 720p (échantillonnage de l'hémisphère 0,090 ms, image principale 0,720 ms, reflet plan 0,035 ms) ; 1,228 ms à 900p **source** [S2], diapositive 44. Matériel et date anciens.

**Nubis³** : les diapositives n'ont pas pu être lues (PDF). Les chiffres ci-dessous viennent des **notes d'un projet tiers** qui cite les numéros de diapositives **source secondaire** [S14] (notes `nubis-sources.md`, lues le 2026-12-18). Ils sont **à vérifier sur les diapositives**.

| Mesure | Valeur citée | Condition |
|--------|--------------|-----------|
| Mémoire d'un paysage de nuages | 0,54 Mo (profil vertical 2,5D) ; 9,4 Mo (enveloppe 2,5D) ; 25,2 Mo (voxels) | diapositive 146 |
| Grille de lumière | 256 × 256 × 32 ; 0,1 à 0,2 ms, étalée sur 8 images ; temps de rendu −40 % ; ombres longues entre nuages | diapositives 113 à 115 |
| Coût sur PS5 à 960 × 540, vue du sol | 10 ms (base), 6,1 ms (avec grille de lumière), 2,2 ms (avec champ de distance et pas adaptatif) | diapositives 151 à 160 |
| Deux passes proche et lointain | 4 ms → 2,1 ms pour la même image (au-delà de 200 m à 960 × 540, en deçà à 480 × 270) | diapositives 151 à 160 |
| Couche du ciel lointain (profil vertical) | 20 ms → 2 ms par étalement sur 16 images | diapositive 44 |
| Reconstruction temporelle | **aucune** pour les voxels et les enveloppes : « ne se résolvent pas en vol rapide » | diapositives 44, 157 |

### 6.3 Lecture : ce qui bat les 80 échantillons d'ombre

Unreal estime la lumière du soleil à chaque pas de vue par un second rayon de 80 échantillons (`001 §4.6`, point 8). Nubis³ marche au plus les deux premiers échantillons, puis lit une grille de lumière construite hors du chemin de vue [S14 notes].

- Calcul : 80 échantillons contre 2 à 3 (deux marches et une lecture de grille) : environ 25 à 40 fois moins d'échantillons d'ombre par pas. **inférence** (arithmétique) ; l'effet sur la qualité reste à mesurer.
- La grille ne change que si le soleil ou les nuages bougent : cela rejoint « rien recalculé quand rien ne change » (D16). **inférence**.
- Le champ de distance saute le vide ; Unreal n'a « pas de saut d'espace vide par défaut » (`001 §4.6`, point 2). **source** (`001`) pour Unreal.
- Pour le ciel lointain (nuages inaccessibles), une couche 2,5D étalée sur 16 images et gelée à l'arrêt coûte peu. **inférence** d'après la ligne « 20 → 2 ms » [S14 notes].

### 6.4 Un papier de 2026 sur l'étalement temporel de la marche

« Rendu temps réel de nuages volumétriques par frustum temporel » (Université du Sichuan, 2026-11) : chaque rayon alterne des points « lourds » (qui calculent la transmittance d'ombre complète et l'écrivent dans une texture 3D d'historique) et des points « légers » (qui la relisent), puis les rôles s'échangent à l'image suivante. Résultat : le coût de rendu baisse en moyenne de 33,91 % ; la perte de PSNR est de 3,05 % (peu d'échantillons) à 19,48 % (beaucoup) ; la perte de SSIM reste sous 0,6 % ; comparé à une marche à pas uniforme **source** [S15] (résumé anglais). Matériel : **non lu**. Code : **non trouvé**. **inférence** : même esprit que la grille de lumière, en plus simple ; gain modeste.

### 6.5 Ombres, diffusion multiple, perspective aérienne sur les nuages

- **Ombre des nuages au sol** : Unreal rend une carte de 150 km de rayon dans au plus 2 048 texels, soit environ 150 m par texel (`CL-16`). Une ombre lue dans la grille de lumière (voxels) ou calculée depuis le profil (2,5D) ne dépend pas d'un rayon de carte. **inférence**.
- **Diffusion multiple** : Frostbite et Unreal approchent la diffusion multiple par des « octaves » d'une même diffusion simple, d'après Wrenninge (2010) **source** [S2], diapositive 61 ; `001 §4.6`, point 8. Nubis³ utilise un champ de probabilité de diffusion dérivé du profil, sans terme « poudre » **source secondaire** [S14 notes].
- **Phase** : somme de deux lobes de Henyey-Greenstein (g₀ = 0,8, g₁ = −0,5, mélange 0,5) pour Frostbite **source** [S2], diapositive 34. Unreal : deux lobes (`001 §4.6`).
- **Intégration** : l'intégration analytique par pas conserve l'énergie, même avec 21 échantillons **source** [S2], diapositives 29 à 34. Unreal : non lu. **inférence** : à écrire d'office.
- **Perspective aérienne sur le nuage** : Frostbite la calcule une fois sur l'interface avant du nuage, avec une profondeur moyenne pondérée par la transmittance, au lieu de la calculer à chaque pas **source** [S2], diapositive 40. Brevet voisin : voir la partie 5 (US 9,582,929 B2, risque faible).

### 6.6 Papiers neuronaux de 2026 : à la mode, mais ne conviennent pas

- « Environmental Volumetric Neural Shading of Clouds for Real-Time Rendering » (PACM CGIT 9(4), 2026-06-29 ; HPG 2026) : un réseau relumine un nuage en maillage avec un encodage « triplan ». Qualité : PSNR de 22,32 dB ; temps de rendu aussi bas que 3,7 ms par image ; entraînement d'environ 20 minutes sur une NVIDIA A100 ; matériel du chiffre de rendu **non lu** **source** [S16] (résumé et diapositives). Un PSNR de 22 dB est faible ; le nuage doit être converti en réseau, ce qui coupe le lien avec l'authoring. **inférence** : on ne le retient pas.
- « Real-Time Volumetric Light Transport Inference without a Path » (TUM, arXiv 2611.12103, 2026-11-09) : un réseau d'attention infère la lumière finale depuis des caractéristiques du premier rayon ; temps réel sur une RTX 5090 **source** [S17]. Dépend d'un matériel à tenseurs ; DEC-148 impose l'égalité des plateformes. **inférence**.
- « Jackknife Transmittance » (Peters, SIGGRAPH Asia 2025) [S18] vise le tracé de chemins Monte Carlo ; il peut servir au rendu de référence (T-RND-18), non au chemin temps réel. **inférence**.

### 6.7 Données et licences

- Le paquet de nuages publié avec Nubis³ (voxels, bruit, champ de distance) **n'a aucun fichier de licence** ; le projet tiers qui le reprend le « traite comme MIT » de lui-même **source** [S14] (`NOTICE.md`). **Non recommandable** : nous écrivons notre générateur de bruit et nos données. **inférence**.
- Les bruits de type Worley et « courbe » sont des techniques publiées. Leur génération se fait chez nous. **inférence**.
- Un autre moteur, Snowdrop (Avatar : Frontiers of Pandora), annonce un nouveau système de nuages volumétriques, marche « uniforme » à travers le brouillard et les nuages **source** [S45] (entretien, 2023) ; le détail technique : **non lu**.
- Microsoft Flight Simulator 2024 : aucune source technique trouvée (seulement des forums). **non vérifié**.

### 6.8 Comment battre Unreal : tableau

| # | Technique | Gain attendu | Source | Marque |
|---|-----------|--------------|--------|--------|
| C1 | Grille de lumière voxel + deux premiers pas marchés | environ 25 à 40 fois moins d'échantillons d'ombre par pas | [S14 notes] ; `001 §4.6` | **inférence** (calcul) ; mesure `B-oci-7` |
| C2 | Saut du vide par champ de distance | pas de marche dans le vide ; Unreal n'en a pas par défaut | [S14] ; `001` | **source** ; gain à mesurer |
| C3 | Plusieurs couches : profils 2,5D pour le ciel lointain, voxels pour les nuages « héros » | mémoire 0,54 Mo contre 25,2 Mo par paysage ; une seule couche chez Unreal (`CL-20`) | [S14 notes] | **source secondaire** ; DEC-294 (4) |
| C4 | Étalement et gel : grille de lumière sur 8 images, couche lointaine sur 16, gel si soleil et nuages immobiles | coût quasi nul à l'arrêt ; Unreal trace 1/16 des pixels à chaque image (`IMG-F4`) | [S14 notes] ; `001` | **inférence** |
| C5 | Deux passes proche et lointain pour les voxels, sans reconstruction temporelle | 4 ms → 2,1 ms (PS5, leur scène) | [S14 notes] | **source secondaire** ; traînées d'Unreal évitées (`CL-10`) |
| C6 | Valeurs de qualité par niveau de rendu | Unreal n'en livre aucune (`001 §4.6`, point 7) | `001` | **source** (`001`) |
| C7 | Perspective aérienne des nuages en un seul échantillon sur l'interface avant | moins d'évaluations par pas | [S2] | **source** |
