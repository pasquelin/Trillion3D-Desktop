# Étude de recherche : ombres, ciel et image — partie 4/5 : image finale
Index : [étude](002-etudes-etude-ombres-ciel-et-image.md)

Les marques : **source**, **inférence**, **non vérifié**. Les `[S#]` et `[P#]` renvoient à la partie 5. Les `001 §` renvoient à `001-etude-reference.md`.
Les chiffres d'Unreal viennent de la lecture de son source. Aucun n'est une mesure.

## 1. Ce que cette partie couvre, et ce qu'elle renvoie

L'étude `P3-…/032-image-temporelle-et-montee-en-resolution/` traite déjà le gros de la fin d'image. Elle couvre le flou de mouvement, la profondeur de champ, le bloom pyramidal de Jimenez, l'exposition par histogramme, les quatre courbes de tonalité (Khronos PBR Neutral, Tony McMapface, AgX, ACES 2.0), le grain et les éclats d'objectif, le budget de 8,33 ms, les bancs B6 à B9 et B13 à B18. Dans la suite, « `032` §4.x » désigne le fichier `032-…/004-etudes-etude-image-temporelle-l-etat-de-l-art-technique-par-tech.md` ; les bancs B6 à B9 sont dans `032-…/005-…` §10 et B13 à B18 dans `032-…/006-…` §7. DEC-163 en a tiré ses choix : table 3D neutre à nous, deux courbes prêtes dont une adaptée à la crête de l'écran, flou, profondeur de champ, grain et éclats éteints par défaut, exposition, bloom et tonalité actifs.

**Je ne refais rien de cela.** Cette partie ajoute ce que `032` laisse « non vérifié » ou n'aborde pas :

| Ajout | Section |
|-------|---------|
| Sortie HDR : lire la crête de l'écran, ce que les systèmes donnent vraiment, conséquence pour le « blanc du papier » | §3 |
| Une courbe de tonalité publiée en 2025 qui prend la crête en paramètre | §4 |
| Exposition sans lecture processeur, mesurée avant l'éclairage | §5 |
| Bloom : énergie et noyau physique | §6 |
| Bruit de lissage et licences des textures | §7 |

## 2. Ce que fait Unreal (rappel, source : `001 §4.8`, `§4.9`)

- Exposition : histogramme à 64 cases, percentiles de 10 à 90 %, vitesses 3 (vers le clair) et 1 (vers le sombre). L'exposition finale se calcule sur le GPU dans la même image. La **pré-exposition** de l'éclairage passe par le processeur, avec jusqu'à 4 copies en attente (`IMG-F12`). La documentation d'Epic confirme les 64 cases comme mode par défaut **source** [S34].
- Exposition locale : une grille bilatérale 3D. La documentation dit qu'elle décompose la luminance en couche de base et couche de détail **source** [S34].
- Bloom : six gaussiennes, copie de départ à 25, 35, 50 ou 100 % de l'écran selon le niveau (`001 §4.9`).
- Table de couleurs 3D de 32 côtés, recalculée quand un réglage change ; la courbe de tonalité et la transformation vers l'écran sont **dans la table**.
- Sortie HDR : dix modes, deux crêtes figées à 1 000 et 2 000 nits (`CL-14`, `IMG-F14`).
- Un grain triangulaire de quantification est toujours ajouté en fin de tonalité.

## 3. Sortie HDR : lire la crête de l'écran

**Ce que c'est.** « HDR » veut dire que l'écran affiche des blancs plus lumineux que le blanc des interfaces. La **crête** est la luminance maximale que l'écran peut montrer. Le **blanc du papier** est la luminance du blanc d'une interface ordinaire.

### 3.1 macOS : EDR

Apple décrit le modèle ainsi **source** [S31] (documentation Metal « Performing your own tone mapping », lue le 2026-12-18) :
- Une valeur de pixel de **1,0** correspond au maximum de luminosité SDR. Ce n'est pas la luminosité maximale de l'écran. L'écart au-dessus est la **marge** (« headroom »).
- Exemple de la page : interface à 100 nits, panneau à 400 nits : les valeurs jusqu'à 4,0 s'affichent. Si l'utilisateur monte l'interface à 200 nits, 1,0 vaut 200 nits et 2,0 vaut 400 nits.
- La borne haute change d'un instant à l'autre. Lire `maximumExtendedDynamicRangeColorComponentValue` de l'écran à chaque image. Elle peut valoir 1,0 même sur un écran qui supporte l'EDR.
- Au-dessus de la valeur maximale courante, le système **tronque**. S'inscrire à la notification de changement des paramètres d'écran ; le contenu peut passer à un autre écran.
- Mise en œuvre : couche Metal avec `wantsExtendedDynamicRangeContent = true`, format `RGBA16Float`, espace de couleur linéaire étendu.
- Apple conseille de faire sa propre tonalité pour le comportement exact : « quand les utilisateurs augmentent la luminosité, ils attendent que les tons moyens montent et que les hautes lumières soient compressées ».
- Un tiers relève sur un Mac la paire « marge courante 1,2, marge potentielle 16,0 » à l'instant du test **source** [S31] (notes personnelles d'un développeur, anecdote).

### 3.2 Windows et le reste

- Windows : le système expose la luminance maximale de la sortie (`DXGI_OUTPUT_DESC1.MaxLuminance`) et le niveau de blanc SDR réglé par le curseur de luminosité du contenu SDR. Des projets ouverts les lisent **source** [S36] (code et documents de projets tiers ; page d'aide de Microsoft sur le curseur). Aucune documentation de Microsoft sur l'API n'a été relue ici. **non vérifié** pour les détails.
- Vulkan, Linux, Android : **non vérifié** (budget).

### 3.3 Ce que cela change pour nos décisions

1. **DEC-294 (6)** demande de lire la crête de l'écran et un blanc du papier réglable. Sur Mac, le blanc du papier est celui du système (la luminosité d'interface), et la crête est un **rapport**, pas des nits. Le réglage du moteur ne peut y être qu'un gain relatif en plus. **inférence**. Le design doit donc décrire la crête de deux manières : en nits (Windows) et en marge relative (Mac).
2. **Table ou courbe ?** La borne haute varie de façon continue (luminosité, lumière ambiante, système) [S31]. Unreal met la transformation de sortie **dans la table 3D** (`001 §4.9`) : chaque changement de crête force un recalcul. **inférence** : séparer une table d'**étalonnage créatif** stable (recalculée seulement quand un réglage change) et une **courbe analytique de sortie** dont la crête est un paramètre d'uniforme, sans recalcul. Cela s'accorde avec DEC-163 (table neutre plus courbes).
3. Gain contre Unreal : une crête **vraie** de l'écran à chaque image, contre deux crêtes figées (`CL-14`). **inférence**.

### 3.4 Un papier de 2025 sur la perception du HDR

« What is HDR? Perceptual Impact of Luminance and Contrast in Immersive Displays » (SIGGRAPH 2025, NYU) : étude perceptuelle ; le code est publié **source** [S41] (titre, page du dépôt). Contenu **non lu**. À lire avant de fixer les valeurs par défaut de crête et de contraste.

## 4. Courbe de tonalité : l'exemple de Gran Turismo 7

**Ce que c'est.** Une courbe de tonalité compresse la plage de luminance de la scène vers celle de l'écran.

Polyphony Digital a présenté au SIGGRAPH 2025 « Driving Toward Reality : Physically Based Tone Mapping and Perceptual Fidelity in Gran Turismo 7 » (cours Physically Based Shading) **source** [S32]. Les diapositives sont publiées sur le site du studio. Le PDF n'a pas pu être lu par mon outil. Les points suivants viennent de l'article de presse de GTPlanet (2025-09-02) et d'un extrait des diapositives, vus par recherche.

- L'opérateur travaille sur le **volume de couleur** (luminosité et couleur ensemble), non canal par canal. Il mélange une version par canal (qui peut déplacer la teinte, comme une caméra) et une version calculée dans un **espace de couleur uniforme** qui garde la teinte. Cela vise à éviter la « torsion de teinte » de GT Sport (des feux rouges qui virent à l'orange) **source** [S32] (GTPlanet).
- Un extrait des diapositives dit : le réglage de la **luminance maximale** permet à la même courbe de traiter le SDR et le HDR, en se remodelant selon la crête **source** [S32] (extrait de recherche).
- Le code d'exemple est publié sous **licence MIT** selon GTPlanet **source** [S32] ; **non vérifié** à la source (diapositives non lues).
- L'adaptation de l'exposition suit les **deux échelles de temps** de l'œil : courte (quelques secondes : pupille, circuits neuronaux) et longue (dizaines de minutes : récepteurs). Le jeu **n'expose pas toujours « parfaitement »** : un jour de soleil reste lumineux **source** [S32] (GTPlanet).
- La mesure de lumière utilise aussi les données du ciel et des sondes de lumière, pas seulement la vue du joueur, pour la stabilité **source** [S32] (GTPlanet).

**Lien avec DEC-163.** La décision veut deux courbes prêtes, dont une adaptée à la crête. Cette courbe est un candidat naturel (nous l'écrivons à nous, d'après l'idée publiée ; le code sous MIT reste admissible si la licence est confirmée). **inférence**.

**Les autres courbes.** `032` §4.10 les compare. Une estimation de développeur sur une implémentation Rust d'ACES 2.0 dit qu'elle coûterait « 3 à 5 fois » celle d'AgX **source** [S43] (estimation, non mesurée). Ce coût **ne compte pas** quand la courbe est cuite dans une table 3D, comme le fait Unreal. **inférence**.

## 5. Exposition sans lecture processeur

**Le problème.** L'éclairage de l'image N doit être multiplié par une exposition connue **avant** son calcul, pour garder les demi-flottants dans leur plage (pré-exposition). Unreal la lit au processeur avec du retard (`IMG-F12`). DEC-294 (5) demande une exposition connue sur la carte, sans relecture en retard, avec un banc de saut de lumière.

**Ce que disent les sources.**
- Unity applique la pré-exposition dans le calcul d'éclairage depuis la 2019.1 ; l'exposition n'est plus appliquée en fin de chaîne **source** [S39] (billet d'Unity). Comment Unity obtient la valeur : **non lu**.
- Des projets ouverts mesurent la luminance sur le GPU, sans lecture au processeur, et appliquent l'exposition dans un passage GPU suivant **source** [S39] (extraits de recherche, projets de petite taille ; **source faible**).
- GT7 prédit la lumière de l'environnement à partir du ciel et des sondes [S32].

**Conception proposée (inférence).**
1. Garder l'exposition dans un **tampon GPU**. Les shaders d'éclairage de l'image N lisent la valeur de l'image N−1 **directement**, sans copie vers le processeur. La tonalité divise par la même valeur et multiplie par l'exposition de l'image N, comme Unreal le fait pour l'image finale.
2. Le retard se réduit à **une image** sur la marge de plage des demi-flottants ; l'image affichée n'a pas de retard (même propriété qu'Unreal, `001 §4.9`).
3. Une **valeur a priori** tirée du ciel, du soleil et des sondes (idée de GT7) peut précéder l'histogramme. Elle réduit encore la marge perdue lors d'un saut de lumière.
4. Banc `B-oci-4` : saut de lumière (tunnel) ; mesurer images trop claires, pompage et marge de plage.

**Brevet à éviter.** **US 11,308,684 B2** (NVIDIA, accordé le 2022-04-19, expiration estimée 2040-08-17 ; une suite, US 19/011,060, déposée le 2025-01-06). Revendication 1 lue en entier : tirer des rayons depuis la caméra, déterminer des sujets, placer des **posemètres virtuels** aux positions des sujets, échantillonner la lumière incidente par des rayons tracés depuis eux, en tirer une valeur d'exposition, rendre l'image avec cette valeur **source** [P4]. Notre histogramme et nos sondes ne font pas cela. **inférence**. À garder à l'esprit si une mesure par rayons était un jour ajoutée.

**Exposition locale.** Unreal : couche de base et de détail, grille bilatérale [S34]. Aucun état de l'art récent lu. **non vérifié**. DEC-163 ne la nomme pas. À décider au banc (`B-oci-10`).

## 6. Bloom

`032` §4.8 retient le bloom pyramidal de Jimenez (CoD : Advanced Warfare, SIGGRAPH 2014 [S33]) : pyramide de filtres, pas de seuil, pondération 1/(1 + luma) à la première réduction pour supprimer les points brillants isolés. Les extraits de recherche confirment le filtre de 13 prises par réduction et la pondération de Karis sur la première réduction seulement **source** [S33].

**Ce que j'ajoute.**
- **Énergie.** Les teintes des six gaussiennes d'Unreal totalisent 0,7881 et l'intensité vaut 0,675 × l'intensité gaussienne (`001 §4.9`). L'énergie n'est conservée que sans seuil. Pour nous : poids **normalisés** à somme 1, un réglage d'intensité unique. **inférence**.
- **Noyau physique.** Les halos autour des lumières viennent de la diffraction et de la diffusion dans l'œil et l'objectif. Spencer et coll. (SIGGRAPH 1995) décrivent la fonction d'étalement (PSF) et l'appliquent par convolution **source** [S40] (résumé). **inférence** : une PSF approchée par somme de gaussiennes est la forme temps réel. Aucun papier de 2024 à 2026 sur un bloom physique temps réel n'a été trouvé. **non vérifié**.
- **Départ à demi-résolution.** Unreal part d'une copie à 25 à 100 % de l'écran (`001 §4.9`) ; la pyramide de `032` part de la moitié. Moins de bande passante, à mesurer (`B-oci-10`). **inférence**.

## 7. Bruit de lissage

Le grain triangulaire d'Unreal est toujours ajouté (`001 §4.9`). Deux options pour casser les bandes :
- **Textures de bruit bleu en CC0**, publiées par Christoph Peters : « placées dans le domaine public par licence CC0 » **source** [S35] (page lue par extrait). CC0 est dans la liste blanche de `deny.toml`.
- **Masques de bruit bleu spatio-temporels** (Wolfe et coll., EGSR 2022) : ils tiennent le bruit bleu aussi dans le temps **source** [S35]. La licence de leurs textures : **non vérifiée**.

Le bruit se pose **après** l'agrandisseur et jamais dans l'historique (`032` §4.11). Un format 10 bits en sortie HDR réduit les bandes. **inférence**.

## 8. Tableau : comment battre Unreal

| # | Technique | Gain attendu | Source | Marque |
|---|-----------|--------------|--------|--------|
| I1 | Crête de l'écran lue à chaque image (marge relative sur Mac, nits sur Windows) + courbe analytique à crête paramétrée | image juste sur tout écran ; aucun recalcul de table ; Unreal : deux crêtes figées | [S31], [S36], `001` | **source** (API) ; **inférence** (conception) |
| I2 | Opérateur à volume de couleur (idée GT7), crête en paramètre | pas de torsion de teinte ; même courbe SDR et HDR | [S32] | **source** (idée) ; licence MIT **non vérifiée** |
| I3 | Adaptation à deux échelles de temps, mesure a priori par ciel et sondes | moins de pompage ; marge de plage mieux tenue | [S32] | **source** (GTPlanet) ; **inférence** |
| I4 | Exposition dans un tampon GPU lu par l'éclairage, sans copie processeur | plus de copies en attente (jusqu'à 4 chez Unreal) ; retard réduit à une image sur la marge | `001 §4.9`, [S39] | **inférence** ; banc `B-oci-4` |
| I5 | Bloom pyramidal sans seuil, poids normalisés, départ à demi-résolution | bande passante réduite ; énergie conservée | `032` §4.8, [S33] | **inférence** ; banc `B-oci-10` |
| I6 | Bruit bleu CC0 après l'agrandisseur | pas de bandes, pas de bruit dans l'historique | [S35], `032` | **source** (licence) ; **inférence** |

## 9. À la mode, mais ne convient pas

- **RTX HDR** (NVIDIA, 2026) : un réseau convertit des images SDR de jeux en HDR sur écran HDR **source** [S42] (extrait de l'article de Patney). C'est un traitement après coup d'un fabricant, pas une chaîne HDR de bout en bout. Nous rendons en HDR dès le départ. **inférence**.
- **DLSS 5** : voir `032-…/006-…` §2.4.
- **Capture d'image HDR en fichier (EXR)** : la licence reste à lire, comme le note `P2-…/010-carte-graphique/036-gpu-ecarts-risques-questions-ouvertes.md`. Non cherché ici. **non vérifié**.
