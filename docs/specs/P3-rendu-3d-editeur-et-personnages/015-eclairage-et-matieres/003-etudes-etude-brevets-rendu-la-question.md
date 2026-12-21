# Étude — brevets et rendu : images générées, ombres, peau, transparence, lumières par tuile, GPU — partie 1/2
Index : [etude-brevets-rendu.md](002-etudes-etude-brevets-rendu.md)

## 1. La question

Le mainteneur a dit, sur ReSTIR : « il suffit de lire le brevet s'il existe sinon trouver une
solution qui fait mieux » (2026-11-18). L'étude `docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md` l'a fait pour la
lumière (DEC-146, DEC-149). Quatre études plus récentes n'ont pas lu les brevets :
`etude-gpu-shaders.md` (§2.13 : « budget de recherche web épuisé »),
`etude-affichage-latence.md` (§2 : « brevets : non vérifié »), `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md`
(§2.6 : un seul brevet trouvé, lu par un résumé ; OIT « non cherchés ») et `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md`
(§2.1 : « aucun texte trouvé », §11 : « aucun examen »).

Cette étude répond, sujet par sujet : quels brevets existent ; ce que dit leur revendication 1 ;
ce que nos études recommandent ; et le verdict, en quatre mots :

- **libre** : antériorité publique, brevet expiré, ou revendication qui ne nous touche pas ;
- **à contourner** : on dit comment faire mieux sans entrer dans la revendication ;
- **à écarter** : on ne l'écrit pas ;
- **non tranché** : la recherche n'a pas pu aboutir (voir § 2). Je ne dis pas « libre » faute de
  preuve ; c'est un état d'attente, pas une réponse.

**Réponse courte.**

1. **Images générées.** Des brevets accordés et actifs couvrent la génération d'images par
   vecteurs de mouvement : NVIDIA (US 12,568,184, jusqu'à 2040), Meta (US 11,783,533, jusqu'à
   2042, mais sa revendication 1 vise un appareil porté sur soi), Valve (US 10,733,783, jusqu'à
   2038, vecteurs d'un encodeur vidéo). La reprojection de **rotation** seule n'est pas touchée
   par le brevet fondateur de Microsoft (US 9,514,571, revendication 1 liée à un afficheur
   spécial). Verdict : rotation seule **libre** ; interpolation et extrapolation **à contourner** ;
   décalage de position avec remplissage **non tranché**.
2. **Peau.** Le brevet de Burley (US 9,659,404) est **plus large** que ce que disait l'étude
   des matières : la revendication 1 ne parle pas de la fonction inverse, elle parle de tout
   profil « normalisé » (voir § 5). Pire : un brevet NVIDIA **encore actif jusqu'à fin 2030
   environ** (US 8,064,726) couvre l'approximation d'une convolution par une somme de gaussiennes
   pour le rendu — la base de la diffusion « gaussienne » et peut-être séparable. **Nouveau
   risque** pour la recommandation « diffusion séparable à nous ».
3. **Transparence, tirage de lumières par tuile, cartes d'ombre, GPU :** je n'ai trouvé aucun
   brevet accordé qui bloque la technique recommandée, **mais mes recherches se sont arrêtées
   avant la fin** (§ 2). Plusieurs verdicts sont « non tranché ».

## 2. Comment j'ai cherché, et ses limites (à lire avant les verdicts)

- Recherches sur le sujet technique seul (« frame interpolation », « shadow map », « order
  independent transparency »…). Aucune requête ne contenait le nom du mainteneur, du projet ni
  du dépôt.
- **Le budget de recherche web de la session est partagé entre agents (200 recherches) et s'est
  vidé après une vingtaine de mes recherches ; il s'est rouvert par à-coups, puis s'est refermé.**
  J'ai donc fait environ 25 recherches au lieu des 150 prévues. Ce qui n'a pas été cherché est dit
  « non tranché ».
- **Google Patents** (pages de brevets) répond « 503 » à toute lecture directe : aucune page
  de ce site n'a pu être lue. Justia et FreePatentsOnline répondent « 403 ». Espacenet n'a pas
  été essayé (pages à script, comme dans l'étude précédente).
- **Ce qui a marché :** le téléchargement du scan du bureau américain des brevets par numéro
  (adresse `image-ppubs.uspto.gov/…/downloadPdf/<numéro>`), que j'ai lu comme **images** page par
  page. J'ai ainsi lu **de mes yeux** la première page (dates, titulaire, ajustement de durée) et
  la **revendication 1** de six brevets (tableau § 3.1, § 5). Pour tous les autres numéros cités,
  je ne donne que ce qu'un résumé de moteur de recherche disait : **non vérifié**.
- Les brevets sont **territoriaux** : je n'ai lu que des brevets américains. Les familles
  européennes, japonaises, chinoises, coréennes ne sont pas lues.
- Une demande de brevet reste secrète jusqu'à 18 mois : des demandes récentes peuvent être
  invisibles (**inférence**, règle générale).
- Je n'ai lu **que la revendication 1** (et parfois ses dépendantes visibles sur la même page).
  Les autres revendications indépendantes peuvent être plus larges.

## 3. Sujet 1 — images interpolées, extrapolées, reprojection tardive

### 3.1 Ce que nos études recommandent

`etude-affichage-latence.md` (§ 2, R5) : la **rotation seule** avec une marge de bord est la
partie sûre ; **pas** de décalage de position avec remplissage « avant lecture des brevets » ;
DEC-155 : la génération d'images ne compte jamais pour C-10 (120 images rendues) ; DEC-158 :
reprojection de rotation tardive écrite en P2, éteinte, « brevets lus d'abord ».

### 3.2 Les brevets lus

Dates : « dépôt » = dépôt non provisoire ; « exp. » = mon calcul.

| Brevet | Titulaire | Dépôt (priorité) | Ajust. | Exp. (calcul) | Statut vu | Lu |
|--------|-----------|------------------|--------|---------------|-----------|----|
| **US 12,568,184 B2** « Techniques to generate interpolated video frames » | NVIDIA (Reda, Sapra, Pottorff, Liu, Tao, Catanzaro) | 2020-07-30 ; accordé 2026-03-03 | 0 j | **2040-07-30** | accordé | première page et revendications 1 à 10 **source** |
| **US 11,783,533 B2** « Frame extrapolation with application generated motion vector and depth » | Meta Platforms Technologies | 2022-02-01 (provisoire 2021-10-11) ; accordé 2023-10-10 | 0 j | **2042-02-01** | accordé | première page et revendications 1 à 18 **source** |
| **US 10,733,783 B2** « Motion smoothing for re-projected frames » | Valve | 2018-10-09 ; accordé 2020-08-04 | 7 j | **2038-10-16** | accordé | première page et revendications 9 à 15 **source** ; revendication 1 **non lue** |
| **US 9,514,571 B2** « Late stage reprojection » | Microsoft | 2013-07-25 ; accordé 2016-12-06 | 147 j | **2033-12-19** | accordé | première page et revendication 1 **source** |

Autres brevets vus **par résumé seulement** (**non vérifié** : revendications, statut et
expiration non lus) :

- NVIDIA US 10,776,688 (« Multi-frame video interpolation using optical flow », accordé 2020 ;
  deux réseaux de neurones, flux optique puis cartes de visibilité) ; US 12,574,521 (« Generating
  motion information of video frames », estime les vecteurs « vers l'avant » à partir de la
  profondeur) ; US 12,670,543 et US 12,614,245 (interfaces de programmation signalant la prise en
  charge de l'interpolation) ; demande US 2024/0098216 (mélange d'images). **Source** : résultats
  de recherche, 2026-11-18.
- Meta/Facebook Technologies US 10,595,000 et US 10,979,690 (« Systems and methods for using depth
  information to extrapolate two-dimensional images », dépôt 2018-08-02 pour le premier) :
  vecteurs 2D + profondeur de la scène pour extrapoler une image synthétique. **Source** (résumé).
- Microsoft US 10,129,523 (« Depth-aware reprojection »), US 10,114,454 (« Velocity and depth aware
  reprojection »), US 10,410,349 (reprojection par couches), US 11,954,786 (reprojection pour
  afficheurs à haute cadence de champs), US 10,237,531 (« Discontinuity-aware reprojection »).
  **Source** (résumés). Le premier décrit une correction de translation avec un processus itératif
  sur une carte de profondeur floutée.
- Qualcomm US 11,455,705 (« Asynchronous space warp for remotely rendered VR », rendu à distance :
  vecteurs de mouvement extrapolés et sous-échantillonnés avant envoi). **Source** (résumé).
- Arm GB2700937A (« Efficient interpolation of color frames », vecteurs à basse résolution et
  réseau qui prédit des paramètres de mélange, pour les téléphones). **Source** (résumé).
- **AMD, Intel, Sony :** une recherche sur le moteur d'AMD n'a trouvé **aucun brevet** (seulement la
  documentation de FSR 3) ; une sur Intel n'a trouvé que des articles (ExtraSS, GFFE) ; la
  recherche sur Sony **n'a pas pu être faite** (budget). **Non vérifié**, ce n'est pas une preuve
  d'absence.

### 3.3 Ce que disent les revendications 1, en mots simples

**NVIDIA US 12,568,184 (interpolation).** Un processeur : prend des pixels d'une première image ;
prend des pixels d'une seconde image **guidé par des vecteurs de mouvement qui pointent « vers
l'avant » de la première vers la seconde** ; les deux images ont été prises à des moments
différents ; calcule des **poids** à appliquer aux deux lots de pixels : il crée **un masque
d'occlusion et un masque de dés-occlusion** ; **pour les pixels hors masques, les poids dépendent
des durées** entre l'image intermédiaire et chacune des deux images ; **pour les pixels dans un
masque, les poids sont pris dans un jeu de valeurs prédéterminées** (la revendication 7 dit : « un
et zéro »). Il produit l'image intermédiaire en appliquant ces poids. **Source** (scan lu). La
revendication 2 ajoute les vecteurs « vers l'arrière » ; la 6, la profondeur ; la 9, un
mouvement de sommet projeté. L'article de 2010 de Andreev, « Real-time Frame Rate Up-conversion
for Video Games » (SIGGRAPH 2010), est cité dans le brevet : c'est une antériorité que
l'examinateur a vue. **Source** (liste de références du scan).

**Meta US 11,783,533 (extrapolation).** Un procédé, par **un système lié à un appareil porté sur
soi** : recevoir une image, des vecteurs de mouvement et une carte de profondeur d'une image d'un
flux produit par une application ; traiter vecteurs et profondeur pour **agrandir les régions
d'avant-plan** ; calculer la **position 3D actuelle** d'un objet par la profondeur ; calculer sa
**position 3D passée** par les vecteurs et la profondeur ; estimer sa **position 3D future** (la
revendication 7 : en supposant une vitesse constante) ; produire l'image extrapolée en
**reprojetant l'objet vers le point de vue futur**. **Source** (scan lu). Les revendications 10 et
18 reprennent la même séquence pour un système lié à un appareil porté sur soi.

**Valve US 10,733,783 (lissage de mouvement).** Résumé et revendications dépendantes lus : deux
images déjà rendues passent au GPU ; **l'encodeur vidéo du GPU** produit un tableau de vecteurs de
mouvement à partir de leurs données de luminance (revendications 13 et 15) ; ce tableau modifie les
pixels d'une image **reprojetée** pour un casque (« HMD »). **Source** (scan : résumé,
revendications 9 à 15). La revendication 1 n'a pas été lue : **non vérifié**.

**Microsoft US 9,514,571 (reprojection tardive).** Un appareil mobile avec des processeurs qui
produisent une image rendue pour une première pose prédite, calculent une seconde pose prédite
(au moment où l'image mise à jour s'affiche), la différence de pose, et l'image mise à jour ; **et
un afficheur dont la matrice de pixels range l'image mise à jour et la décale grâce à des
interconnexions entre pixels voisins** (« shift pixel values within the pixel array »). **Source**
(scan lu, revendication 1 ; la revendication 8, du procédé, exige la même chose). Les revendications
dépendantes parlent d'homographie (4 à 6), d'un plan de stabilisation (3) et d'un casque (7).

### 3.4 Antériorité publique

- **Azuma et Bishop, 1994**, « Improving static and dynamic registration in an optical see-through
  HMD » (SIGGRAPH 1994), est cité sur la première page du brevet Microsoft : le principe de
  corriger une image rendue avec une pose plus récente est publié depuis plus de trente ans.
  **Source** (références du scan).
- **Carmack, février 2013**, « Latency Mitigation Strategies » (blog AltDevBlogADay), décrit la
  déformation temporelle (« time warp ») : cinq mois avant le dépôt de Microsoft (2013-07-25).
  **Source** (billet relayé par Slashdot le 2013-02-22 ; copie archivée). Un commentateur parle
  d'un article antérieur d'Abrash : **non vérifié**.
- **Andreev, 2010**, conversion de cadence pour jeux vidéo : antériorité de l'interpolation en jeu
  (**source** : citation dans le brevet NVIDIA).
- **Remplissage des trous :** Kanchana et al., « Revealing Disocclusions in Temporal View Synthesis
  through Infilling Vector Prediction » (arXiv 2110.08805, WACV 2022), ExtraNet (2021), ExtraSS
  (Intel et UC Santa Barbara, SIGGRAPH Asia 2023), GFFE (arXiv 2406.18551, 2024), PatchEX
  (arXiv 2407.17501, 2024). **Source** (résultats de recherche : titres et résumés). Aucun de ces
  articles n'est un brevet ; un article publié peut empêcher un brevet **postérieur** de couvrir ce
  qu'il décrit (**inférence**).
- **Meta ASW :** la documentation de Meta décrit une extrapolation d'image à partir des deux images
  précédentes, avec les vecteurs de l'encodeur vidéo d'un GPU NVIDIA. **Source** (blog développeurs
  de Meta, « ASW and Passthrough+ with NVIDIA Optical Flow »). Sa date de première publication
  n'est **pas vérifiée** ; si elle précède le dépôt de Valve (2018-10-09), elle pèserait sur la
  revendication de Valve (**inférence**, à faire examiner).

### 3.5 Verdict et voie de contournement

| Technique | Verdict | Pourquoi (inférence, sauf mention) |
|-----------|---------|------------------------------------|
| **Reprojection de rotation seule, avec marge de bord rendue en plus** (R5) | **Libre** | Le brevet Microsoft exige un afficheur qui décale lui-même les pixels (**source**, revendication 1) ; sa durée finit vers 2033 ; le principe est antérieur (Azuma 1994, Carmack 2013). Notre version est un passage de calcul sur le GPU, pas un afficheur spécial. Les **suites** du brevet (demande US 2016/0343172 : revendication 1 sur une homographie par portion et un afficheur transparent, **paraphrasée par un site tiers**) ne sont pas lues : **non vérifié** |
| **Interpolation entre deux images rendues** (module de génération d'images, DEC-155) | **À contourner** | La revendication 1 de US 12,568,184 demande des vecteurs « vers l'avant », un masque d'occlusion **et** un masque de dés-occlusion, des poids dépendant des durées, et des poids imposés dans les masques. Voir ci-dessous |
| **Extrapolation avec profondeur et vecteurs** (comme ExtraSS, GFFE) | **À contourner** | La revendication 1 de US 11,783,533 est limitée à un appareil porté sur soi (**source**) ; un jeu sur écran plat n'est pas dans sa lettre, mais un conseil doit lire les revendications dépendantes et les familles étrangères. Contournement ci-dessous |
| **Vecteurs de mouvement pris à l'encodeur vidéo du GPU** (méthode de Valve, d'ASW) | **À écarter** | Valve : revendications 13 et 15 liées à cet encodeur (**source**) ; en plus l'encodeur n'existe pas sur toutes les cibles (DEC-148). Nos vecteurs viennent du jeu |
| **Décalage de position avec profondeur et remplissage** (reprojection 6 degrés de liberté) | **Non tranché** | Microsoft US 10,129,523 (profondeur, carte floutée, itérations) : revendications non lues ; la technique « Frame Warp » de NVIDIA (Reflex 2) : **aucun brevet trouvé**, mais la recherche n'a pas pu continuer (**non vérifié**). Rester sur « rotation seule + marge » tant que ce n'est pas lu |
| **Génération par réseau de neurones** (NVIDIA US 10,776,688, flux optique appris) | **À écarter** | Brevet actif (résumé), technique d'un seul fabricant ; notre voie n'a pas de réseau (DEC-142) |

**Comment contourner (inférence, à faire lire).**

- *Interpolation.* Ne pas garder la forme exacte de la revendication 1 :
  1. **Pas de vecteurs « vers l'avant ».** Utiliser seulement les vecteurs « vers l'arrière »
     que le jeu produit déjà pour l'anti-crénelage temporel (de l'image courante vers la
     précédente), comme le fait la revendication dépendante 2 de NVIDIA seule — donc **ne pas
     construire** de champ vers l'avant (le brevet US 12,574,521, résumé : estimer les vecteurs
     vers l'avant par la profondeur, est un autre brevet de la même famille à lire).
  2. **Un seul indice de confiance continu par pixel**, au lieu de **deux masques** (occlusion et
     dés-occlusion) qui imposent des poids « prédéterminés » comme un et zéro.
  3. **Un poids qui ne dépend pas seulement du temps** : il vient de la confiance, de l'erreur
     de reprojection et de la distance aux bords d'objet.
  C'est une règle de conception, pas une garantie : si un seul de ces éléments reste, la
  revendication peut s'y retrouver. **Inférence.**
- *Extrapolation.* Préférer la méthode **sans vitesse constante** (une rotation de caméra seule
  est prédite avec l'entrée de l'utilisateur, pas avec les vecteurs ; le mouvement des objets est
  laissé tel quel ou mélangé) ; **ne pas agrandir les régions d'avant-plan** (étape de la
  revendication 1 de Meta) mais remplir par la marge de bord et par l'image précédente
  (GFFE, ExtraSS : articles publiés, pas de brevet trouvé, **non vérifié**).
- *Dans tous les cas :* DEC-155 reste vrai : la génération d'images est un module en plus, et les
  120 images se comptent en images rendues. Aucun brevet ne change cela.

**Pourquoi ça peut faire mieux (inférence).** Une rotation de caméra déplace tous les pixels de
la même façon : avec une marge de bord, il n'y a **aucun trou** à inventer (étude affichage, § 2).
La technique libre est aussi celle qui améliore le plus la latence perçue (prédiction d'entrée).
Les techniques à brevet cherchent surtout à « inventer » des images entières, ce que DEC-155
refuse déjà de compter.

## 4. Sujet 2 — cartes d'ombre virtuelles, ombres hybrides, débruiteurs, PCSS, SDSM, MSM

### 4.1 Ce que nos études recommandent

`docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` : cartes d'ombre virtuelles à pages avec cache (§ 2.1), cascades stables et SDSM
(§ 2.2), ombres filtrées (PCSS, variance, moments), ombres par rayons et hybrides, débruiteurs
(NRD sous licence NVIDIA : étude lue, aucune analyse de brevet).

### 4.2 Ce que j'ai trouvé

- **Cartes d'ombre virtuelles à pages et cache : aucun brevet trouvé.** Une recherche sur
  les revendications de ce sujet n'a renvoyé que des textes de recherche (mémoire de master de
  l'université technique de Prague, « Virtual Shadow Maps », 2025 ; « Resolution Matched Virtual
  Shadow Maps », CESCG 2025). **Source** (résultats de recherche). Le principe est publié depuis
  2001 (cartes d'ombre adaptatives, Fernando et al.) et 2007 (cartes à résolution adaptée, Lefohn
  et al.) d'après `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` (**source** de la date : l'étude ; je n'ai pas relu les deux
  articles).
- **Deux brevets voisins vus par résumé** : Intel US 9,024,959 (« Demand-paged textures » : réserver
  de l'espace d'adresse virtuel pour une image virtuelle et y mapper des entrées de cache — il
  parle de textures, pas d'ombres ; **non vérifié**) ; la demande Warner Bros US 2022/0262060
  (« Efficient real-time shadow rendering » : rendu avec des cartes d'ombre **mises en cache** et
  ombrage différé ; **statut non lu** : demande, accord non vérifié). **Source** (résumés).
- **PCSS, variance (VSM), moments (MSM), cascades (SDSM), débruiteurs d'ombre (SIGMA, NRD, AMD)** :
  **trois recherches prévues n'ont pas pu être faites** (budget). **Non tranché.**

**Inférence sur les dates.** Un brevet déposé sur une technique publiée avant 2006 est
expiré en 2026 (20 ans) : c'est le cas, s'il existe, pour les cartes d'ombre adaptatives (2001) et
PCSS (2005). Pour les cartes à variance (2006), à moments (2015) et SDSM (2010), un brevet éventuel
peut être encore vivant : **non vérifié**.

### 4.3 Verdict

| Technique | Verdict | Remarque |
|-----------|---------|----------|
| Cartes d'ombre virtuelles à pages + cache de pages | **Libre** (provisoire) | Aucun brevet trouvé ; principe public depuis 2001 et 2007 ; à confirmer par une recherche par numéro de classe (**non vérifié**) |
| Cache d'ombres statiques/dynamiques | **Non tranché** | Demande Warner Bros à lire (statut, revendications) |
| Cascades stables, SDSM | **Non tranché** | Rien cherché |
| PCSS, VSM, MSM | **Non tranché** ; probablement **libre** pour PCSS (2005, inférence) | Rien lu |
| Débruiteurs d'ombre (SIGMA, NRD, AMD) | **Non tranché** | NRD : licence fermée ; on écrit le nôtre d'après les articles (déjà la voie des études) |
| Ombres hybrides carte + rayon | **Non tranché** ; voisin de la famille ReSTIR si l'on garde des choix entre pixels : **rien à garder** (DEC-149) | |

**Recommandation (inférence).** Ne rien changer à `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` ; ajouter à ses « à faire
confirmer » la lecture de la demande US 2022/0262060 et une recherche sur les cartes à moments et à
variance.

## 5. Sujet 3 — diffusion sous la surface, cheveux, sheen, LTC

### 5.1 Ce que nos études recommandent

`etude-matieres-eclairage.md` (§ 2.6, point 6 de la synthèse) : « peau : diffusion séparable à
nous ; **profil de Burley évité** (brevet actif) ». Elle ajoute que le brevet « vise un shader qui
utilise l'inverse de la fonction de répartition du profil normalisé pour choisir les points
d'évaluation » et qu'une demande de 2013 expire « vers 2033 » (**inférence**).

### 5.2 Brevet de Burley, lu en entier sur sa première page et sa revendication 1

**US 9,659,404 B2**, « Normalized diffusion profile for subsurface scattering rendering », Disney
Enterprises (inventeurs Burley et Selle). Déposé **2013-03-15** (demande 13/840,814), publié 2014-09-18
(US 2014/0267274), accordé **2017-05-23**, **739 jours** d'ajustement, 23 revendications.
**Source** (scan lu : première page). **Expiration, mon calcul : 2035-03-24.** (Donc **deux ans
plus tard** que le « vers 2033 » de l'étude des matières.) Un certificat de correction (2017-09-05) ne
corrige que des symboles de la description. **Source.** Statut « actif » : vu par un moteur de
recherche (page Google), **non revérifié** à la source.

**Revendication 1, en mots simples (source, scan lu).** Un procédé, exécuté par ordinateur, pour
rendre une image avec de la diffusion sous la surface : **évaluer, pour un ou plusieurs points
d'une surface, une intégrale** d'une fonction sur la surface pour estimer le transport de lumière
vers ces points, **où la fonction contient un profil de diffusion normalisé** — un profil dont
l'**intégrale sur les rayons d'un plan, sous un éclairage uniforme, vaut un** — et **afficher une
image dont les couleurs de surface des pixels dues à la diffusion sont déterminées au moins en
partie par ces intégrales**. Les revendications 10 (support) et 19 (système) disent la même chose.

**Ce que couvrent les revendications dépendantes (source).**

- Revendication 2 : les points d'échantillonnage sont générés par **l'inverse de la fonction de
  répartition** du profil (c'est la partie que l'étude des matières avait retenue comme « le
  brevet »). Ce n'est donc **qu'une dépendante**.
- Revendication 3 et 4 : un facteur d'échelle qui compense la diffusion hors du plan.
- Revendication 5 et 6 : la **forme précise** du profil, somme de deux exponentielles divisées par
  le rayon, avec un rapport entre les deux longueurs d'environ 3.
- Revendication 7 : une intégrale par canal rouge, vert, bleu, multipliées par la couleur
  diffuse. Revendication 9 : par tracé de rayons ou par points.

**Inférence.** Lue de façon large, la revendication 1 décrit **tout** rendu de diffusion qui
utilise un profil de diffusion dont l'énergie totale est normalisée à un (ce que fait tout profil qui
conserve l'énergie), pas seulement la méthode de Burley. Jusqu'où elle tient devant l'état de la
technique (la liste de références du brevet cite des articles de 1995 à 2005, dont Jensen et
Buhler 2002) est une question pour un tribunal ou un conseil : **je ne peux pas la trancher**.

### 5.3 Second brevet, plus ancien et plus vaste, jamais cité dans nos études

**US 8,064,726 B1**, « Apparatus and method for approximating a convolution function utilizing a
sum of Gaussian functions », NVIDIA (inventeurs d'Eon et Luebke). Provisoire 2007-03-08 ; déposé
**2007-12-17** ; accordé 2011-11-22 ; **1008 jours** d'ajustement. **Expiration, mon calcul :
2030-09-20.** **Source** (scan lu : première page).

**Revendication 1 (source, scan lu), mot pour mot en essence :** un procédé qui comprend :
**calculer les résultats de plusieurs fonctions gaussiennes ; les additionner ; produire une
approximation d'une fonction de convolution à partir de la somme ; et rendre une image en utilisant
l'approximation.** La revendication 2 précise : la fonction de convolution est un profil de
diffusion ; la 3 : un dipôle ou un multipôle ; la 17 : la peau. La revendication 19 (système) dit :
un processeur pour rendre une image avec une approximation d'une fonction de convolution fondée
sur une somme de gaussiennes.

**Inférence.** La revendication 1 est **très large** : elle pourrait se lire sur toute diffusion
construite comme somme de gaussiennes (y compris le flou « à plusieurs rayons » de la peau en espace
écran, et peut-être d'autres effets comme certains flous de profondeur de champ ou d'éclat). Elle a
**quatre ans à vivre** (2030-09) : si le moteur sort avant, elle compte. C'est le **brevet de la
méthode de GPU Gems 3 (2007)** : l'article est de la même époque et des mêmes auteurs (**source** :
dates et inventeurs du scan ; l'article lui-même n'a pas été relu ici). Un troisième brevet du même
couple d'inventeurs, **US 8,538,183 B1** (déposé 2007-12-17, 1326 jours d'ajustement, **expiration,
mon calcul : 2031-08-04**), traite de la **mesure** d'un profil de diffusion par photographie de la
lumière autour d'un bord éclairé : sa revendication n'a pas été lue (**non vérifié**), mais son
résumé parle de mesure, pas de rendu en temps réel (**source** : première page du scan).

### 5.4 Ce que cela change pour la peau

| Méthode | Verdict | Pourquoi |
|---------|---------|----------|
| Profil de Burley (deux exponentielles, échantillonnage par inverse de répartition) | **À écarter** jusqu'en 2035 | Revendications 2, 5 et 6 le décrivent ; la 1 est large (**source**) |
| Somme de gaussiennes (GPU Gems 3, d'Eon et Luebke 2007) | **À écarter** jusqu'en 2030 | Revendication 1 de US 8,064,726 (**source**) ; l'article est une antériorité pour les revendications **postérieures**, pas pour son propre brevet |
| **Diffusion séparable de Jimenez** (EGSR 2015 ; rapport technique de Activision) | **À contourner**, **avis requis** | Elle utilise des noyaux normalisés (**inférence** à partir de la présentation de l'étude des matières) ; son noyau est ajusté à un profil, pas toujours construit comme somme de gaussiennes : **non vérifié** ; aucun brevet de Jimenez ni d'Activision trouvé par ma recherche (**non vérifié**, une recherche) |
| **Peau préintégrée par la courbure** (Penner, SIGGRAPH 2011 ; table dans une texture) | **Non tranché**, probablement **libre** | Aucun brevet cherché ; l'idée ne calcule pas d'intégrale de profil à l'exécution (**inférence**) |
| **Tracé de volume, marche aléatoire** (méthodes de production) | **Non tranché** | Rien cherché ; coûteux en temps réel (étude des matières) |

**Voie de contournement (inférence, sous réserve d'un conseil).**

1. **Un noyau séparable à nous, tabulé**, ajusté **directement** sur des profils mesurés (par
   moindres carrés, sur deux ou trois paramètres) et stocké comme **table de poids**, jamais construit
   comme une somme de gaussiennes ni comme la forme à deux exponentielles de Burley. Cela évite la
   lettre de la revendication 1 de US 8,064,726 et des revendications 2, 5, 6 de US 9,659,404.
2. **Pas d'échantillonnage par inverse de répartition** : positions fixes (un noyau par pixel et
   par rayon), comme dans les méthodes séparables.
3. **Rester près de la revendication 1 de Burley est probable** (un profil à énergie un) : le
   contournement n'est donc **pas sûr** ; c'est une **question ouverte pour le conseil**
   (question 1 du § 9). Jusqu'à l'avis, le moteur peut livrer en réglage « éteint » le module de
   peau et publier le reste (peau préintégrée, translucidité d'épaisseur simple).
4. **Attendre l'expiration** est une vraie option pour la gaussienne (2030-09, soit ≈ 3,8 ans),
   pas pour Burley (2035-03).

**Pourquoi ça peut faire mieux (inférence).** Un noyau tabulé ajusté sur mesures rend la forme du
profil exacte (pas contrainte à deux exponentielles) et coûte deux passes de convolution en une
dimension (7 échantillons par pixel, 0,5 ms sur AMD HD 7970 à 1080p d'après la page de Jimenez,
**source** citée par l'étude des matières), moins que les 21 à 55 échantillons de la version de
Burley (Golubev, Unity HDRP, **source** : étude des matières).

### 5.5 Cheveux, sheen, LTC

- **Cheveux** (Marschner et al., SIGGRAPH 2003 ; d'Eon et al., EGSR 2011 ; Chiang, Bitterli, Tappan,
  Burley, EGSR 2016, Disney) : **aucune recherche de brevet n'a pu être faite** (budget).
  Les trois articles sont publics et vieux de dix à vingt ans ; le dernier est de Disney et de Burley
  (le même titulaire que le brevet de la peau). **Non tranché.**
- **Sheen par LTC** (Zeltner, Burley, Chiang, SIGGRAPH 2022) et **LTC** (Heitz et al., SIGGRAPH 2016) :
  **non cherchés.** Les deux articles sont publiés ; l'article de 2022 a deux auteurs de Disney :
  **non tranché**. La publication d'un article ne dit rien d'un brevet déposé à côté (cas de
  Burley : l'article de 2015 et le brevet de 2013 coexistent ; **source** : le brevet est antérieur
  d'au moins deux ans à la présentation de 2015).
- **Recommandation (inférence).** Garder l'ordre de l'étude des matières, mais traiter « cheveux
  de Disney » et « sheen par LTC » comme **à faire lire avant d'écrire**. Un modèle à nous
  (réflexion simple + diffusion locale, étude des matières) n'en dépend pas.

## 6. Sujet 4 — transparence sans ordre : WBOIT, MBOIT, AVBOIT, adaptive transparency

### 6.1 Ce que nos études recommandent

`etude-matieres-eclairage.md` (§ 2.9, ligne 455–464) : transparence sans ordre, AVBOIT comme tête
d'étude, MBOIT et WBOIT en repli ; mémoire en 4K de 4 Mo (MBOIT), 6 Mo (WBOIT), **66,3 Mo**
(AVBOIT) ; « brevets pour AVBOIT, WBOIT, MBOIT : non cherchés ».

### 6.2 Ce que j'ai trouvé

- **AVBOIT** (Drobot, Brendel, Jordan, Activision ; « Advances in Real-Time Rendering », SIGGRAPH
  2025 ; page de recherche d'Activision datée 2026). **Aucun brevet trouvé** par la recherche
  (résultats : diapositives, page de recherche, documentation de l'app de référence). **Source** (résultats de
  recherche) ; **non vérifié** au sens fort : c'est l'absence dans une recherche.
- **WBOIT** (McGuire et Bavoil, JCGT 2013), **MBOIT** (Münstermann et al., 2018) et l'**adaptive
  transparency** d'Intel (Salvi, Montgomery, Lefohn, HPG 2011) : **aucun brevet accordé trouvé** ;
  la recherche n'a trouvé que les articles. **Source** (résultats) ; dates **non revérifiées** à
  la source, sauf HPG 2011 (nom du fichier d'Intel).
- Brevets d'**autres** techniques de transparence, vus et lus :
  - **US 8,633,948 B2** (Sunfish Studio, inventeur Hayes) : « Single-pass and order-independent
    transparency in computer graphics using constant memory ». PCT déposé **2008-04-16**, accordé
    2014-01-21, **930 jours** d'ajustement ; **expiration, mon calcul : 2030-11-02**. Résumé : un
    **motif de pointillés** (« stipple ») choisi dans un jeu de motifs uniques, par pixel ou sous-pixel,
    selon l'opacité. **Source** (scan lu : première page). Ce n'est **pas** WBOIT, MBOIT ni AVBOIT :
    il ne les touche pas (**inférence**) ; il touche un « OIT par transparence en trame » (« screen
    door », dither stochastique), que nous n'utilisons pas pour les surfaces (étude des matières).
  - **US 6,989,840 B1** (« Order-independent transparency rendering system and method ») :
    accord vers 2006 (numéro), **dépôt non lu**. Un brevet de ce numéro a, d'après le calendrier
    des numéros, presque certainement expiré (**inférence** ; **non vérifié**). Résumé : collecter les
    informations de couleur et de transparence de plusieurs couches de profondeur, les ranger, et
    les mélanger dans un ordre prédéterminé (c'est le « pelage de couches », qu'on ne choisit pas).
  - **EP 2662837 A3** (« Real-time order-independent transparent rendering ») : brevet européen qui
    cite Salvi ; titulaire et revendications **non lus**.
- Un fil de discussion de la communauté de three.js (2025-11-12), sur AVBOIT, ne mentionne aucun
  brevet ni licence (**source** : la page) ; il note que la version à verrou tournant marche « sur AMD
  et NVIDIA, pas sur Apple Silicon » (**source**, un seul message) : ce n'est pas un sujet de
  brevet mais de portabilité, déjà au plan (plan B de l'étude).

### 6.3 Verdict

| Technique | Verdict | Remarque |
|-----------|---------|----------|
| **WBOIT** | **Libre** (provisoire) | Aucun brevet trouvé ; publiée 2013 ; implémentation triviale |
| **MBOIT** | **Libre** (provisoire) | Aucun brevet trouvé ; publiée 2018 |
| **AVBOIT** | **Libre** (provisoire) | Aucun brevet trouvé ; présentation publique 2025 ; l'app de référence en documente une version, ce qui ne dit rien d'un brevet |
| **Adaptive transparency** (Intel 2011) | **Non tranché**, probablement libre | Article de 2011 ; brevet éventuel d'Intel non cherché ; 2011 + 20 ans = 2031 au plus tard (**inférence**) |
| Transparence en trame par pointillés (US 8,633,948) | **À écarter** jusqu'en 2030 | Ce n'est pas notre voie ; on ne l'écrit pas |

**Pourquoi c'est probablement sûr (inférence).** La famille « moments / poids » a été publiée par
des chercheurs en revues ouvertes ; la présentation de 2025 est la plus récente et ne cite aucun
brevet dans ma recherche. Un brevet **déposé après** la publication de l'article ne peut pas
couvrir ce que l'article enseigne.

## 7. Sujet 5 — tirage de lumières par tuile avec réservoirs (HypeHype et apparentés)

### 7.1 Ce que nos études disent

`etude-matieres-eclairage.md` (§ 2.4) : HypeHype (SIGGRAPH 2025) tire par tuile de 128×128
pixels 16 lumières, rééchantillonnées en 1 à 4 par petite tuile ; coûts publiés sur Adreno 610 :
+0,66 ms, sur Adreno 830 et RTX 4070 portable : +0,35 ms ; elle note : « réservoirs par case : voisin
des brevets ». Elle retient l'idée d'un tirage par tuile **sans réservoir conservé** (DEC-149).

### 7.2 Ce que j'ai trouvé

- **La méthode de HypeHype** : d'après un article de leur blog et la présentation, **16 lumières par
  grande tuile sont choisies par échantillonnage à réservoir pondéré**, puis des échantillons
  **entrelacés** entre tuiles voisines suivent une distribution gaussienne–Poisson pour réduire le
  quadrillage. **Source** (résultats de recherche : page « devlog local lights » de HypeHype et notes
  « stb lighting » de SIGGRAPH 2025). La présentation est la **source** de la méthode ; **aucun
  brevet de HypeHype trouvé** (**non vérifié**).
- **Une antériorité de fond :** « Stochastic Light Culling » (Tokuyoshi et Harada, JCGT, volume 5
  numéro 1, 2016) : tirage aléatoire par roulette russe pour décider des rayons d'influence des
  lumières, intégré à Forward+ et au clustered. **Source** (page de JCGT dans les résultats ;
  la date vient du numéro de volume de l'adresse, **non revérifiée**). Aussi : les arbres de lumières
  (Conty et Kulla 2018 ; Moreau, Pharr, Clarberg, HPG 2019 : **source**, étude des matières).
- **Les brevets NVIDIA voisins** (étude des brevets de la lumière, § 3.1) : US 11,663,773 (un
  sous-ensemble de lumières par tuile tenant dans le cache ; **source**, étude précédente) ; US
  12,299,801 (un premier lot tiré par **cellule**, un second dans ce lot par pixel). **Nouveau** :
  **US 12,039,633 B2**, « Light-resampling with surface similarity test », NVIDIA (inventeur
  Panteleev), déposé **2021-03-17** (provisoire 2020-10-05), accordé 2024-07-16, **90 jours**
  d'ajustement ; **expiration, mon calcul : 2041-06-15**. Résumé (**source**, scan lu : première
  page) : produire un enregistrement de lumières, le fusionner avec un second enregistrement
  choisi selon la **similarité des surfaces** associées, et dessiner un pixel de l'image suivante avec
  l'enregistrement fusionné. La revendication 1 n'a pas été lue ; la page de titre montre des
  « réservoirs » dans la figure : c'est la famille ReSTIR (DEC-149).
  Un autre brevet, **US 9,305,324** (NVIDIA ; « tiled deferred shading », vu par titre dans les
  résultats) : état, date et revendications **non lus**.

### 7.3 Verdict

| Technique | Verdict | Pourquoi |
|-----------|---------|----------|
| Listes de lumières par tuile ou par grappe **sans tirage** (déterministes, classiques) | **Libre** | Technique ancienne ; Olsson 2012 (**source**, étude des matières) |
| **Arbre de lumières** + un tirage par pixel, sans réutilisation | **Libre** (provisoire) | Articles de 2018 et 2019 (**source**) ; déjà la voie de DEC-149 |
| **Tirage par tuile avec un réservoir par grande tuile, puis rééchantillonnage en petites tuiles** (HypeHype tel que décrit) | **À contourner** | Deux étages : premier lot de 16 lumières **tiré par cellule**, second tiré **dans** ce lot : c'est la forme de US 12,299,801 (**inférence**, sous réserve de lecture des revendications) |
| Réservoirs conservés d'une image à l'autre | **À écarter** | DEC-149 |

**Voie de contournement (inférence).**

1. **Premier étage déterministe** : par tuile, **toutes** les lumières qui la touchent (listes
   de tuiles ou de grappes, avec perte définie quand la limite est atteinte, EX-4) ; ou un **arbre
   de lumières** qui choisit sans garder de lot par cellule.
2. **Second étage : un tirage par pixel** dans la liste de la tuile, sans lot de 16 sauvegardé, avec
   **tirage stratifié par bruit bleu** ; le filtre dans le temps (le nôtre) accumule la **couleur**,
   pas le **choix**.
3. Pour les très nombreuses lumières sur téléphone d'entrée : si les listes déborderaient, le
   **culling stochastique** de Tokuyoshi et Harada (2016) borne la liste **avant** le tirage, sans
   réservoir (**source** : l'article ; usage ici : **inférence**).

**À mesurer** (banc B-lum-1 de l'étude des brevets de la lumière) : coût en ms sur le plus petit
matériel disponible et sur la machine de mesure ; erreur contre une référence ; stabilité. **Aucun
chiffre n'est mesuré chez nous** : ceux de HypeHype (+0,35 à +0,66 ms) sont les **leurs**, sur Adreno
et RTX 4070 portable.

