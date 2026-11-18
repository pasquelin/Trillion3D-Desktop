# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 2). Elle sert d'entrée aux specs
`renderer-scene-et-culling.md` et `renderer-shading-et-eclairage.md` et aux chantiers P3 (designs
`renderer.md`, `eclairage.md`, `niveaux-de-rendu.md`) et P3c (`image-finale.md`). Elle ne refait
ni la lumière indirecte, ni la géométrie, ni le ciel (`etude-rendu.md`), ni les brevets
(`etude-brevets-lumiere.md`) : elle les lit.

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt, nommé ;
- **inférence** : mon raisonnement pour notre moteur, à confirmer par un banc ;
- **non vérifié** : de mémoire, vu dans un résumé de moteur de recherche, ou page inaccessible.
  Une piste, jamais un fait.

**Aucun chiffre n'a été mesuré sur notre moteur ni sur le M2 Max.** Chaque chiffre publié porte sa
machine ; il ne vaut ni pour une autre plateforme ni pour un autre contenu (DEC-148). Unreal n'est
nommé que pour comparer (DEC-071) ; quand une technique nous vient de lui par un intermédiaire,
c'est dit. Une conversion, qui est de l'arithmétique et non une mesure : **120 images par seconde
laissent 8,33 ms par image** (60 en laissent 16,7) ; un coût de 2 ms « qui tient à 60 » en prend
donc le quart à 120. **inférence**

Date de la recherche : 2026-11-18. Le moteur de recherche du poste a atteint sa limite en cours
de travail : yeux, eau, tissu, brouillard local et décalques reposent sur moins de sources lues
en entier ; la section 10 le dit.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

| Décision | Ce qu'elle impose |
|---|---|
| DEC-069, DEC-070, DEC-130 | Plus d'images par seconde qu'Unreal pour une image plus belle ; toute technique récente qui gagne à la mesure ; pas de seuil de 10 %. |
| DEC-071, DEC-060 | Aucun nom ni valeur d'Unreal. Une norme ouverte (OpenPBR, MaterialX) n'est pas un nom d'Unreal : elle peut servir de contrat. |
| DEC-052 | Le graphe de matière est admis : il décrit une apparence, compilé en shader à la préparation des assets. |
| DEC-142 | Aucune fonction absente : un chemin sans matériel est écrit et bloqué, visible. Une table « capacité, chemin, repli » par technique. |
| DEC-146, DEC-149 | Pas de famille ReSTIR (brevets) : arbre de lumières, caches et filtre à nous. |
| DEC-148 | Aucune plateforme ni aucun matériel n'est un modèle ; tout se lit au démarrage. |
| DEC-150 | 120 images par seconde et réalisme : chaque étude dit comment tenir les 120 sans rien céder sur l'image (C-10, C-11). |

**La question.** Pour la scène de rendu, le culling, le modèle de matière, l'éclairage direct de
très nombreuses lumières et les matières difficiles (peau, cheveux et fourrure, yeux, tissu, eau
et surfaces mouillées, verre), quelle combinaison, sur tous les matériels à égalité, bat Unreal
en vitesse et en beauté, vise les 120 images par seconde, évite les brevets, et que doivent
prévoir P3 et P3c pour ne pas la fermer ?

**La réponse en une phrase.** Un modèle de matière à couches compatible avec la norme OpenPBR,
évalué par matière sur un visibility buffer (avec un chemin « mémoire de tuile » pour les GPU à
tuiles) ; une scène GPU persistante et un culling sur GPU sans lecture en retard ; une grille de
lumières unique et un arbre de lumières à tirage par pixel, sans conservation du choix d'un
pixel à l'autre ; pour chaque matière difficile **un chemin principal borné, un repli écrit et un
réglage par palier de matériel** ; et un banc de calibration contre un tracé de chemins.

---

## 2. L'état de l'art, technique par technique

### 2.0 Faits de plateforme communs

Capacités de Metal, d'après les tables d'Apple
(https://developer.apple.com/metal/capabilities/, relues le 2026-11-18). **source**

| Capacité | À partir de | Pourquoi elle compte ici |
|---|---|---|
| Fusion programmable | Apple2 | transparence et décalques sans copie |
| Blocs d'image et shaders de tuile | Apple4 | garder G-buffer ou couches de transparence dans la mémoire de la tuile |
| Groupes d'ordre de rastérisation | Apple4 | écriture ordonnée par pixel |
| Mesh shaders | Apple7 | lancement par le GPU seulement à partir d'Apple9 (`etude-rendu.md`, 2.0) |
| Atomiques 64 bits min/max | Apple8, **macOS seulement** ; ensemble complet Apple9 | visibility buffer 64 bits, cheveux |
| Rayons dans le calcul | Apple6 | unité dédiée à partir d'Apple9 seulement |

Autres plateformes : D3D12 a les vues ordonnées par rastérisation (ROV) ; Vulkan une extension
d'entrelacement de fragments ; les deux ont mesh shaders et atomiques 64 bits optionnels.
**non vérifié** (connaissance générale, à relire avant chaque design). PlayStation : kit sous
accord de confidentialité ; seuls des chiffres d'éditeurs sont publics (2.7, 2.11). Un GPU à
tuiles garde le travail de chaque tuile sur la puce : HypeHype en tire la règle « sur mobile,
des shaders de pixel, peu de passes » (**source**) ; une présentation de 2026 dit le visibility
buffer mal adapté à certains Adreno (**non vérifié**, résumé).

### 2.1 Modèle de matière : OpenPBR, MaterialX, couches, énergie conservée

**Le meilleur connu.**
- **OpenPBR Surface 1.1.2 (2026-10-28)**, de l'Academy Software Foundation (lancé en 2024 par
  Adobe et Autodesk) : couches base (métal et diélectrique, ce dernier mêlant diffus rugueux,
  diffusion sous la surface et base translucide), film mince, vernis qui peut absorber, duvet
  (« fuzz »), émission, mode à paroi mince. Chaque réflectance reste ≤ 1 ; un test « four
  blanc » doit passer ; les modèles à diffusion simple perdent de l'énergie et il faut
  « idéalement » compenser la multi-diffusion. **source** (spec ; dépôt Apache-2.0, mais la
  page affiche aussi un badge CC BY-SA 4.0 : incohérence lue). Texte compagnon : Portsmouth,
  Kutz, Hill, arXiv 2512.23696 (cours SIGGRAPH 2025). **source**
- **MaterialX** (Apache-2.0) porte la définition de référence en nœuds ; ses générateurs de
  shaders cités sont pour GLSL, sans liaison Rust. **source**. Un générateur pour notre format
  est donc à écrire. **inférence**
- **Multi-diffusion** : un modèle de microfacettes standard perd jusqu'à 60 % de l'énergie d'une
  surface très rugueuse (GGX, rugosité 1, sans absorption de Fresnel). **source** (Turquin, ILM,
  2019). Compensations pratiques : Kulla et Conty (Sony Imageworks, 2017), Turquin (2019),
  Fdez-Agüera (JCGT 2019, lumière d'environnement) ; diffus rugueux qui conserve l'énergie :
  EON (arXiv 2410.18026). **source**
- **Matières neuronales** (Zeltner et NVIDIA, SIGGRAPH 2024) : plus d'un ordre de grandeur de
  vitesse sur des matières à couches, d'après les auteurs. **source** (résumé) ; coût par pixel
  **non vérifié** ; demande des unités matricielles : un pari.

**Ce que nos specs prévoient.** P3 : graphe de nœuds compilé, appliqué par tuiles ou groupes ;
T-RND-15 (SHOULD) : matières qui conservent l'énergie, avec couches. Spec : Q-2 (contenu minimal
du G-buffer), EX-11 (contrat fixé en un endroit, pas de limite à 16 modèles), EX-9 (jamais de
compilation en jeu). **source** (dépôt)

**Écart.** Aucune norme choisie ; multi-diffusion et test « four blanc » nulle part exigés ;
rien ne borne le coût par pixel d'une matière à couches.

**Recommandation.**
1. **OpenPBR comme contrat d'import et de création, jamais comme limite** : le modèle interne
   est un surensemble à nous (cheveux, œil, eau, tissu fin). L'import donne les outils des
   créateurs (Blender l'adopte : **source**, diapositives de la conférence Blender 2026).
   **inférence**
2. **Identifiant de matière sur 32 bits, contrat fixé en un endroit, classe de complexité par
   tuile** (simple, couches, spécial) : un pixel simple ne paie pas les couches.
3. **Compensation de multi-diffusion sur tous les lobes** (table à nous, calculée hors ligne) et
   **test « four blanc » automatique** par lobe et par couche.
4. Matières neuronales : écrites derrière un module, éteintes par défaut, mesurées sur un matériel
   qui les accélère (DEC-142).

Brevets : aucun relevé pour OpenPBR ni pour les compensations. **non vérifié**

### 2.2 Visibility buffer et shading par matière

**Ce que c'est.** On ne dessine, par pixel, que « quel triangle de quel objet » ; les matières
s'appliquent ensuite, groupées par matière, en calcul : leur coût se paie une fois par pixel
visible. **source** (Burns et Hunt, JCGT 2013)

**Le meilleur connu.**
- Eidos-Montréal, « Deferred+ » : l'identifiant de matière copié dans un tampon de profondeur
  16 bits, puis un rectangle plein écran par matière dessiné à la profondeur de son
  identifiant, que le test précoce limite à ses pixels. Sur AMD Radeon R9 390, 1920×1080,
  1024 lumières : environ 4,31 ms de mieux que le « forward » à grappes ; le culling GPU
  économise environ 1,44 ms. Limites dites : ordre de dessin non déterministe, transparence à
  part, anticrénelage difficile. **source**
- Guerrilla, *Horizon Forbidden West* (GDC 2024) : système « faiblement à tuiles » pour feuillage
  et découpes, tout en calcul. **non vérifié** (résumé).
- The Forge 1.57 (mai 2024) : visibility buffer 2.0, profondeur et visibilité remplies par deux
  calculs sans dessin ; sans chiffre. **source**
- Dérivées : le visibility buffer perd les dérivées de texture ; remède publié : stocker les
  gradients de profondeur et reconstruire. **source** (blog de MJP)

**Ce que nos specs prévoient.** T-RND-3 (MUST) : visibility buffer, matières par tuiles ou bins ;
Q-1 : tout l'opaque ou un chemin classique pour cheveux, eau, géométrie non virtualisable ;
défauts SHG-F6 (un dispatch CPU par matière visible) et SHG-F10 (passes multipliées par type de
tuile). **source**

**Écart.** « Tuiles ou bins » sans choix ; le GPU à tuiles non décidé ; ni cheveux, ni eau, ni
verre n'ont de place dans la frame.

**Recommandation.**
1. **Chemin principal : visibility buffer 64 bits (profondeur + identifiant), classement par
   matière en calcul, un lancement indirect par matière ou par classe.** Le coût CPU est constant :
   plus de matières ne font pas plus de commandes (EX-7). **inférence**
2. **Chemin pour GPU à tuiles** : G-buffer étroit dans les blocs d'image, éclairage dans la même
   passe ; écrit, **conçu sans être mesuré** tant que le banc B2 ne l'a pas départagé du
   chemin principal.
3. **Plan B sans atomiques 64 bits** (iOS, autres) : deux écritures 32 bits, profondeur d'abord
   (déjà DEC-146).
4. **Gradients exacts** stockés ou recalculés par triangle : une règle unique, testée sur
   textures rayées.

### 2.3 Tri et culling

**Le meilleur connu.**
- **Rendu piloté par le GPU en deux phases** (Haar et Aaltonen, Ubisoft, SIGGRAPH 2015) : culling
  de paquets (frustum, occlusion, dos de triangle), compactage d'index, profondeur hiérarchique
  de l'image précédente puis second test. **source** (page du cours) ; Bevy en reprend la forme
  en 2025. **source**
- Eidos : boîtes testées contre la profondeur reprojetée, retest des cachés contre l'image
  courante. **source**
- Les surfaces opaques n'ont plus besoin de tri (la profondeur tranche) ; seul le translucide a un
  ordre (2.11). Un tri par radix sur GPU est établi ; sa bibliothèque ouverte (FidelityFX,
  licence MIT) : **non vérifié**.

**Ce que nos specs prévoient.** EX-1 à EX-13 : scène immobile à coût quasi nul, mises à jour par
lots sans allocation, GPU Scene persistante, identifiant stable, occlusion sans blocage, LOD
stable ; T-RND-1 (MUST), C-S1 (1 M d'instances), C-5 (scène immobile). **source**

**Écart.** Q-1 (CPU hiérarchique ou GPU) et Q-3 (jusqu'où piloter par le GPU sur Metal) ouvertes.
Le seul coût de culling lu est celui d'Eidos (R9 390).

**Recommandation.**
1. **Culling entièrement GPU en deux passes, avec la profondeur de l'image précédente, et un
   seul lot pour toutes les vues** (principale, ombres, captures) ; les listes de dessins sont
   construites par le GPU ; ce qui reste côté CPU est listé et justifié (EX-7).
2. **Aucun parcours de la scène côté CPU** ; mises à jour par deltas à l'instance (SCN-F7). Vue,
   caméra et instances visibles inchangées : la liste est gardée, un compteur lisible par
   commande le prouve (D16, C-5). **inférence**
3. **Occlusion sans lecture en retard** ; apparitions tardives réglées par la seconde passe, pas
   en élargissant les boîtes (SCN-F5).
4. **Sans lancement GPU de mesh** : calcul + dessin indirect ; **avec** (Apple9 et plus,
   D3D12, Vulkan) : chemin écrit et validé, conçu sans être mesuré (`etude-rendu.md`, 2.4).
5. **Plusieurs GPU** : une scène GPU par GPU, liste commune d'identifiants, chacun cull ses vues.
   **inférence**, à confirmer par l'étude GPU.

### 2.4 Nombreuses lumières

| Famille | Idée | Meilleur chiffre publié (machine) | Réserve |
|---|---|---|---|
| Listes par tuile | l'écran en tuiles | — | coût linéaire, mauvais aux bords d'objets, perte au-delà de la limite (**source**, HypeHype) |
| **Listes par grappe** (Olsson, Billeter, Assarsson, HPG 2012) | écran × profondeur en cellules | GTX 480 : environ 2400 lumières en 17 ms contre 26 ms pour les tuiles (groupement 2,3 ms, assignation 1,5 ms, ombrage 5,6 ms) ; jusqu'à environ un million de lumières **source** | construction à chaque image |
| Deferred+ (2.2) | rectangles par matière | R9 390, 1080p, 1024 lumières : −4,31 ms contre forward à grappes **source** | non transposable tel quel |
| **Arbre de lumières** (Conty et Kulla, HPG 2018 ; Yuksel, HPG 2019 ; Moreau, Pharr, Clarberg, HPG 2019) | arbre englobant, un tirage par pixel selon l'apport estimé | RTX 2080 Ti, 1080p : mise à jour de l'arbre sous 1 ms, milliers de lumières avec ombres par rayons en 16,1 ms **source** | bruit, filtre nécessaire |
| Tirage par tuile avec réservoirs (HypeHype, SIGGRAPH 2025) | tuiles de 128×128 px gardant 16 lumières, rééchantillonnées en 1 à 4 par petite tuile | Adreno 610 : +0,66 ms par rapport au soleil seul ; Adreno 830 et RTX 4070 portable : +0,35 ms ; 50 lumières : +1,5 ms (téléphone d'entrée), environ +0,5 ms (haut de gamme, portable) ; 500 lumières : 0,02 ms pour la grande tuile **source** | réservoirs par case : voisin des brevets (ci-dessous) |
| Tirage stochastique guidé par l'historique (MegaLights d'Unreal) | tirage par pixel guidé | — | exige rayons, champs de distance ou ombres virtuelles ; coût en lumières par cellule (SHG-F12) **source** (spec) |
| ReSTIR | réutilisation de réservoirs | — | **écarté (DEC-149)** |

**Ce que nos specs prévoient.** EX-2 (coût borné par pixel et cellule, non par lumière), EX-4
(limites documentées, dégradation définie, jamais de perte silencieuse), EX-5, EX-12 (un seul
empaquetage par vue), Q-3 à Q-5 ; T-RND-4 (MUST) éclairage clusterisé, « milliers de
lumières ». **source**

**Les brevets.** L'étude des brevets (§ 5.1) dit : ne pas garder le choix d'une lumière d'un pixel
ou d'une image à l'autre (US 11,948,246), ne pas ranger d'échantillons de lumière par cellule
(US 12,299,801), ne pas choisir un sous-ensemble tenant dans le cache (US 11,663,773). **source**
Les grandes tuiles de HypeHype gardent 16 lumières tirées par réserve, par case : c'est proche.
**inférence, non juridique.** On retient l'idée d'un tirage par tuile **sans réservoir conservé
entre cases ni entre images** ; cette variante est à nous et à faire relire.

**Recommandation (par palier, DEC-142).**
1. **Bas** : grappes à budget fixe par cellule, signalement répété, dégradation définie (SHG-F4).
2. **Moyen et haut** : grappes pour les petits nombres ; **arbre de lumières** avec un tirage par
   pixel au-delà d'un seuil réglable ; filtre à nous qui accumule la **couleur**, pas le
   choix. Ombres par cartes d'ombre : pas de rayons obligatoires.
3. **Tirage par tuile sans réservoir** : à mesurer pour mobiles et GPU à tuiles.
4. **Scène et lumières immobiles : ni arbre ni listes reconstruits** (SHG-F3) ; seule la lumière
   qui change touche sa part. **inférence**
5. **Un seul empaquetage par vue**, partagé par l'opaque, le translucide, les décalques et le
   brouillard.

Banc B-lum (étendu du plan des brevets) : 100 à 100 000 lumières ; ms par palier ; erreur contre
tracé de chemins ; stabilité ; mémoire. Aucun chiffre ci-dessus ne vaut pour notre cible tant
qu'il n'a pas tourné.

### 2.5 Lumières surfaciques (LTC)

Une lumière qui n'est pas un point (rectangle, disque, tube). Les **cosinus à transformation
linéaire** (LTC : Heitz, Dupuy, Hill, Neubelt, SIGGRAPH 2016) donnent, **sans bruit**, l'éclairage
d'un polygone sur un matériau rugueux, par une table précalculée. **source** Je n'ai pas trouvé
de coût en ms publié pour une console : **non vérifié**. Extension au duvet : sheen LTC (Zeltner,
Burley, Chiang, SIGGRAPH 2022), deux tables (volume, approximation) d'environ 32×32, code de
référence pour pbrt ; **licence non indiquée dans la page lue**. **source**

**Ce que nos specs prévoient.** Rien : la spec dit « non lu » pour les rect lights et les IES ;
le brief P3 n'en parle pas. **source** **Écart** : un moteur « le plus beau du monde » ne peut
pas se passer de fenêtres, d'écrans et de néons.

**Recommandation.** (1) Lumières surfaciques (rectangle, disque, tube, sphère) **par LTC**, avec
des **tables refaites par nous** et validées contre le tracé de chemins ; (2) dans l'arbre, une
lumière surfacique est un nœud à taille et à cône, pas un point (c'est ainsi que Conty et Kulla
traitent les lumières maillées, **source**) ; (3) le duvet utilise le sheen LTC.

### 2.6 Peau

La peau laisse entrer la lumière, qui ressort plus loin : sans cela elle paraît en plastique.

| Méthode | Coût publié (machine) | Réserve |
|---|---|---|
| Gaussiennes (d'Eon et Luebke, 2007) | jusqu'à douze convolutions 1D **source** (page Jimenez) | lourd |
| **Diffusion séparable** (Jimenez et al., EGSR 2015) | deux convolutions 1D, sept échantillons par pixel, **sous 0,5 ms** par image sur AMD HD 7970 à 1080p **source** ; 0,39 ms sur PS4 à 1080p d'après le rapport technique (**non vérifié**, résumé) | noyau fixé par le profil |
| **Diffusion normalisée de Burley** (Disney 2015), à l'écran (Golubev, Unity HDRP, SIGGRAPH 2018) | non séparable ; 21 ou 55 échantillons, 21 sur PS4 ; 1,16 ms pour la passe de convolution et de fusion du diffus et du spéculaire, **matériel non précisé** **source** | **brevet**, ci-dessous |
| Hybride tracé (NVIDIA, 2025) | présentation seulement | famille ReSTIR : écartée |

**Le brevet.** US 9,659,404 B2, « Normalized diffusion profile for subsurface scattering
rendering », Disney Enterprises, inventeurs Burley et Selle, accordé le 2017-05-23 (demande
13/840,814), « actif » dans la page Google Patents (lue par un résumé : la page a répondu 503
au contrôle direct). Il vise un shader qui utilise **l'inverse de la fonction de répartition du
profil normalisé pour choisir les points d'évaluation** ; l'implémentation d'Unity fait cela.
**source** (résumé ; diapositives d'Unity). Une demande de 2013 expire vers 2033 : **inférence**, corrigée par `etude-brevets-rendu.md` § 10 : **expiration 2035-03-24** (ajustement de durée), et US 8,064,726 s'ajoute à la liste.
Le modèle de Burley, tel que publié, **ne s'écrit pas sans l'avis d'un conseil** (pas un avis
juridique).

**Ce que nos specs prévoient.** La spec d'éclairage cite une « passe de sous-surface » dans la
frame ; T-RND-15 la cite dans les couches ; aucun brief ne la détaille. **source**

**Recommandation.**
1. **Chemin principal : diffusion séparable à l'écran, à nous** (deux convolutions 1D, profil à
   somme de Gaussiennes que nous ajustons sur des données publiées), **sur les tuiles de matière
   « peau » seulement**, échantillons tournés par pixel, filtre dans le temps (banc B5).
2. **Transmission mince** (oreilles, doigts) : épaisseur par carte ou estimation, modèle mince
   publié par Jimenez. **source** (Unity le cite)
3. **Palier avec rayons** : marche aléatoire dans le matériau, comme référence du banc de
   calibration, pas comme chemin principal sans rayons accélérés.
4. Cartes de plis, de pores et d'humidité par masque ; un profil par personnage.
5. **Le profil de Burley n'est pas le chemin principal.**

### 2.7 Cheveux et fourrure

Des centaines de milliers de fibres fines. Deux voies : des **cartes** (bandes de triangles
texturées) ou des **brins** (chaque cheveu est une courbe).

**Modèles de lumière sur une fibre.** Marschner et al. (2003) : trois chemins (R reflet, TT
transmission, TRT) ; d'Eon et al. (2011) : version qui conserve l'énergie ; Chiang, Bitterli,
Tappan, Burley (Disney, 2016) : un seul lobe pour les rebonds d'ordre élevé, rugosité
azimutale logistique, contrôle simple. **source** Approximations temps réel : celle de Karis
(2016, **d'Unreal**) et celle de Tafuri (2019, Frostbite). **La première vient d'Unreal : elle
ne s'écrit pas chez nous (DEC-071).** On repart des articles d'origine.

**MachineGames, *Indiana Jones and the Great Circle*** (Kulikov, SIGGRAPH 2025) : moteur dérivé
d'idTech 7, cible 60 images par seconde sur Xbox Series S/X, PS5 et PC à rayons matériels ;
**tous les cheveux et poils faciaux en brins, sans repli à cartes** ; budget estimé 2 ms au
pire. **source**

| Passe (sans calcul asynchrone) | Series S 1080p | Series X 1800p | PS5 1800p | PS5 Pro 2160p |
|---|---|---|---|---|
| Simulation | 0,49 ms | 0,36 | 0,36 | 0,29 |
| Habillage sur le maillage | 0,17 | 0,14 | 0,14 | 0,14 |
| Culling | 0,10 | 0,09 | 0,08 | 0,07 |
| Rastérisation | 0,61 | 0,55 | 0,55 | 0,45 |
| Ombrage | 0,62 | 0,40 | 0,39 | 0,26 |
| Composition | 0,40 | 0,40 | 0,42 | 0,43 |
| **Total** | **2,39** | **1,94** | **1,95** | **1,64** |

Le calcul asynchrone recouvre environ 0,5 ms. Point de départ avant optimisation : 8,4 ms pour
éliminer et rastériser, 2,6 ms pour ombrer et composer (deux modèles). Choix : **rastériseur
logiciel conservateur** (un trapèze par segment), **trois couches de 64 bits plus une couverture
additive** (56 Mo en 1080p si plein écran), donc **atlas de tuiles de 64×64** avec réduction de
résolution par tuile ; niveaux de détail par **ordre aléatoire des brins, queue tronquée, brins
plus épais** (65 000 brins au plus sur PC haut, Series X, PS5 ; 32 000 sur PC bas, Series S,
Steam Deck) ; borne de **2000 segments par tuile 64×64** ; sans niveaux de détail, 7 modèles
seulement tiennent dans l'image ; ombrage par sommet, trois lobes ; **autoombrage cuit hors ligne
par lancer de rayons logiciel** et relu pour toutes les lumières ; 131 Mo de tampons sur le
matériel bas. Conclusions : « les brins tiennent à 60 images par seconde sur la génération
actuelle », « une borne sur tout est la clé » ; poils d'animaux « pas un succès complet ».
**source** Ces chiffres sont ceux de ce jeu, de ces consoles : **pas les nôtres**.

*Lipp, Jarabo, Wimmer, Bode (I3D 2026)* : rastérisation logicielle différée de brins, un
échantillon par pixel avec filtrage et reconstruction ; annoncée environ quatre fois plus rapide
que la version à mesh shaders ; niveaux de détail selon la distance. **source** (résumé arXiv
2607.04230 ; ms et matériel **non lus**).

*Tracé de rayons, NVIDIA Blackwell* : la primitive « sphères balayées linéairement » (LSS,
`VK_NV_ray_tracing_linear_swept_spheres`, D3D12 par NVAPI) met un brin dans l'arbre de rayons :
à 1440p, DLSS-RR, RTX 5080, le rayon primaire des cheveux passe de 1,71 ms (bandes triangulées)
à 0,7 ms, la construction de l'arbre de 2,03 à 1,23 ms, sa mémoire de 155 à 43 Mo. **source**
(Kulikov et Choi, Vulkanised 2026). Matériel d'un seul fabricant ; ailleurs, on rastérise. Brevet
non cherché : **non vérifié**.

**Ce que nos specs prévoient.** La spec cite les cheveux comme consommateurs de la grille de
lumières et une « diffusion des cheveux » après l'éclairage, sans les lire ; aucun brief de P3 ni
de P3c ne les porte. **source** **Écart** : aucun chantier ne porte le rendu des cheveux, leur
niveau de détail, leur ombre propre.

**Recommandation.**
1. **Brins comme représentation d'un personnage, cartes dérivées des brins à la préparation des
   assets comme repli de palier** (DEC-142). Les brins demandent atomiques 64 bits et calcul
   asynchrone (plan B 32 bits ailleurs).
2. **Rastériseur logiciel à nous**, sur le modèle publié, avec **bornes dures réglables** (brins
   par modèle, segments par tuile et par image), jamais en dur. Les valeurs de MachineGames sont
   des points de départ (banc B6).
3. **Niveau de détail par troncature de brins**, épaisseur compensée en continu. **inférence**
4. **Autoombrage cuit à la préparation**, indépendant du nombre de lumières ; ombre de la tête
   par carte d'ombre. **inférence**
5. Lobes R, TT, TRT à partir de Marschner, d'Eon et Chiang ; multi-diffusion par la diffusion
   double de Zinke et al. (2008) comme départ, ajustée par nous.
6. **LSS** : écrit, conçu sans être mesuré (P10).
7. **Fourrure** : brins pour les héros ; coques et ailerons pour foules et lointain (technique
   classique, **non vérifié**, aucune source lue).
8. À 120 images par seconde, 2 ms à 60 deviennent un quart de l'image : bornes resserrées par
   palier et calcul asynchrone obligatoire. **inférence**

### 2.8 Yeux

La cornée (calotte transparente d'indice supérieur à 1) réfracte l'iris derrière elle ; la
sclérotique diffuse ; la larme brille ; une caustique se forme sur l'iris.

**Publié.** Le shader d'œil d'Unity HDRP : réfraction de cornée, caustique, dilatation de pupille,
assombrissement du limbe, diffusion sous la surface, avec une carte de parallaxe pour la profondeur
d'iris ; dépend de la disposition des sommets du maillage. **source** Animal Logic (SIGGRAPH
2024) : réfraction de cornée avec indice « cuit », hypothèse d'une réfraction à peu près
constante. **source** Aucun coût en ms trouvé pour un œil de jeu : **non vérifié** ; l'œil couvre
peu de pixels.

**Specs.** Rien sur l'œil. **source**

**Recommandation.**
1. **Un modèle d'œil du moteur** en couches OpenPBR (sclérotique : diffus et diffusion ; larme :
   vernis d'indice 1,33 ; cornée : calotte diélectrique) avec un nœud de graphe qui **réfracte le
   rayon de vue à travers une calotte analytique** vers un plan d'iris à relief ; la géométrie se
   résout sans rayons matériels. **inférence**
2. **Caustique** : approximation analytique, validée contre le tracé de chemins (2.14) ; au palier à
   rayons, rayon d'ombre qui traverse la cornée.
3. Larme et paupière : vernis humide (2.10). Reflets de l'environnement : la chaîne de reflets du
   moteur.
4. **Un maillage d'œil du moteur à disposition documentée** (le défaut d'Unity est de dépendre du
   maillage). **inférence**

### 2.9 Tissu

**Publié.** Sheen microfacette « de production » (Conty et Kulla, SIGGRAPH 2017) : contenu
**non vérifié**. **Sheen volumétrique à multi-diffusion par LTC** (Zeltner, Burley, Chiang,
2022) : plus de rétrodiffusion que le modèle mesuré ancien, aspect poussiéreux, forme close,
échantillonnage parfait. **source** Couche « duvet » d'OpenPBR : fibres au-dessus du vernis.
**source** Fibres explicites (Khungurn et al.) : **non vérifié**. Neuronal : pari (2.1).

**Specs.** La spec ne mentionne pas le tissu ; T-RND-15 le cite comme couche. **source**

**Recommandation.** (1) **Duvet = sheen LTC multi-diffusion**, ajout optionnel sur toute base,
tables à nous (coût attendu : deux accès de table et une évaluation LTC par lumière,
**inférence**, banc B5) ; (2) **anticrénelage du tissage** : élargissement de la rugosité selon
la variance des normales (méthodes de filtrage de normales, **non vérifié**), scène d'essai à
fort grossissement ; (3) étoffes lourdes (soie, velours) : duvet et anisotropie ; (4) au loin,
le duvet se fond dans la base par le niveau de détail.

### 2.10 Eau et surfaces mouillées

**Eau.** FFT (Tessendorf, 2001) est l'état établi pour les mers ouvertes ; *Sea of Thieves*
(Rare, SIGGRAPH 2018) la stylise : couleur mêlant eau profonde et sous-surface selon l'angle de
vue, le soleil et un masque de crêtes, écume aux crêtes et autour des objets, fenêtre de Snell
sous l'eau, simulation d'eau peu profonde sur GPU (Mei et al. 2007) pour les éclaboussures. Aucun
coût en ms publié dans ce texte. **source** D'autres jeux ont des présentations d'eau ; aucune lue :
**non vérifié**. La spec relève CL-14 : l'ordre des étapes change selon que la caméra est sous
l'eau ou au-dessus. **source** (spec)

**Mouillé.** Modèle pratique de Lagarde (2013) : le diffus s'assombrit selon la porosité
(`diffus × lerp(1, 0,2, porosité × humidité)`, pas pour les métaux) ; la brillance tend vers 1 ;
l'indice change peu ; un film mince se simule en mêlant la normale vers celle des sommets ; une
flaque est un miroir plat ; au séchage, le spéculaire disparaît avant l'assombrissement.
**source** OpenPBR a un vernis qui peut absorber et assombrir la base. **source** Un mouillé
physiquement fondé est donc **un vernis d'eau** (indice 1,33, rugosité faible) sur une base
poreuse. **inférence**

**Specs.** L'eau « à couche unique » est « non lue » ; P6 et P6c portent les rivières ; rien sur le
mouillé. **source**

**Recommandation.**
1. **Mouillé = vernis d'eau paramétré par humidité et porosité** (valeur par instance ou carte),
   sans seconde matière ; gouttes et ruissellement par masques. **inférence**
2. **Océan : FFT en calcul, en cascades**, écume par transport ; l'eau est un matériau
   « volume mince absorbant » (extinction par couleur, réfraction par copie de la scène opaque),
   ses reflets passent par la chaîne de reflets avec le repli le moins cher quand la caméra
   bouge vite.
3. **Un seul schéma d'ordre** pour la caméra au-dessus et sous la surface (CL-14).
4. Aucun coût publié pour un océan complet : le banc B8 est le seul moyen.

### 2.11 Verre et transparence : ordonnée ou sans ordre

Dessiner des surfaces qui laissent voir ce qui est derrière. L'ordre de dessin ment quand deux
surfaces se croisent ; l'**OIT** (transparence sans ordre) le contourne.

| Méthode | Principe | Réserve |
|---|---|---|
| Tri par objet | ordre trié | faux pour surfaces qui se croisent ; coût CPU (SHG-F11) |
| **WBOIT** (McGuire et Bavoil, JCGT 2013) | somme pondérée par la profondeur, une passe | poids à régler ; une surface proche doit peser lourd **source** |
| **MBOIT** (Münstermann, Krumpen, Klein, Peters, I3D 2018) | moments de la transmittance, deux passes | silhouettes parfois pires ; **licence du code non indiquée** dans la page lue **source** |
| Listes par pixel | toutes les couches triées | environ 530 à 754 Mo à 4K selon Activision **source** |
| **AVBOIT** (Drobot, Activision, SIGGRAPH 2025) | volume d'extinction en voxels, 128 tranches de 8 bits, profondeur adaptée par une table de déformation | transmittance seulement ; mémoire plus haute |

*Mesures d'Activision (PS5, 4K, leur scène)*, total en ms, dessin de la scène compris : MBOIT
5,705 ; WBOIT 5,908 ; AVBOIT 5,667 ; AVBOIT avec culling 4,967 ; **sans OIT 4,4**. Surcoût hors
dessin : AVBOIT environ 0,35 ms (effacement 0,013, pré-passe 0,204, intégration 0,025,
résolution 0,108), MBOIT et WBOIT environ 0,31. Mémoire en 4K avec prépasse à 1/8 de
résolution : MBOIT 4 Mo, WBOIT 6 Mo, **AVBOIT 66,3 Mo**. En couleur, le coût de l'OIT se
multiplie par plus de 1,5 (MBOIT), plus de 1,3 (WBOIT), environ 1,05 (AVBOIT). Dans leurs
scènes, MBOIT et WBOIT laissent des surfaces « passer au travers » d'autres ; seul AVBOIT
résout du verre derrière du verre à grande distance. Retours : plus de tri manuel pour les
décors, mais des plaintes d'artistes d'effets dont l'ordre truqué ne marche plus : la physique
donne une image juste, pas toujours voulue. **source** Epic documente aussi une option AVBOIT
(existence). **Brevets pour AVBOIT, WBOIT, MBOIT : non cherchés.**

*Réfraction.* La transmittance seule ne réfracte pas : copie de la scène opaque, épaisseur (par
profondeur arrière ou table), et pour le verre épais un chemin par rayons au palier haut.
**inférence** *Mémoire de tuile* : avec les groupes d'ordre de rastérisation (Apple4) ou les ROV
(D3D12), une transparence exacte ordonnée par pixel, sans quitter la tuile, est possible pour peu
de couches ; conçu sans être mesuré (B7). **inférence**

**Ce que nos specs prévoient.** T-RND-17 (SHOULD, P3c) ; SHG-F11 ; `image-finale.md` porte
ordre, éclairage, interaction avec le visibility buffer et l'upscaler. **source**

**Recommandation.**
1. **Effets, fumée, verre, brouillard local : OIT à extinction en voxels adaptatifs (inspiré
   d'AVBOIT, écrit à nous)**, parce qu'il unifie transparence, volumes et brouillard (2.13) ;
   **repli de palier bas : WBOIT** ; MBOIT en option.
2. **Verre « héros »** (pare-brise, vitrine) : tri par objet puis réfraction, sans OIT, pour la
   netteté.
3. **Éclairage du translucide par la grille de lumières partagée**, nombre borné par cellule ;
   pas de passe par lumière.
4. **Masque de réactivité et translucide séparé transmis à l'upscaler** (le brief P3 note que
   l'interface d'Unreal ne les transmet pas). **source**
5. Prépasse d'OIT à résolution réduite, réglable ; option « ordre d'artiste » cas par cas.

### 2.12 Décalques

**Publié.** Décalques à grappes (blog de MJP, rendu sans G-buffer) : rangés dans les **mêmes
grappes que les lumières** ; le passage d'ombrage boucle sur la liste de la cellule, projette et
mêle couleur et normale dans les paramètres de surface (la normale se réoriente). Sur GTX 970,
1080p, sans MSAA, environ 11 décalques couvrant presque tout l'écran : 1,50 → 2,00 ms en
différé. Limites : plus complexe qu'un décalque différé classique, accès aux textures sans
liaison, dérivées du visibility buffer fausses sur quads multi-triangles. **source** La spec
relève SHG-F9 (un dessin par décalque ; le « DBuffer » impose la pré-passe). **source**

**Recommandation.** (1) **Décalques à grappes dans la passe de matière du visibility buffer** :
aucun dessin par décalque (EX-10) ; (2) gradients exacts propres à la projection ; (3) plafond
par cellule, signalé (EX-4) ; (4) décalques permanents cuits à la préparation des assets,
seuls les dynamiques vivent à l'exécution (D16). **inférence**

### 2.13 Brouillard volumétrique local

Le brouillard global est dans `etude-rendu.md` (2.3.4) ; ici, les **volumes locaux** (boîtes,
ellipsoïdes, textures de densité). **Publié.** Hillaire, Frostbite (SIGGRAPH 2015) : volume aligné
sur la caméra (froxels), extinction en cascades, particules voxélisées dedans, **tuiles de 16×16
qui partagent les listes de lumières**, une diffusion de lumière par froxel, intégrée le long du
rayon. **source** (page EA) ; coûts en ms **non lus**. AVBOIT réutilise une grille de type
froxel (2.11) ; MegaLights range les volumes dans son périmètre. **source**

**Recommandation.** (1) **Un seul volume de froxels** pour le brouillard global, les volumes
locaux et l'extinction de l'OIT, avec la même liste de lumières (EX-12) ; (2) volumes injectés
par calcul, filtre dans le temps, **rien n'est recalculé tant que lumières, volumes et caméra
sont immobiles** (D16) ; (3) ombres par cartes d'ombre existantes ; (4) palier bas : brouillard de
hauteur analytique sans froxels. **inférence**

### 2.14 Calibration et référence

T-RND-18 prévoit un tracé de chemins dans le moteur ; la référence de C-11 est le rendu hors temps
réel d'Unreal (DEC-075). **source** Outils réutilisables : **FLIP** (NVIDIA), BSD-3, version 1.7,
mesure LDR et HDR, liaisons Python, C++/CUDA, PyTorch, **sans Rust** ; le **test « four blanc »**
d'OpenPBR et de Turquin ; exemples de matières d'OpenPBR. **source** Les tracés de chemins
ouverts (pbrt, Mitsuba, Cycles) : licences **non relues** (DEC-061).

**Recommandation.** (1) **Banc « matière contre référence »** : une sphère et une boule de verre
par matière, sous carte d'environnement, rendues par le moteur et par son tracé de chemins ;
erreur FLIP (HDR) et four blanc par lobe (B4). (2) **FLIP écrit en Rust** (texte publié,
BSD-3 avec mention) ou l'outil en binaire hors ligne pour les rapports. (3) Comparer aux
**deux** références : notre tracé de chemins dit si l'on a tort, le rendu d'Unreal dit si l'on
est plus proche. (4) Chaque matière difficile a sa scène d'essai. **inférence**

### 2.15 Tables « capacité, chemin, repli » (DEC-142) et un palier par matériel

Départ, **inférence** ; rien n'est mesuré ; « conçu sans être mesuré » vaut pour ce qui ne tourne
pas sur la machine de mesure du moment.

| Technique | Capacité demandée | Chemin | Repli | État |
|---|---|---|---|---|
| Visibility buffer | atomiques 64 bits | 64 bits en calcul | deux écritures 32 bits ; G-buffer en tuile | à mesurer (B3) |
| Visibility buffer | blocs d'image | G-buffer en tuile | visibility buffer | conçu sans être mesuré |
| Culling | dessin lancé par le GPU | listes GPU + dessin indirect | calcul + dessin indirect | à mesurer (B1) |
| Lumières | calcul asynchrone | grille et arbre asynchrones | séquentiel | à mesurer |
| Nombreuses lumières | mémoire | arbre + tirage par pixel | grappes à budget | à mesurer (B-lum) |
| Surfaciques | tables LTC | LTC | échantillonnage par points | à mesurer |
| Peau | calcul | diffusion séparable | pré-intégré | à mesurer (B5) |
| Cheveux | atomiques 64 bits, asynchrone | brins en calcul | cartes dérivées | à mesurer (B6) |
| Cheveux | rayons + LSS | brins dans l'arbre de rayons | rastérisation | conçu sans être mesuré |
| Tissu | tables LTC | sheen LTC | sheen simple | à mesurer |
| Eau | calcul | FFT en cascades | somme de sinus | à mesurer (B8) |
| Transparence | accès 3D, atomiques 32 bits | OIT voxels | WBOIT | à mesurer (B7) |
| Transparence | groupes d'ordre / ROV | mémoire de tuile | WBOIT | conçu sans être mesuré |
| Décalques | accès sans liaison | grappes | atlas | à mesurer (B9) |
| Brouillard local | texture 3D en calcul | froxels | brouillard de hauteur | à mesurer |

**Paliers de matériel** (sans noms de niveaux de rendu : à trancher par `niveaux-de-rendu.md`).
**inférence**

| Palier | Matériel | Matière | Peau | Cheveux | Verre | Lumières |
|---|---|---|---|---|---|---|
| A | téléphone d'entrée, GPU intégré faible | une couche + duvet simple | pré-intégré | cartes | WBOIT | grappes à budget |
| B | téléphone haut de gamme, Series S, portable | couches, sans film mince | séparable demi-résolution | cartes + brins héros | WBOIT | grappes + tirage par tuile |
| C | console, GPU milieu de gamme | toutes les couches | séparable pleine résolution | brins bornés | OIT voxels | arbre + grappes |
| D | PC haut de gamme, Mac Max | + film mince | + transmission | brins, bornes hautes | OIT + réfraction | arbre, plus de lumières |
| E | rayons accélérés, plusieurs GPU | + matières neuronales (option) | marche aléatoire | brins dans l'arbre | verre tracé | arbre + ombres par rayons |

### 2.16 Par plateforme

Rien n'est supposé : tout se lit au démarrage (DEC-105, DEC-148).

- **macOS, iOS, iPadOS (Metal).** GPU à tuiles : blocs d'image, groupes d'ordre depuis Apple4 ;
  mesh shaders depuis Apple7 ; atomiques 64 bits min/max sur Mac seulement avant Apple9. **source**
  Chemin Mac complet pour VB 64 bits et brins ; chemin iOS à deux écritures 32 bits (DEC-146) ;
  pas d'unité de rayons avant Apple9 : brins et verre se rastérisent. La mémoire unifiée du Mac
  n'est pas supposée ailleurs.
- **Windows, Xbox (D3D12).** ROV et mesh shaders en principe ; **non vérifié** carte par carte.
  Les chiffres de MachineGames (Series S/X) valent pour ce jeu. **source**
- **Linux, Android (Vulkan).** Entrelacement des fragments, atomiques 64 bits, mesh shaders et LSS
  (NVIDIA seulement) sont des extensions optionnelles : chacune a son chemin et son repli.
  **source** pour LSS, **non vérifié** pour le reste ; Adreno à vérifier (2.0).
- **PlayStation.** Interface sous licence, dépôt à part (DEC-148) ; seuls les chiffres publics
  de MachineGames et d'Activision existent. **source**
- **Mobile.** HypeHype : shaders de pixel, peu de passes, bande passante et chaleur limitées.
  **source**
- **Plusieurs GPU.** Une part de l'image par GPU ; arbre de lumières, scène GPU et tables de
  matière dupliqués ; transparence et brouillard composés après. **inférence** ; coût du bus **non
  vérifié**.
- **Sans rayons accélérés.** Tout ce qui est décrit est raster ou calcul ; les rayons n'entrent
  qu'au palier E.

---

## 3. Ce qui fera de nous les meilleurs

### 3.1 La combinaison

Une frame qui **ne refait rien quand rien ne change** (D16) : scène GPU persistante et culling GPU
en deux passes avec une description de vue commune ; visibility buffer 64 bits classé par matière
(chemin tuile pour les GPU à tuiles) ; matière à couches compatible OpenPBR avec multi-diffusion
compensée ; grille de lumières unique, arbre au-delà d'un seuil, LTC pour les surfaces ; matières
difficiles à chemin borné et repli écrit ; un banc de calibration (FLIP, four blanc, tracé de
chemins).

### 3.2 Pourquoi ça bat ce qui existe

- **Ce qu'Unreal fait mal (spec § 11) et qu'on évite** : un dispatch CPU par matière visible,
  passes d'éclairage par type de tuile, décalques un par un, translucide trié et éclairé à plein
  coût, balayage CPU linéaire par vue, occlusion par requêtes en retard. **source**
- **Ce qu'il fait bien et qu'on égale** : bacs de matières, grille de lumières partagée, culling
  hiérarchique, tirage stochastique (spec § 13). **source**
- **Ce qui reste un pari** : chaque chiffre ci-dessus vient d'un autre jeu, contenu, matériel.
  Aucun ne dit qu'on tient les 120 images par seconde.

### 3.3 Enveloppe proposée pour 120 images par seconde (8,33 ms), **inférence à valider**

Palier D. L'arithmétique est sûre ; la répartition est ma proposition, pas une mesure.

| Étape | Part visée |
|---|---|
| Culling et visibility buffer | ≈ 1,2 ms |
| Passe de matière | ≈ 1,8 ms |
| Éclairage direct, nombreuses lumières | ≈ 1,2 ms |
| Personnage (peau, cheveux, œil) | ≈ 0,8 ms |
| Transparence et brouillard local | ≈ 0,6 ms |
| Ombres, indirect, ciel, image finale, upscaling (autres études) | ≈ 2,7 ms |

Si un banc montre qu'une étape dépasse sa part, **cette étape** descend d'un palier, pas l'image.

### 3.4 À la mode, mais pas pour nous

Matières neuronales en option seulement ; ReSTIR (DEC-149) et son cousin à réservoirs par case ;
profil de Burley (brevet) ; approximations de cheveux d'Unreal ; LSS comme chemin principal (un
seul fabricant) ; cartes de cheveux seules (suffisantes aux paliers bas, pas à « plus beau jeu du
monde »).

---

## 4. Ce que les designs doivent prévoir, et où le reste se range

Aucun design de P3 ni de P3c n'est encore écrit pour ces sujets : ce qui suit va à leurs
architectes comme conditions d'entrée.

- **`renderer.md` (P3)** : scène GPU à identifiant stable et deltas à l'instance ; culling GPU en
  deux passes sans lecture en retard ; description de vue commune ; visibility buffer 64 bits avec
  plan B ; classe de complexité par tuile ; **la frame réserve la place des cheveux (tampon de
  couches), de l'eau, du verre et du brouillard local** (DEC-065).
- **`eclairage.md` (P3)** : contrat OpenPBR + surensemble ; multi-diffusion et four blanc ;
  identifiant de matière 32 bits ; grille unique (opaque, translucide, décalques, brouillard) ;
  arbre au-delà d'un seuil ; LTC ; **aucun réservoir de choix de lumière conservé** (DEC-149) ; table
  de 2.15.
- **`niveaux-de-rendu.md` (P3)** : les cinq paliers de 2.15 comme départ ; bornes de brins,
  échantillons de peau, mode d'OIT en réglages (règle n° 4).
- **`image-finale.md` (P3c)** : OIT par palier, interaction avec l'upscaler, brouillard local sur
  le volume partagé, ordre eau/translucide (CL-14).
- **P3b** : aperçu de matière ; import OpenPBR à prévoir. **P4** : cuisson des brins (ordre
  aléatoire, bornes), cartes dérivées, tables de matière, décalques cuits. **P6b** : simulation des
  cheveux, animation de l'œil. **P6, P6c** : océan, rivières, pluie. **P8** : éditeur de
  matière, peigne de cheveux. **P8b** : chaque matière ramenée à ce que Trillion3D sait faire
  (étude web, vague 5). **P10** : brins dans l'arbre de rayons, verre tracé, peau par marche
  aléatoire.

## 5. Bancs de préparation (machine de mesure du moment ; un seul banc à la fois)

| Banc | Question | Mesure |
|---|---|---|
| B1 | culling GPU en deux passes contre variantes, 1 M d'instances | ms, compteurs, scène immobile |
| B2 | G-buffer en mémoire de tuile contre visibility buffer, GPU à tuiles | ms, bande passante |
| B3 | VB 64 bits contre deux écritures 32 bits ; un lancement par matière | ms, nombre de lancements |
| B4 | matière contre référence : sphères par famille, FLIP HDR, four blanc | erreur, énergie perdue, stabilité |
| B5 | peau et tissu : séparable à nous, échantillons 7/11/21, sheen LTC | ms, erreur FLIP, stabilité |
| B6 | cheveux : rastériseur logiciel borné, niveaux de brins, cartes | ms par passe et par palier, mémoire |
| B7 | transparence : WBOIT, MBOIT, voxels adaptatifs, mémoire de tuile | ms, mémoire, erreur contre tri exact |
| B8 | eau : FFT en cascades, reflets | ms, mémoire |
| B9 | décalques à grappes, 10 à 1000 | ms, plafond par cellule |
| B-lum | grappes, arbre, tirage par tuile sans réservoir, 100 à 100 000 lumières | ms, erreur, stabilité, mémoire |

Gagnant au sens de DEC-130 : le plus rapide au-delà du bruit à qualité égale ; pour B4, la
qualité d'abord.

## 6. Les dix recommandations les plus importantes

1. **OpenPBR comme contrat d'import, surensemble à nous en interne**, multi-diffusion compensée,
   test « four blanc » par lobe (2.1).
2. **Visibility buffer 64 bits classé par matière, plan B 32 bits, chemin mémoire de tuile**,
   classe de complexité par tuile (2.2).
3. **Scène GPU persistante, culling GPU en deux passes, une description de vue pour toutes les
   vues, aucune lecture en retard** (2.3).
4. **Grille de lumières unique + arbre de lumières à tirage par pixel, sans réservoir conservé** ;
   tirage par tuile en variante sans réservoir (2.4).
5. **Lumières surfaciques par LTC**, tables refaites par nous (2.5).
6. **Peau : diffusion séparable à nous ; profil de Burley évité** (brevet actif, 2.6).
7. **Cheveux : brins rastérisés en calcul, bornes dures réglables, troncature de brins, autoombrage
   cuit, cartes en repli, rien repris d'Unreal** (2.7).
8. **Verre et effets : OIT à voxels adaptatifs unifié avec le brouillard local, WBOIT en repli ;
   mouillé = vernis d'eau ; décalques à grappes** (2.10 à 2.13).
9. **Œil analytique à réfraction de calotte ; duvet par sheen LTC multi-diffusion** (2.8, 2.9).
10. **Banc de calibration permanent et table « capacité, chemin, repli » avec un palier par
    technique** (2.14, 2.15).

## 7. Changements proposés, spec par spec et chantier par chantier

- **`renderer-scene-et-culling.md`** : ajouter une exigence « une description de vue pour toutes les
  vues d'une image » ; répondre Q-1 (culling GPU hiérarchique), Q-3 (listes de dessins
  construites par le GPU), Q-6 (deux passes, pas de requêtes), Q-10 (vues non bornées, réglable) ;
  EX-10 : latence d'occlusion d'une image au plus.
- **`renderer-shading-et-eclairage.md`** : Q-1 oui, tout l'opaque par le visibility buffer, cheveux
  et verre par leurs tampons ; Q-2 identifiant 32 bits et classes ; Q-3 politique par palier ;
  Q-4 grille écran × profondeur ; Q-5 rien reconstruit si rien ne change ; ajouter lumières
  surfaciques, multi-diffusion, four blanc, décalques à grappes, un seul empaquetage ; § 15 : les
  parties « non lues » (modèles de shading, rect lights, IES, eau, cheveux, brouillard) sont
  couvertes par cette étude (question 5).
- **P3** : T-RND-3 devient « visibility buffer 64 bits avec plan B » ; T-RND-15 passe de SHOULD à
  MUST pour la compensation de multi-diffusion ; ajouter T-RND-20 (lumières surfaciques LTC).
- **P3c / nouveau chantier** : T-RND-17 (OIT) liste trois voies ; peau, cheveux, œil, tissu dans un
  chantier propre (question 1).
- **`docs/regles/03-techniques-de-pointe.md`** : au verrouillage, y inscrire les dix
  recommandations avec chantier et banc.
- **`etude-brevets-lumiere.md`** : ajouter à « à faire confirmer » US 9,659,404 (Disney), les
  tirages par tuile à réservoir, puis OIT, modèles de cheveux, sheen.

## 8. Questions pour le mainteneur (recommandation en premier)

1. **Où placer peau, cheveux, yeux, tissu ?** *Recommandation : un chantier « personnages »
   (P3d) entre P3c et P4, chaque matière avec son banc.* Autres : dans P3c ; dans P6b.
2. **OpenPBR en contrat d'import, notre modèle plus large en interne ?** *Oui.* Autre : modèle
   entièrement à nous, sans import.
3. **Cheveux : brins pour les héros, cartes en repli de palier ?** *Oui.* Autre : cartes d'abord,
   brins en P10.
4. **Peau : écarter le profil de Burley (brevet actif) et écrire le nôtre ?** *Oui ; le faire lire
   par un conseil si l'on veut un jour le modèle de Burley.*
5. **Lire chez Unreal les parties « non lues » des specs (rect lights, IES, eau, cheveux,
   brouillard) avant les designs ?** *Non : cette étude suffit ; ne lire que ce qu'un design
   demande.* Autre : un lecteur-spec les lit.
6. **Verre : OIT à voxels adaptatifs en principal, WBOIT en repli ?** *Oui, après le banc B7.*
7. **FLIP : notre version en Rust ou l'outil de NVIDIA hors ligne ?** *Notre version (BSD-3,
   texte publié) et l'outil en contrôle.*
8. **Adopter l'enveloppe 120 images par seconde (3.3) comme cible de design ?** *Oui, comme cible
   à valider par bancs, pas comme engagement.*

## 9. Sources principales

- OpenPBR 1.1.2 : https://academysoftwarefoundation.github.io/OpenPBR/ ; dépôt :
  https://github.com/AcademySoftwareFoundation/OpenPBR ; arXiv 2512.23696 ; MaterialX :
  https://github.com/AcademySoftwareFoundation/MaterialX
- Turquin (ILM, 2019) : https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf ;
  Fdez-Agüera, JCGT 2019 : https://www.jcgt.org/published/0008/01/03/paper.pdf ; EON : arXiv
  2410.18026 ; Zeltner et al., matières neuronales (SIGGRAPH 2024) :
  https://research.nvidia.com/labs/rtr/neural_appearance_models/
- Burns et Hunt, JCGT 2013 : https://jcgt.org/published/0002/02/04/paper.pdf ; Eidos-Montréal :
  https://eidosmontreal.com/news/deferred-next-gen-culling-and-rendering-for-dawn-engine/ ;
  The Forge 1.57 : https://github.com/ConfettiFX/The-Forge/releases/tag/v1.57 ; MJP :
  https://therealmjp.github.io/posts/bindless-texturing-for-deferred-rendering-and-decals ;
  Haar et Aaltonen : https://advances.realtimerendering.com/s2015/
- Olsson et al., HPG 2012 : http://www.cse.chalmers.se/~uffe/clustered_shading_preprint.pdf ;
  Conty et Kulla : https://fpsunflower.github.io/ckulla/data/many-lights-hpg2018.pdf ; Moreau et
  al. : https://cdn.pharr.org/dynamic-manylight.pdf ; Yuksel :
  https://www.cemyuksel.com/research/stochasticlightcuts ; HypeHype :
  https://www.advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf ;
  LTC : https://www.advances.realtimerendering.com/s2016/s2016_ltc_rnd.pdf ; sheen LTC :
  https://github.com/tizian/ltc-sheen
- Jimenez et al. : https://iryoku.com/separable-sss/ ; Golubev (Unity) :
  https://www.advances.realtimerendering.com/s2018/Efficient%20screen%20space%20subsurface%20scattering%20Siggraph%202018.pdf ;
  brevet : https://patents.google.com/patent/US9659404
- Chiang et al. : https://diglib.eg.org/handle/10.1111/cgf12830 ; Kulikov (SIGGRAPH 2025) :
  https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf ;
  Kulikov et Choi (Vulkanised 2026) :
  https://vulkan.org/user/pages/09.events/vulkanised-2026/1145-Jiho-Choi-NVIDIA%201.pdf ;
  Lipp et al. : https://arxiv.org/abs/2607.04230
- Unity, œil : https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@13.1/manual/eye-shader.html ;
  Animal Logic : https://animallogic.com/wp-content/uploads/2024/08/Eye_Refraction_Siggraph_Submission_.pdf
- Rare, SIGGRAPH 2018 : https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf ;
  Lagarde : https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/
- WBOIT : https://www.jcgt.org/published/0002/02/09/paper.pdf ; MBOIT :
  https://momentsingraphics.de/I3D2018.html ; AVBOIT :
  https://www.advances.realtimerendering.com/s2025/content/AVBOIT_SIG2025_MDROBOT-final.pdf ;
  Hillaire : https://www.ea.com/frostbite/news/physically-based-unified-volumetric-rendering-in-frostbite
- FLIP : https://github.com/NVlabs/flip ; capacités de Metal : https://developer.apple.com/metal/capabilities/
- Dépôt : `etude-rendu.md`, `etude-brevets-lumiere.md`, les deux specs, `P3-renderer.md`,
  `P3c-image-complete.md`.

## 10. Ce qui n'est pas vérifié

- **Aucun chiffre ne vient de notre moteur** ; tous les ms viennent d'autres jeux, contenus et
  matériels, nommés ; aucun n'a été reproduit.
- **Limite du moteur de recherche** atteinte en cours de travail : yeux (une page Unity, un exposé
  Animal Logic), eau (un texte de deux pages sans ms), tissu, brouillard local (résumé de page,
  aucun ms), décalques (un seul blog) reposent sur peu de sources ; *Horizon Forbidden West* et
  les présentations antérieures à 2025 ne sont pas lus en entier.
- **Brevets** : seul celui de Disney sur la diffusion normalisée a été trouvé (statut lu dans un
  résumé ; page directe en 503). Rien de cherché pour OpenPBR, les compensations, les modèles de
  cheveux, le sheen LTC, les OIT (AVBOIT compris), le tirage par tuile de HypeHype, la primitive
  LSS. **Pas un avis juridique.**
- **Licences non lues** : tables LTC de Heitz, code de sheen de Zeltner, code de MBOIT, code de la
  diffusion séparable, pbrt, Mitsuba, Cycles.
- **Capacités hors Apple** (D3D12, Vulkan, Adreno, PlayStation) : de mémoire.
- **Tirés d'un résumé de recherche et non du texte** : 0,39 ms de la diffusion séparable sur PS4 ;
  « environ quatre fois plus rapide » de Lipp et al. ; le contenu de la présentation de
  Guerrilla ; les remarques d'Adreno de 2026.
- **Moreau et al.** : « sous 1 ms » et « 16,1 ms » lus dans le texte ; tables non relues ligne à ligne.
- **L'enveloppe de 3.3** est une proposition, pas une mesure.
