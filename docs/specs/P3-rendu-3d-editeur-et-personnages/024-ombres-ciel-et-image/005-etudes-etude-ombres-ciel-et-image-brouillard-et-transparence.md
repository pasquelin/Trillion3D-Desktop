# Étude de recherche : ombres, ciel et image — partie 3/5 : brouillard et transparence
Index : [étude](002-etudes-etude-ombres-ciel-et-image.md)

Les marques : **source**, **inférence**, **non vérifié**. Les `[S#]` et `[P#]` renvoient à la partie 5. Les `001 §` renvoient à `001-etude-reference.md`.
Les chiffres d'Unreal viennent de la lecture de son source. Aucun n'est une mesure.

## 1. Ce que cette partie couvre, et ce qu'elle renvoie

Couvre : brouillard de hauteur, brouillard volumétrique, volumes locaux, rayons de lumière, transparence (tri, éclairage, ombres reçues).

| Sujet voisin | Où | Ce que j'en prends |
|--------------|----|--------------------|
| Brouillard volumétrique local, un volume de « froxels » pour tout | `P3-…/015-eclairage-et-matieres/007-…-l-etat-de-l-art-technique-par-tech.md` §2.13 | la conclusion (un seul volume), sans la refaire |
| Transparence sans ordre : WBOIT, MBOIT, AVBOIT, mesures d'Activision, recommandation | même fichier §2.11 | la conclusion ; DEC-199 et T-NON-34 gardent WBOIT en repli |
| Brevets de la transparence | `015/003-etudes-etude-brevets-rendu-la-question.md` §6 | je ne touche pas ses verdicts |
| Ombres lues par le brouillard et les translucides | `025 §2.9` | une seule question de visibilité |
| Masque de réactivité des translucides pour l'agrandisseur | `032` | `032` le traite |

Un **froxel** est un voxel en forme de tronc de pyramide, aligné sur la caméra : la grille suit l'écran en largeur et en hauteur, et la profondeur en tranches.

## 2. Ce que fait Unreal (rappel, source : `001 §4.7`, `§4.8`)

- Brouillard de hauteur : une passe plein écran sur les opaques. Chaque translucide calcule le sien, **par sommet** par défaut (`001 §4.7`).
- Brouillard volumétrique : grille de 16 px × 64 tranches dans le code, 8 px × 128 aux niveaux élevés. Éteint aux deux niveaux les plus bas. **Entièrement recalculé à chaque image**, avec un historique de poids 0,9 et un bruit qui change (`IMG-F5`).
- Cellules en demi-flottants à quatre canaux (8 octets). Un volume pèse environ 33 Mo en 1 920 × 1 080 à 8 px et 128 tranches (calcul de `001 §4.7`). De trois à cinq volumes par vue (`001 §7`).
- Les valeurs de départ et d'opacité du brouillard de hauteur ne sont pas gérées par le brouillard volumétrique (`001 §4.7`).
- Translucides : tri par objet, éclairés par un volume grossier à deux cascades (24 à 64 cellules par côté, environ un mètre par cellule), sans reflets d'écran ni occlusion ambiante (`001 §4.8`).

## 3. Brouillard volumétrique

### 3.1 Ce que font les autres

| Qui | Ce qu'ils font | Source |
|-----|----------------|--------|
| Frostbite, 2015 (Hillaire) | rendu volumétrique **unifié** : un volume de froxels pour le brouillard, les particules, les volumes locaux ; une diffusion par froxel puis une intégration le long du rayon ; tuiles de lumières partagées | [S44] (titre et `015 §2.13`) ; **non relu ici** |
| Enshrouded (Keen Games), GPC 2025 | un système de froxels pour l'atmosphère et la météo, des volumes de brume dense marchés par rayons, un chemin de marche séparé pour les nuages ; but annoncé : « de meilleurs visuels à coût semblable » | [S19] (résumé de la conférence) |
| Enshrouded, exemple de diapositive | textures 3D comme cache des milieux et de la lumière ; « basse résolution, par exemple 160 × 90 × 64 » ; calcul parallèle par froxel ; intégration le long de la profondeur, un résultat par froxel | [S19] (extrait de diapositive) |
| MegaLights (Unreal), SIGGRAPH 2025 | « pour le brouillard volumétrique, nous utilisons une grille de froxels alignée sur la caméra ; nous avons besoin de filtrage temporel, mais la reprojection cause des erreurs visibles que nous ne pouvons pas… » (phrase coupée) | [S20] (extrait) |
| Snowdrop (Avatar) | « nous marchons uniformément à travers le brouillard et les nuages » | [S45] (entretien, 2023) |

**Lecture.**
- Epic dit lui-même que la reprojection du brouillard cause des erreurs visibles [S20]. L'historique du brouillard est donc un point faible reconnu. **source**.
- La résolution de 160 × 90 × 64 est un **exemple** de diapositive, pas un réglage livré. **source**.

### 3.2 Ordre de grandeur de la mémoire (calcul, pas mesure)

| Grille | Cellules | Octets par cellule | Taille d'un volume |
|--------|----------|--------------------|--------------------|
| Unreal, 1 920 × 1 080, 8 px, 128 tranches (`001 §4.7`) | 240 × 135 × 128 = 4 147 200 | 8 | environ 33 Mo |
| Exemple Enshrouded 160 × 90 × 64 [S19] | 921 600 | 8 (si le même format) | environ 7,4 Mo |

Le rapport est de 4,5 en cellules. La cellule horizontale passe de 8 à 12 pixels à 1 080p (1 920 / 160). **inférence** (calcul). Qualité : **à mesurer** (`B-oci-8`). Le gain n'existe que si le brouillard reste net malgré des cellules plus larges.

### 3.3 Un seul volume pour tout voile

La conclusion de `015 §2.13` tient : un volume de froxels pour le brouillard global, les volumes locaux et l'extinction de la transparence. J'y ajoute deux points.

1. **La perspective aérienne y entre.** Unreal la calcule dans un autre petit volume, à 96 km, avec un réglage manuel pour éviter de compter le lointain deux fois (`CL-8`, `IMG-F9`). Frostbite lit déjà la luminance de l'horizon pour son brouillard de hauteur [S2, diapositive 56]. **inférence** : le milieu décrit en partie 2 (§3.5) nourrit le brouillard de hauteur, la perspective aérienne et les volumes locaux ; le voile lointain n'a qu'un seul calcul.
2. **Les rayons de lumière viennent du volume.** Le flou radial à l'écran d'Unreal est faux quand le soleil sort de l'écran (`IMG-F18`). Les rayons sont déjà dans la diffusion du volume (`EX-12`). **inférence**.

### 3.4 Historique : une interdiction de DEC-163 s'applique

- Une thèse de l'université de Göteborg propose un anti-crénelage temporel **dans les froxels** ; elle conclut que l'**écrêtage par variance** appliqué directement aux données des froxels donne de bons résultats **source** [S30] (résumé ; suite de la phrase non lue).
- DEC-163 interdit tout rejet d'historique par « moyenne ± écart-type » à cause du brevet NVIDIA US 10,116,916 B2 (voir `032-…/003-…` §3.1 ; dans la suite « `032` §3.1 » désigne ce fichier). Le brevet parle de pixels d'une image ; les froxels sont une grille 3D. Savoir si la règle s'étend aux froxels : **non tranché**. **inférence** : par prudence, la règle de DEC-163 vaut aussi pour le brouillard et les nuages tant que le conseil n'a pas répondu (question Q1).
- Les voies sans ce brevet, selon `032` §3.1 : boîte min/max du voisinage, tests de profondeur et de vitesse. **source** (`032`).
- Le brevet voisin « History clamping for denoising dynamic ray-traced scenes » (US 11,783,455 B2 et ses sœurs) reste **non lu** (`032`). **non vérifié**. À lire avant tout filtre temporel de lumière, ce qui inclut les ombres stochastiques de `025` et le brouillard.

### 3.5 Gel et région sale

Unreal refait la grille entière à chaque image, même immobile (`IMG-F5`, `001 §4.10`).

- **Gel.** Quand la caméra, les lumières, les volumes et les ombres sont immobiles, l'historique converge puis l'on arrête de calculer, comme la règle « converger puis geler » de `032-…/006-…` §4 (T4). **inférence**.
- **Caméra en mouvement.** La grille suit la caméra : tout bouge. Il faut une reprojection. **source** (`001`, `IMG-F5`).
- **Région sale.** Une lumière, un volume ou un décor qui change sale seulement les froxels qu'il touche (`015 §2.13`, point 2). **inférence**.
- Tout dépend du compteur de version d'ombres de `025 §2.1`, point 4. **inférence**.

### 3.6 Diffusion multiple dans le brouillard dense

Unreal 5.8 ajoute une « diffusion sous la surface rapide » (FSSS) au brouillard volumétrique et aux volumes locaux : elle simule la diffusion multiple, ce qui rend le brouillard dense, la fumée et la poussière plus flous et mieux intégrés **source** [S21] (annonce de la 5.8). Le détail de la méthode : **non lu**.

**Inférence** : les « octaves » de Wrenninge (une même diffusion simple répétée avec une extinction, une contribution et une anisotropie réduites) servent déjà aux nuages [S2] ; elles s'appliquent au brouillard dense avec le même code. **non vérifié** au banc.

### 3.7 Brevets de Sony sur les grilles de froxels

Cinq documents de Sony Interactive Entertainment (priorité du 2024-07-30) concernent l'échantillonnage d'effets volumétriques sur une grille 3D :
- **GB2643037A**, **EP4687106A1** et la demande américaine US 19/284,557 : échantillonner l'effet sur une grille 3D à une première résolution, **agrandir une partie des résultats par interpolation entre échantillons** pour obtenir une résolution plus haute, puis produire l'image. Les revendications dépendantes citent la grille de froxels, l'interpolation bicubique, des tranches de profondeur. **source** [P6] (revendication 1 lue en entier).
- **GB2643549A** (US 19/301,780) : même chose, mais l'agrandissement est fait par un **modèle d'apprentissage**. **source** [P7] (revendication 1 lue).
- Le statut est celui de **demandes publiées** (la date de publication est 2026-02-04). Aucun brevet accordé lu. **non vérifié** : suite donnée.

**Conséquence (inférence).** Lire un froxel avec un filtre trilinéaire est la pratique ordinaire de l'art. L'étape « échantillonner à basse résolution, puis agrandir par interpolation vers une grille plus fine » est plus étroite. Si notre brouillard agrandit sa grille (sur-échantillonnage bicubique par tranche, par exemple), il faut faire lire ces demandes par le conseil (Q1). Nous n'avons aucun besoin d'un agrandissement par réseau de neurones.

### 3.8 Tableau : comment battre Unreal

| # | Technique | Gain attendu | Source | Marque |
|---|-----------|--------------|--------|--------|
| F1 | Un volume de froxels pour brouillard, perspective aérienne, volumes locaux, extinction de la transparence | un seul voile lointain ; moins de volumes (`001 §7` : de 3 à 5) | `015 §2.13`, [S2] | **inférence** |
| F2 | Grille de l'ordre de 160 × 90 × 64 en palier standard | environ 7,4 Mo par volume contre 33 Mo (calcul) | [S19] | **inférence** ; qualité à mesurer (`B-oci-8`) |
| F3 | Gel à l'arrêt et région sale | 0 calcul quand rien ne change ; Unreal recalcule la grille entière | `001 §4.10`, `032` T4 | **inférence** |
| F4 | Historique par min/max du voisinage et tests de profondeur, sans écart-type | évite le brevet de DEC-163 ; corrige les erreurs visibles dont parle Epic [S20] | `032` §3.1, [S20] | **inférence** |
| F5 | Rayons de lumière tirés de la diffusion du volume | plus de rayons faux hors écran (`IMG-F18`) | `001`, `EX-12` | **inférence** |
| F6 | Octaves de diffusion multiple dans le brouillard dense | rivalise avec le FSSS d'Unreal 5.8 sans table dédiée | [S2], [S21] | **inférence** ; à mesurer |

## 4. Brouillard de hauteur analytique et palier bas

Pour un appareil modeste, un brouillard de hauteur à forme fermée (densité exponentielle) suffit. Il rejoint la perspective aérienne en lisant la luminance diffusée à l'horizon : transition « ciel et brouillard sans couture », couverture et phase par pixel ; limites : il suppose un brouillard bas, ignore l'ombre des opaques et l'auto-ombrage **source** [S2], diapositive 56. Cette forme remplace le volume aux niveaux les plus bas (`015 §2.13`, point 4). **inférence** pour le palier.

## 5. Transparence

### 5.1 Ce qui est déjà tranché

`015 §2.11` compare tri par objet, WBOIT, MBOIT, listes par pixel et AVBOIT, avec les mesures d'Activision (PS5, 4K : surcoût d'environ 0,31 à 0,35 ms hors dessin ; mémoire 4 à 66,3 Mo). DEC-199 et T-NON-34 : WBOIT est le repli prêt et le seul chemin avant l'avis du conseil sur le brevet d'Activision. Je ne change rien.

### 5.2 Ce que j'ajoute

1. **Transparence exacte en mémoire de tuile.** Apple publie un exemple de transparence sans ordre par « blocs d'image » : « l'exemple tire parti de la mémoire de tuile des GPU Apple silicon pour évaluer rapidement la profondeur et la couleur de chaque fragment » **source** [S37] (documentation d'Apple, lue le 2026-12-18). La même page d'Apple sur les GPU à tuiles dit que les GPU Apple plus récents facilitent la transparence sans ordre **source** [S37]. Cela rejoint la mention de `015 §2.11` (« conçu sans être mesuré »). **Inférence** : sur Apple, c'est un candidat de chemin principal, parce qu'il évite la mémoire globale. Le nombre de couches de l'exemple : **non lu**. Aux autres plateformes, ce chemin n'existe pas : WBOIT sert de repli (DEC-148 : égalité).
2. **Accélération par échantillonnage adaptatif et reprojection pour la transparence stochastique.** Une affiche de Pacific Graphics 2026 (« A Spatio-Temporal Acceleration Framework for Order-Independent Transparency ») combine échantillonnage adaptatif par tuiles, cadence de shading variable si présente, et reprojection temporelle **source** [S38] (affiche ; chiffres non lus). **inférence** : piste pour la transparence stochastique, que `015` n'a pas retenue. À ne pas suivre sans banc.
3. **Le translucide lit le brouillard à pleine qualité.** Unreal lit le brouillard une fois par sommet (`001 §4.7`). Frostbite évaluait la perspective aérienne par sommet sur les translucides en 2016 [S2, diapositive 20]. Avec un volume de froxels unique (§3.3), la lecture **par pixel** coûte une lecture 3D. **inférence** ; `EX-14`.
4. **Éclairage des translucides** : lumières de la grille partagée, ombres lues directement par la question unique de `025 §2.9`, pas un volume grossier à deux cascades (`001 §4.8`, `IMG-F10`). **inférence** ; `EX-14`.

### 5.3 Brevets voisins

- **US 9,582,929 B2** (Confetti Interactive, « Dynamic skydome system », accordé le 2017-02-28, expiration ajustée 2035-02-10) : la revendication 1 vise l'accumulation dans une texture du GPU d'une profondeur et d'un poids par objet avec trois formules de mélange données, puis une reconstruction de la profondeur et un éclairage en une passe **source** [P5] (revendication 1 lue en entier). **inférence** : ce n'est ni WBOIT, ni la profondeur moyenne des nuages de Frostbite (qui ne mélange pas par ces formules). Risque faible. À lire par le conseil avec le reste (Q1).
- Les brevets d'OIT déjà triés par `015 §6.3` (US 8,633,948 des pointillés ; WBOIT, MBOIT libres) ne changent pas.

### 5.4 Tableau : comment battre Unreal

| # | Technique | Gain attendu | Source | Marque |
|---|-----------|--------------|--------|--------|
| T1 | Transparence exacte en mémoire de tuile sur GPU à tuiles ; WBOIT ailleurs | ordre exact sans mémoire globale (Apple) ; Unreal trie par objet seulement (`IMG-F10`) | [S37], `015 §2.11` | **source** (existence) ; gain à mesurer (`B-oci-9`) |
| T2 | Brouillard et ombres lus par pixel sur le translucide | plus de brouillard par sommet ; ombres sans volume à 1 m | `001 §4.7`, `001 §4.8` | **inférence** |
| T3 | Masque de réactivité et vecteur de mouvement des translucides pour l'agrandisseur | fin des fantômes (`CL-10` de `032`) | `032` | **source** (`032`) |

## 6. À la mode, mais ne convient pas

- **Transparence neuronale ou stochastique pour les gaussiennes** (« STAR-NT », arXiv 2606.16747 ; « SteadySplats », arXiv 2610.05576 ; « Gaussian Stippling », arXiv 2609.38488 ; tous de 2026) : les titres et résumés visent le rendu de nuages de gaussiennes (SteadySplats et Gaussian Stippling) ou une transparence neuronale (STAR-NT, cible non lue). Nous rendons des triangles. **inférence** d'après les résumés ; **non lus** en détail.
- **Agrandissement du volume par réseau** : couvert par le brevet [P7] et sans besoin pour nous.
- **Marche de rayons uniforme à travers brouillard et nuages** (Snowdrop [S45]) : coût proportionnel aux pixels ; le gel et la région sale de §3.5 deviennent impossibles. **inférence**.
