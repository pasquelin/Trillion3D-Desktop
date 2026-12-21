# Spec — Upscaling temporel (TSR) et point d'insertion des upscalers tiers

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 (relecture : passes et shaders lus en entier, points ouverts levés) |
| **Modules de l'app de référence parcourus** | Renderer, Engine, RenderCore, greffon de profondeur de champ par accumulation (exemple d'upscaler tiers), configuration de scalabilité et d'informations de plateforme |
| **Design associé** | `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit l'upscaling temporel de l'app de référence, appelé Temporal Super Resolution (TSR) :
la séquence de décalage sous-pixel (jitter) imposée au rendu, les vecteurs de mouvement
et la profondeur dont il dépend, la façon dont il traite la translucidité et
l'exposition, l'historique qu'il entretient, ses critères de rejet et ses heuristiques
anti-scintillement, ses niveaux de qualité, le rapport de résolution (statique et
dynamique) qui le pilote, l'invalidation de l'historique, et l'interface offerte aux
upscalers tiers (temporels et spatiaux). Elle décrit aussi ce que l'upscaling impose à
l'ordre des passes du reste de la frame.

Hors périmètre, couvert ailleurs : la présentation et la latence, y compris le moment où
l'événement de résolution dynamique est émis dans la boucle de frame
(`presentation-et-latence`) ; le shading et l'éclairage (`renderer-shading-et-eclairage`) ;
le graphe de rendu en général (`render-graph`) ; les shaders et leurs permutations en
général (`shaders-et-pipelines`). L'ancien anti-crénelage temporel de génération
précédente est ignoré (legacy), sauf comme élément de comparaison. Les cibles sont
macOS/Metal, puis Windows/D3D12, puis Linux/Vulkan ; consoles, mobiles, D3D11, OpenGL et
XR sont ignorés.

## 2. Rôle du système

L'upscaling temporel permet de rendre la scène à une résolution inférieure à celle de
l'écran et de reconstituer une image pleine résolution stable en accumulant les images
précédentes. Responsabilités :

1. Imposer au rendu une séquence de décalages sous-pixel, et compenser ce décalage dans
   les textures utilisées (biais de mip).
2. Exiger des passes amont une profondeur et des vecteurs de mouvement cohérents avec ce
   décalage.
3. Accumuler une image à résolution de sortie (voire supérieure) à partir d'échantillons
   de rendu décalés, en reprojetant l'historique avec les vecteurs.
4. Décider, pixel par pixel, ce qui est valide dans l'historique : rejeter, écrêter,
   relâcher, ou ressusciter une image ancienne.
5. Stabiliser l'image : scintillement de moiré, géométrie fine, translucidité.
6. Fournir à la suite du post-traitement une copie réduite de l'image (une seule : demi,
   quart ou huitième de résolution, selon ce que le bloom et l'exposition demandent), ou le
   premier niveau de mip pour le flou de mouvement, pour éviter de les recalculer.
7. Exposer un point d'insertion remplaçable par un upscaler tiers, avec une obligation de
   résultat et un contrat d'historique.
8. Coopérer avec la résolution dynamique : borner la plage de résolution et subir ses
   changements.
9. Se désactiver ou se dégrader proprement (repli sur un upscale spatial) quand les
   conditions ne sont pas réunies.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Temporal Super Resolution (TSR) | upscaler temporel de référence du moteur | remplace l'ancien anti-crénelage temporel pour tout rendu de qualité |
| Screen percentage / fraction de résolution | rapport entre résolution de rendu et résolution de sortie | « primaire » ; la fraction « secondaire » est un second rapport appliqué en tout dernier |
| Résolution dynamique | boucle de rétroaction ajustant la fraction primaire selon le temps GPU | budgets multiples possibles, seul le primaire est lu ici |
| Jitter | décalage sous-pixel du centre d'échantillonnage, variable par frame | exprimé en pixels de rendu, dans [-0,5 ; +0,5] avec TSR |
| Vecteur de mouvement (velocity) | déplacement écran d'un pixel entre la frame précédente et la courante, plus un delta de profondeur | n'est écrit que pour les objets qui bougent |
| Historique | état conservé d'une frame à l'autre par l'upscaler | opaque pour un upscaler tiers |
| Guide | version basse fréquence de l'historique à la résolution de rendu | sert au rejet et à la détection de scintillement |
| Rejet (rejection) | décision de ne pas faire confiance à l'historique en un pixel | par différence de shading, par désocclusion, par sortie d'écran |
| Résurrection | réutilisation d'une image ancienne conservée à intervalle, quand elle correspond mieux que la précédente | expérimentale ; éteinte dans le code, mais allumée par la configuration livrée dès le niveau de qualité moyen, donc active au niveau par défaut (Epic) |
| Coupure de caméra | invalidation volontaire de tout l'historique | signal explicite ou détection automatique |
| Pré-exposition | facteur d'exposition déjà appliqué à la couleur de scène | issu de l'exposition adaptée de la frame précédente |
| Separate Translucency | translucidité rendue dans une cible à part, composée après la profondeur de champ | dans TSR, composée par l'upscaler lui-même |
| Moiré | oscillation d'un motif fin quand la grille de rendu se décale | cible de l'heuristique anti-scintillement |
| Interface d'extension de vue (view extension) | point d'enregistrement de plugins sur la famille de vues | c'est par là qu'un upscaler tiers s'installe |

## 4. Flux de bout en bout

### Flux principal : une frame avec TSR et résolution dynamique active

1. **Thread de jeu, début de frame.** La résolution dynamique reçoit son événement de
   début de frame. Le moteur décide si elle est active (mode choisi, réglage utilisateur,
   pas en pause, un seul jeu en éditeur). Si oui, elle installe sur la famille de vues
   principale un pilote de fraction de résolution ; sinon un pilote statique est créé à
   partir des réglages (fraction manuelle, ou calculée à partir de la résolution
   d'affichage ou de l'échelle DPI, avec bornes en pixels).
2. **Thread de jeu, construction de la vue.** La méthode d'anti-crénelage est choisie. Si
   TSR est demandé mais que le rendu n'est pas en temps réel, que le drapeau temporel est
   éteint, que la plateforme ne le supporte pas ou qu'il n'y a pas d'état de vue, la vue
   retombe sur un anti-crénelage spatial ou aucun. Avec TSR, la méthode d'échelle
   primaire devient « temporelle ». Les extensions de vue actives sont ensuite appelées
   dans l'ordre de priorité ; c'est là, et pas avant, qu'un upscaler tiers peut se poser
   sur la famille.
3. **Fork des interfaces.** Au moment de créer le rendu de la famille, le pilote de
   résolution, l'upscaler temporel tiers et les upscalers spatiaux tiers sont dupliqués
   (« fork ») côté jeu, chacun étant lié à la famille copiée pour le thread de rendu.
4. **Thread de rendu, rectangles de vue.** Si un upscaler temporel tiers existe, ses
   bornes de fraction (minimale et maximale) sont transmises à l'état de résolution
   dynamique qui y borne sa décision. Le renderer lit alors la fraction courante et sa
   borne supérieure, vérifie qu'elles sont cohérentes (fraction ≤ borne ; égale à 1 si le
   drapeau de mise à l'échelle est éteint), puis calcule la taille de rendu par arrondi
   par excès, aligne l'origine sur 8 pixels et ramène toutes les vues en haut à gauche.
   Un rectangle de borne supérieure est aussi calculé : il dimensionne les cibles pour
   éviter de les réallouer à chaque changement de fraction.
5. **Jitter.** Pour chaque vue avec accumulation temporelle, l'indice dans la séquence
   est avancé (remis à zéro sur coupure de caméra ou fin de séquence), l'échantillon
   sous-pixel est tiré dans une séquence à faible discrépance en base 2 et 3 (indice + 1),
   recentré dans [-0,5 ; +0,5], converti en décalage de la matrice de projection. La
   projection non décalée est conservée à côté. Longueur de la séquence avec TSR : 8
   échantillons de base, multipliés par max(1 ; 1/fraction²) et arrondis, puis portés au
   premier nombre premier supérieur ou égal (la recherche part du rang max(4 ; (n-1)/5) dans
   la table des nombres premiers). Exemples de lecture : 11 à 100 % ; 13 à 80 % ; 19 à 67 % ;
   37 à 50 % ; 73 à 33 %. Le nombre premier évite la cohérence avec les autres signaux
   pseudo-aléatoires qui ont des périodes en puissances de deux. Le biais de mip automatique
   de la vue vaut -max(-log2(fraction) ; 0) + décalage (défaut du code : -0,3), plancher -2,
   borné à [-4 ; +4].
6. **Vitesse et profondeur.** Les objets qui se sont déplacés (ou dont le matériau
   déclare une animation de pixel, un décalage de sommet à vitesse, une réactivité
   temporelle ou un décalage de vecteur) écrivent leur vecteur de mouvement dans une
   cible dédiée, pendant la pré-passe de profondeur, pendant la passe de base ou juste après elle, selon la configuration. Les
   pixels non écrits sont traités plus tard comme statiques : leur vitesse est recalculée
   à partir de la profondeur et du déplacement de la caméra.
7. **Éclairage.** La scène est éclairée à la résolution de rendu. Juste avant que la
   translucidité ne soit dessinée (et après l'eau à couche unique pour la couverture),
   deux mesures utiles à TSR sont prises sur la couleur de scène : la luminance pour
   l'anti-scintillement, et la couverture de géométrie fine si elle est activée.
8. **Translucidité.** Les matériaux translucides qui le demandent écrivent aussi une
   vitesse et une profondeur, soit juste après le rendu translucide, soit plus tôt (après
   l'éclairage différé, après la reconstruction des nuages — position par défaut — ou en
   début de translucidité) pour laisser TSR démarrer en calcul asynchrone. Dans la
   variante anticipée, la profondeur de scène vue plus tard est celle de la passe de
   vitesse translucide, le stencil d'origine étant conservé à part.
9. **Post-traitement jusqu'à l'upscale.** La profondeur de champ est appliquée à la
   résolution de rendu. La translucidité d'après profondeur de champ est conservée dans
   une cible séparée si TSR est actif ; sinon elle est déjà composée dans la couleur.
10. **TSR : passes, dans l'ordre.** Toutes sont des calculs. Les trois premières lectures
    de l'image (luminance, couverture) ont déjà eu lieu à l'étape 7.
    a. Nettoyage de la texture atomique de l'image précédente (calcul asynchrone dès le
       niveau 1).
    b. Dilatation de la vitesse (tuile 8×8 ; tuile du flou de mouvement si celui-ci est actif) :
       voisinage 3×3 de profondeur, plus proche voisin retenu seulement sur un bord de
       profondeur (écart supérieur au quart de la différence des voisins opposés et à l'erreur
       d'un pixel), vitesse du plus proche voisin, bord de reprojection, erreur de profondeur
       (8 bits relatifs à la taille d'un pixel), masque « en mouvement » (seulement si
       l'anti-scintillement est actif), champ de reprojection (jacobien 2×2 et frontière
       anti-crénelée par la profondeur, seulement si le champ est actif et si l'écart entre
       vitesse propre et vitesse dilatée dépasse un seuil), aplatissement des vecteurs pour le
       flou de mouvement, et dispersion atomique du plus proche occulteur vers l'image précédente
       (profondeur, vitesse de remplissage de trou sur 18 bits).
    c. Reprojection du guide de l'historique (tuile 8×8) : lecture bicubique (Catmull-Rom) du
       guide précédent, correction de pré-exposition, détection de sortie d'écran, de
       désocclusion par parallaxe (comparaison avec la profondeur dispersée), d'animation de
       pixel, remplissage de trou par la vitesse dispersée ; mêmes opérations pour l'image
       ressuscitée, le moiré (avec un léger bruit de position) et la couverture.
    d. Si la détection de géométrie fine est active : détection (tuile 32×32 avec
       recouvrement) puis ajustement des poids de relâchement (tuile 32×32 sans recouvrement).
    e. Rejet par analyse de shading (tuile 32×32 avec recouvrement de 3 pixels, soit 26×26
       pixels utiles) : composition de la translucidité floutée avec la couleur, conversion dans
       un espace perceptuel peu coûteux, puis chaîne fixe d'opérateurs 3×3 (flou, variation
       totale, minimum et maximum, médiane) qui bâtit une boîte autour de l'entrée floutée,
       élargie par l'erreur de quantification de l'écran et par la variation totale, et mesure
       de combien l'historique flou sort de cette boîte (un rejet continu de 0 à 1) ; analyse
       du moiré ; essai de l'image ressuscitée si elle semble plus proche et si le rejet est
       assez fort ; mise à jour du guide ; sorties : couleur composée, luminance en 8 bits,
       masque de crénelage, rejet. Aucun réseau appris, aucune variance de couleur : la boîte
       vient de minima et maxima.
    f. Anti-crénelage spatial des pixels rejetés (tuile 8×8, qualité 1 ou 2).
    g. Mise à jour de l'historique (tuile 8×8 sur la taille d'historique) : lecture bicubique
       de l'historique, boîte min/max de 5 voisins d'entrée, mélange pondéré par la tonalité,
       noyau d'upscale, validité sur 8 bits (voir §7).
    h. Réduction de l'historique à la résolution de sortie par filtre Mitchell-Netravali
       (B=C=1/3), seulement si l'historique dépasse 100 % ; avec un historique à exactement
       200 %, une variante à opérations d'onde.
    Les passes b à d s'enchaînent au niveau d'asynchronisme 2 (défaut) ; e à h seulement au
    niveau 3. Le niveau 0 garde tout sur la file graphique.
11. **Extraction.** L'historique (couleur, métadonnée, guide, moiré, couverture, matrices
    de vue, pré-expositions, rectangles) est extrait du graphe vers l'état de la vue,
    seulement si cet état n'est pas en lecture seule. La couleur de sortie est aussi
    mémorisée pour la réflexion en espace écran de la frame suivante.
12. **Suite du post-traitement.** Flou de mouvement (qui réutilise l'aplatissement des
    vecteurs produit par TSR et le niveau de mip), translucidité d'après flou de
    mouvement, bloom et exposition (qui utilisent la copie réduite de TSR quand elle existe : voir §5),
    matériaux de post-traitement, étalonnage tonal. Si la méthode d'échelle primaire n'était pas
    temporelle, un upscale spatial intervient en fin de chaîne ; un upscale secondaire
    optionnel est le tout dernier pas.
13. **Thread de jeu, fin de frame.** L'événement de fin de résolution dynamique part. Les
    temps GPU de frames passées, quand ils sont disponibles, alimentent l'historique de
    l'heuristique, qui recalcule la fraction pour une frame ultérieure.

### Flux d'une frame avec upscaler tiers

Mêmes étapes 1 à 9, avec deux différences : la translucidité d'après profondeur de champ
est déjà fusionnée dans la couleur, et aucun masque de rejet n'est produit. À l'étape 10,
le renderer fabrique les entrées (rectangle de sortie à l'origine, de taille secondaire ;
jitter ; pré-exposition ; couleur après profondeur de champ et avant flou de mouvement ;
profondeur ; vitesse ; texture 1×1 d'exposition ; historique précédent, uniquement si son
identité est celle de l'upscaler courant) et appelle l'upscaler, qui doit ajouter ses
passes au graphe, renvoyer une image dont le rectangle est exactement le rectangle de
sortie, et un nouvel historique de même identité. Le renderer vérifie ces conditions
(échec dur), sauve l'historique si l'état n'est pas en lecture seule et mémorise la sortie
pour la réflexion en espace écran. Les copies réduites seront ensuite produites par le
chemin général du post-traitement, faute d'être fournies.

### Flux « rien ne change » et chemin de dégradation

Scène et caméra fixes : le jitter change à chaque frame, donc TSR travaille intégralement.
En pause (monde arrêté), l'état de vue passe en lecture seule : l'indice de jitter et
l'historique ne bougent plus, mais les passes de TSR tournent. Si l'anti-crénelage
temporel est refusé pour la frame (visualisation de buffer, pas d'état de vue, pas de
post-traitement), la méthode d'échelle bascule sur l'upscale spatial et TSR est contourné.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Séquence de jitter et son indice | état de vue, renderer | par frame | longueur d'au moins 11 avec TSR, plus grande à basse résolution |
| entrée | Couleur de scène linéaire, pré-exposée, après profondeur de champ, avant flou de mouvement | éclairage, post-traitement | par frame | résolution de rendu |
| entrée | Profondeur de scène | pré-passe | par frame | même rectangle que la couleur |
| entrée | Vecteurs de mouvement (objets mobiles seulement) | passes de vitesse | par frame | encodent aussi les bits d'animation de pixel et de réactivité |
| entrée | Cible de translucidité séparée (couleur et transmittance) | rendu translucide | par frame | TSR seulement |
| entrée | Luminance mesurée avant translucidité et couverture de géométrie fine | pré-translucidité | par frame | optionnelles |
| entrée | Pré-exposition courante et précédente, texture d'exposition | exposition automatique | par frame | exposition de la frame précédente |
| entrée | Table de déformation d'objectif | post-traitement | par frame | optionnelle, TSR seulement |
| entrée | Fraction de résolution et bornes | pilote de résolution (statique ou dynamique) | par frame | bornée par l'upscaler |
| entrée | Signal de coupure de caméra, états de pause | jeu, vue | par frame | voir invalidation |
| sortie | Couleur pleine résolution | post-traitement aval | par frame | rectangle à l'origine |
| sortie | Une seule copie réduite (1/2, 1/4 ou 1/8) ou le premier mip pour le flou de mouvement | bloom, exposition, flou | par frame | TSR seulement ; voir ci-dessous |
| sortie | Aplatissement des vecteurs pour le flou de mouvement | flou de mouvement | par frame | TSR seulement |
| sortie | Historique (état de vue) | frame suivante | par frame | écrit sauf lecture seule |
| sortie | Image de sortie mémorisée | réflexions écran | par frame | même chemin pour TSR et tiers |
| interface | Upscaler temporel tiers : ajouter des passes, nom d'identité, bornes de fraction, copie par famille | extensions de vue | à la création de la famille | une seule instance par famille |
| interface | Upscaler spatial tiers (primaire, secondaire) | extensions de vue | par frame | primaire exclusif du temporel |
| interface | Pilote de résolution (bornes haute et courante, copie par famille) | résolution dynamique, éditeur | par frame | peut être remplacé |
| interface | État de résolution dynamique (activer, réinitialiser, événements, bornes) | boucle de frame, moteur | par frame | heuristique remplaçable |

Précisions sur les copies réduites. Le flou de mouvement, s'il est actif, reçoit le premier
mip de la sortie (calculé seulement si le monde n'est pas en coupure de caméra ou de
transformations) ; sinon, et seulement s'il n'y a ni flou de mouvement ni chaîne de
matériaux avant le bloom, et que la qualité de réduction est la plus basse (défaut), TSR
écrit une seule copie : la demi-résolution par défaut, la quart ou la huitième si le
réglage de quart de résolution le demande. Les autres copies sont recalculées après coup par
des passes de réduction du post-traitement. Avec un historique supérieur à 100 %, TSR ne
sait produire que la demi-résolution ; quart et huitième sont alors refaits ensuite. Quand
un tiers remplace TSR, aucune copie n'est fournie.

## 6. Modèle d'exécution

**Thread de jeu.** Il choisit la méthode d'anti-crénelage et le pilote de résolution,
émet les événements de début et de fin de frame de la résolution dynamique, appelle les
extensions de vue (qui posent les upscalers) et duplique les interfaces par famille. Les
événements sont strictement ordonnés ; un redessin sans événement de début (changement de
taille de fenêtre) est ignoré par l'heuristique.

**Thread de rendu.** Il lit la fraction de résolution, prépare les rectangles, calcule le
jitter, rend les passes de vitesse, appelle l'upscaler, extrait l'historique et fait
avancer l'heuristique de résolution (les mesures de temps GPU arrivent avec retard et sont
consommées au début de la frame suivante qui les voit). L'historique appartient à l'état de
vue côté rendu ; l'upscaler tiers n'en détient que l'objet opaque compté en références.

**GPU.** Toutes les passes TSR sont des calculs. Quatre niveaux d'utilisation du calcul
asynchrone existent : 0 aucun ; 1 seulement le nettoyage et la dispersion de profondeur
(indépendants) ; 2 (défaut du code) aussi les passes qui ne dépendent que de la profondeur
et de la vitesse (dilatation, reprojection du guide, géométrie fine, mesure de couverture),
qui peuvent recouvrir la translucidité ou la profondeur de champ ; 3 toutes. Ces niveaux
ne comptent que si la plateforme déclare un calcul asynchrone efficace. Le chemin critique
(rejet, anti-crénelage, mise à jour, réduction) reste sur la file graphique tant que le
niveau n'est pas 3. La passe de rejet enchaîne ses opérateurs 3×3 dans une seule tuile de
32×32 sans retour en mémoire vidéo, avec un recouvrement de 3 pixels par côté (réglable
de 3 à 15) pour masquer la corruption des bords : les groupes ne produisent que 26×26
pixels utiles, soit environ 1,5 fois le travail de convolution des pixels visibles. Les
passes de rejet, de géométrie fine et de réduction ont des variantes à opérations d'onde
(voir TSR-F4).

**Ce qui ne peut pas être parallèle.** Les passes de TSR sont une chaîne : chacune dépend
de la précédente ; seul l'ensemble amont (nettoyage, dilatation) peut recouvrir la
translucidité ou la profondeur de champ. La mise à jour de l'historique de frame N dépend
de l'historique N-1 : aucun pipelining entre frames n'est possible pour un même état de
vue. L'heuristique de résolution dynamique reçoit un temps GPU avec retard.

## 7. Mémoire

Allocations (constats de lecture ; les tailles chiffrées sont un calcul à partir des
formats, pas une mesure). Le niveau de qualité par défaut est Epic (3) : les valeurs du
code et celles de la configuration livrée sont distinguées.

- **Historique, par vue, persistant.**
  - Couleur : tableau de tranches à la résolution d'historique (réglage 100 à 200 % de la
    sortie ; code 100, configuration livrée 100 aux niveaux 0 à 2, 200 aux niveaux Epic et
    Cinématique), en 11-11-10 bits (code et configuration livrée, sauf Cinématique) ou en
    flottant 16 bits par canal avec alpha (le format réduit est interdit avec alpha).
  - Métadonnée : une tranche 8 bits (validité, soit l'inverse du nombre d'échantillons
    accumulés), même résolution.
  - Guide : un tableau 10-10-10-2 bits (flottant 16 bits avec alpha, deux tranches par
    image) à la résolution de rendu maximale ; il porte la couleur basse fréquence et
    l'incertitude.
  - Moiré : une texture 8 bits ×4 canaux, une tranche, résolution de rendu maximale
    (extraite seulement si l'anti-scintillement est actif).
  - Couverture : une texture 8 bits, une tranche (extraite seulement si la géométrie fine est
    active).
  - Nombre d'images stockées : 1 sans résurrection ; avec résurrection, 2 transitoires plus
    les persistantes (2 par défaut, nombre pair), soit 4, plafonné par le nombre maximal de
    couches d'un tableau. La couleur, la métadonnée et le guide ont chacun une tranche par
    image stockée. Une persistante est écrite toutes les 31 images par défaut (nombre
    impair).
  - Ordres de grandeur, à 3840×2160 de sortie, niveau Epic, rendu à 67 % : environ 740 Mo
    avec résurrection (couleur 531 Mo, métadonnée 133 Mo, guide 60 Mo, moiré 15 Mo,
    couverture 4 Mo) ; environ 200 Mo sans. Le niveau Cinématique double la couleur (format
    16 bits).
- **Plafond.** La taille de l'historique est limitée par la dimension maximale de texture ;
  elle est aussi limitée par la taille maximale d'une ressource de 4 Go moins 64 Ko, testée
  avec 8 octets par texel × nombre de tranches ; dépassement : retour à 100 % (la limite
  tombe vers 8192×4096 de sortie à 200 % avec 4 images).
- **Dimensionnement par borne haute.** Les cibles de guide, de moiré et de couverture sont
  dimensionnées sur la résolution de rendu maximale possible (fraction haute du pilote ×
  fraction secondaire × surbalayage), quantifiée, pour que la résolution dynamique ne force
  pas de réallocation. En éditeur hors capture de scène, l'étendue de l'historique et de la
  sortie est aussi relevée à celle de l'entrée pour absorber les changements de taille de
  fenêtre ; les captures de scène ne sont pas élargies (économie de 1 Go signalée dans le
  code pour des captures cubiques).
- **Intermédiaires par frame** (dans le graphe de rendu, à la résolution de rendu sauf
  mention) : profondeur la plus proche (16 bits flottants, doublée en 16+16 si la résurrection
  est possible, 32 bits en projection orthographique) ; tableau 8 bits de 3 ou 4 couches
  (masque de dilatation, erreur de profondeur, masque « en mouvement » si
  l'anti-scintillement est actif, géométrie fine) ; vecteur de reprojection (32 bits entier,
  une couche ; quatre couches avec le champ de reprojection) ; texture atomique de
  profondeur (32 bits entier ; deux couches en orthographique) ; masque de décimation
  (2×8 bits) ; guide reprojeté (une ou deux images) ; moiré et couverture reprojetés si
  actifs ; couleur composée (11-11-10 ou 16 bits) ; luminance après étalonnage tonal (8 bits) ;
  rejet (4×8 bits) ; masque de crénelage (8 bits) et résultat de crénelage (2×8 bits) ;
  luminance d'anti-scintillement (8 bits, 1 ou 2 couches) ; sortie à la résolution de sortie
  quand l'historique dépasse 100 % ; textures d'aplatissement de vitesse pour le flou
  (11-11-10 bits, ou 4×32 bits en orthographique, plus un tableau par direction de flou à
  taille de tuile). Des couches de débogage 16 bits ×4 existent en
  développement seulement.
- **Vitesse.** Cible 16 bits par canal, deux canaux sans profondeur, quatre avec. Les
  pixels non écrits restent à la valeur d'effacement, qui signifie « pas de vitesse ».
- **Objets de vitesse par primitive.** Une table de transformations précédentes par
  composant, purgée toutes les 100 frames pour les composants inutilisés depuis plus de
  10 frames ; la scène GPU reçoit une mise à jour forcée la frame après un déplacement
  pour transmettre la transformation précédente.
- **Biais de mip.** Chaque valeur distincte du biais de mip crée un état d'échantillonneur ;
  le renderer en garde un en cache par vue, mais en change à chaque variation de fraction
  si la quantification est fine (par défaut : 1024 pas sur [-4 ; +4]).
- **Historique tiers.** Objet compté en références, de taille déclarée (utile au suivi de
  mémoire GPU). Une extension minimale peut déclarer une taille nulle.
- **Compilation.** Pour les passes à opérations d'onde, seule la variante qui correspond
  au matériel et à la configuration détectés est demandée à l'avance ; voir TSR-F4.

Indirections : l'état de vue contient l'historique par référence de cible poolée ; le
passage au graphe passe par des enregistrements et extractions externes. Aucune allocation
mémoire CPU notable par frame hors du graphe, mais la création de cibles et de
paramètres de passe est faite à chaque frame.

## 8. Invariants

- **INV-1.** Le jitter est exprimé en pixels de rendu et appliqué à la projection ; la
  projection sans jitter est conservée, et les vecteurs de mouvement sont calculés en
  retranchant le jitter de la frame courante et celui de la précédente.
- **INV-2.** Couleur, profondeur et vitesse remises à l'upscaler partagent un même
  rectangle de rendu, de taille arrondie par excès et d'origine alignée sur 8 pixels.
- **INV-3.** Le rectangle de sortie de l'upscaler démarre à l'origine et a exactement la
  taille secondaire de la vue ; un résultat dont le rectangle diffère est un échec.
- **INV-4.** La fraction de résolution ne dépasse jamais sa borne haute annoncée ; elle
  vaut 1 si la mise à l'échelle est désactivée. Une violation est une erreur dure, pas un
  rendu dégradé.
- **INV-5.** L'upscaling temporel exige un anti-crénelage cumulatif et un état de vue ;
  sans eux, la méthode primaire redevient spatiale.
- **INV-6.** Une famille de vues a au plus un upscaler temporel et, par emplacement, au
  plus un upscaler spatial ; un upscaler spatial primaire et un upscaler temporel ne
  coexistent pas ; les upscalers sont posés au plus tôt pendant l'appel des extensions de
  vue.
- **INV-7.** Un historique n'est jamais donné à un upscaler dont l'identité diffère de la
  sienne.
- **INV-8.** La couleur remise à l'upscaler est linéaire, pré-exposée, antérieure au flou
  de mouvement, au bloom et à l'étalonnage.
- **INV-9.** L'état de vue en lecture seule (pause, gel des historiques) n'écrit ni
  historique, ni indice de jitter.
- **INV-10.** Une vitesse nulle encodée signifie « absence de vitesse », jamais « vitesse
  nulle réelle » ; la valeur de vitesse nulle réelle est donc représentée autrement.
- **INV-11.** Les événements de début et de fin de résolution dynamique alternent
  strictement, une fois par frame rendue.
- **INV-12.** Un changement de fraction de résolution ne survient pas plus souvent qu'une
  fois toutes les huit frames, sauf en situation de panique hors budget.

## 9. Cas limites et pièges

- **CL-1. Première frame d'une vue.** Aucun historique valide : TSR traite le tout comme
  une coupure de caméra, remplace l'historique précédent par un historique noir, et
  démarre à un échantillon accumulé. Le rendu est donc au plus net de l'entrée (flou
  spatial de rejet), pas de l'upscale temporel.
- **CL-2. Coupure de caméra explicite.** Remet l'indice de jitter à zéro, supprime les
  vecteurs de mouvement de cette frame (aucune vitesse n'est rendue pour les objets,
  sauf si une transformation précédente est fournie), invalide l'historique de TSR, la
  résurrection et diverses autres accumulations (nuages volumétriques, brouillard, flou de
  mouvement).
- **CL-3. Téléportation sans signal.** Un déplacement de caméra supérieur à environ 75°
  ou à 10 000 cm entre deux frames est détecté et traité en coupure : l'état précédent de
  la vue est remplacé par un état minimal. Ce n'est pas le même chemin que la coupure
  explicite (le signal de coupure du jeu reste faux) mais l'historique est bien perdu.
  Un téléport en deçà de ces seuils fabrique des vecteurs de grande amplitude, de la
  désocclusion massive et du fantôme.
- **CL-4. Changement d'origine du monde.** Les matrices de la frame précédente sont
  décalées pour absorber le réancrage ; sans cela, tout le décor passerait pour mobile.
- **CL-5. Changement de résolution de sortie.** L'historique reste valide (la reprojection
  utilise les rectangles stockés) mais la résurrection est abandonnée quand étendue,
  format, période ou nombre de couches changent.
- **CL-6. Changement de fraction dynamique.** Le nombre d'échantillons de la séquence de
  jitter dépend de la fraction (plus de pixels de sortie à couvrir à basse résolution) :
  chaque changement perturbe la séquence en cours ; c'est la raison de la période minimale
  de huit frames. Le biais de mip change aussi, avec ses états d'échantillonneur.
- **CL-7. Changement de format de l'historique.** Activer ou désactiver le canal alpha ou
  le suivi du moiré modifie les « bits de format » et force une coupure interne.
- **CL-8. Pause.** Historique et jitter figés, mais les passes tournent : coût identique,
  gain nul.
- **CL-9. Objets sans vitesse.** Un objet qui bouge sans écrire de vitesse (trop petit à
  l'écran selon le seuil lié au flou de mouvement, matériau qui déplace des sommets sans
  le déclarer, décalage animé dans le pixel shader) laisse un fantôme ; l'heuristique
  anti-scintillement peut même amplifier ce fantôme en prenant le pixel pour du moiré.
  Le seuil de taille d'écran pour émettre une vitesse est piloté par un réglage du flou
  de mouvement (défaut du code : 0, donc aucun objet n'est écarté ; un volume de
  post-traitement peut le relever, et il est alors mis à l'échelle de la distance des
  niveaux de détail). Un objet statique n'écrit jamais de vitesse (il est traité comme
  fond), sauf si l'on inclut explicitement les objets stationnaires ; un objet qui a bougé
  l'écrit si sa transformation diffère de la précédente de plus de 1e-4.
- **CL-10. Translucidité sans vitesse.** Une surface translucide n'a de vitesse que si
  son matériau le demande ; sinon l'historique du fond est reprojeté avec la vitesse du
  fond, et la translucidité traîne. La vitesse translucide n'est écrite que là où la
  profondeur translucide est devant l'opaque.
- **CL-11. Eau à couche unique.** Elle peut écrire sa vitesse après les positions où la
  passe de vitesse de translucidité anticipée pourrait être lancée ; dans ce cas,
  l'anticipation est repoussée au plus tard pour que TSR voie des vecteurs complets.
- **CL-12. Exposition.** Un changement brutal d'exposition rend l'historique faux :
  l'historique est corrigé par le rapport entre pré-exposition courante et stockée ; la
  correction d'un upscaler tiers incombe à celui-ci, qui reçoit la pré-exposition et la
  texture d'exposition.
- **CL-13. Orthographique.** Profondeur et vitesse utilisent des formats pleine précision ;
  les chemins de calcul perspective et orthographique diffèrent.
- **CL-14. Canal alpha.** Le support du canal alpha (rendu composité) augmente
  la mémoire, interdit le format réduit et bascule vers des permutations en précision
  pleine.
- **CL-15. Captures de scène, réflexions planaires, rendu multi-vues.** Chaque joueur local
  (et chaque œil en stéréo sans état externe) possède son propre état de vue, donc son
  propre historique TSR, ses propres rectangles et sa propre séquence de jitter : il n'existe
  aucun partage d'historique entre vues. En écran partagé, les vues se partagent seulement
  les cibles de scène (profondeur, couleur) ; chaque vue y occupe un rectangle, positionné à
  l'aide de la fraction **haute** pour que les rectangles de borne haute ne se chevauchent
  jamais, et le tout est décalé pour que la vue la plus en haut à gauche soit à l'origine. Si
  le nombre de vues change, les vues restantes gardent leur historique (le rectangle d'entrée
  est stocké avec lui et la reprojection est en espace écran normalisé) ; la vue ajoutée
  démarre sans historique (CL-1) ; la vue retirée libère le sien. Un changement de disposition
  qui modifie la taille d'une vue ne coupe pas l'historique, mais fait varier la fraction
  effective de cette vue et donc, comme CL-6, sa séquence de jitter. Les captures de scène
  peuvent emprunter l'indice de jitter d'une vue source sans l'avancer ; certaines passes
  désactivent le jitter.
- **CL-16. Distorsion d'objectif.** Appliquée dans TSR (réduisant un upscale
  supplémentaire) ou ailleurs ; si l'historique a déjà été déformé, la déformation reste
  appliquée quelques frames pour une transition douce.
- **CL-17. Plateforme non supportée ou affichage non temps réel.** L'anti-crénelage
  retombe sur un filtre spatial ; aucune résolution dynamique n'est possible en stéréo ;
  la résolution dynamique est un état « non supporté » sur les plateformes sans
  mesure GPU fiable.

## 10. Coûts observés

Constats de lecture ; aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Chaîne de passes de calcul TSR (une dizaine) | travail GPU | chaque frame, même scène immobile | pixels de rendu, pixels de sortie, taille d'historique |
| Historique à 200 % de la sortie | mémoire et bande passante | niveaux de qualité élevés | carré du rapport d'historique |
| Chaîne d'opérateurs 3×3 du rejet (tuile 32×32, recouvrement de 3) | travail GPU, pression de registres ; environ 1,5 fois les pixels utiles lus et filtrés ; la tâche de compilation la plus lourde (environ 40 s de moyenne annoncée dans le code) | chaque frame | pixels de rendu ; recouvrement de tuile |
| Niveaux de qualité de mise à jour (4) | travail GPU : bas et moyen lisent 5 voisins d'entrée ; haut et Epic déplacent les voisins éloignés vers le coin proche (toujours 5 lectures) et sont identiques à la compilation ; seul le niveau bas désactive l'anti-crénelage de rejet | choix de scalabilité | pixels d'historique (carré du rapport d'historique) |
| Anti-crénelage spatial de rejet | travail GPU | pixels rejetés | pixels rejetés |
| Détection de géométrie fine et relâchement | travail GPU : deux passes en tuile 32×32, une mesure de couverture avant la translucidité, une texture de couverture persistante, un test de Student sur la couverture des 3×3 voisins | si activée (code : éteinte ; forcée avec le feuillage de la géométrie virtualisée de l'app de référence) | pixels de rendu |
| Résurrection | mémoire (quatre images stockées au lieu d'une pour la couleur, la métadonnée et le guide), bande passante, une lecture et un rejet de plus par pixel quand l'image ancienne semble plus proche | si activée (code : éteinte ; configuration livrée : allumée dès le niveau moyen, donc active par défaut au niveau Epic) | nombre d'images stockées |
| Passes de vitesse (opaque, translucide, translucide à profondeur écrêtée) | draw calls, GPU | chaque frame avec TSR | objets mobiles, translucides déclarant une vitesse |
| Copie de profondeur et profondeur de remplacement (vitesse translucide anticipée) | travail GPU, mémoire | quand anticipée | pixels de rendu |
| Mesure de luminance et de couverture avant translucidité | travail GPU | si anti-scintillement ou géométrie fine | pixels de rendu |
| Sampler par biais de mip distinct | allocation | à chaque changement de fraction fine | nombre de fractions visitées |
| Permutations de shaders TSR | compilation, cache | première compilation, changement de plateforme | taille d'onde × précision × alpha × qualité |
| Boucle de résolution dynamique | calcul CPU léger, retard de mesure | chaque frame GPU arrivée | taille de l'historique d'heuristique (16 par défaut) |
| Upscale spatial Catmull-Rom par défaut | travail GPU | si primaire spatial ou secondaire | pixels de sortie |
| Upscaler tiers | inconnu | chaque frame | décidé par l'upscaler |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `TSR-F1` | Interface tierce pauvre | Un upscaler tiers reçoit couleur, profondeur, vitesse, exposition, jitter et historique, mais ni masque de réactivité, ni masque de translucidité, ni masque d'animation de pixel, ni géométrie fine ; les bits d'animation sont mêlés à la vitesse sans être exposés ; la translucidité d'après profondeur de champ est déjà fusionnée | Qualité de reconstruction inférieure à TSR pour la translucidité, les effets de particules et les objets animés dans le pixel ; chaque upscaler tiers doit réinventer ses propres heuristiques | hors liste | haute |
| `TSR-F2` | Travail intégral quand rien ne change | Le jitter change à chaque frame ; aucune voie de saut ; en pause, l'état est figé mais toutes les passes s'exécutent | Coût GPU constant pour une image immobile, y compris en pause et dans l'éditeur | D16 | haute |
| `TSR-F3` | Boucle de résolution dynamique à mesure retardée et modèle grossier | Le temps GPU total des frames passées pilote une estimation quadratique de coût en fonction de la résolution, que le code reconnaît faux (coûts fixes hors pixels) ; décision au mieux avec une frame de retard ; période minimale de huit frames entre changements ; seuil de changement de 2 % ; hausse amortie (le nouveau niveau n'est atteint qu'à 90 % du chemin) ; défauts du code : fraction entre 50 % et 100 %, budget de 33,3 ms avec 10 % de marge visée, historique de 16 mesures pondéré par un exposant de 0,9 ; après deux frames consécutives hors budget, remise à zéro de l'historique de mesure de l'heuristique (pas de celui de TSR) et changement immédiat sans attendre la période minimale ; l'estimation de la fraction est la racine carrée du rapport budget sur temps mesuré ; la mesure exige que la plateforme retire les bulles de temps GPU | Une frame hors budget sur un affichage sans contrôle de déchirement est perdue ou répétée ; oscillations ; sur-baisse de résolution ; un changement brutal de fraction casse la séquence de jitter en cours (CL-6) | D15 | haute |
| `TSR-F4` | Explosion de permutations des shaders TSR | Chaque passe est déclinée par taille d'onde (0, 16, 32, 64), précision 16 ou 32 bits, canal alpha, niveau de qualité ; le réglage d'utilisation des opérations d'onde dans l'heuristique de rejet de shading vaut 1 par défaut, valeur du code que la configuration livrée ne surcharge pas. Ce réglage ne coupe rien à lui seul : le blocage éventuel vient de la description de la plateforme, qui déclare si les opérations d'onde sont disponibles (lu). Sur Mac, le niveau de shader Metal ancien déclare les opérations d'onde non prises en charge : l'heuristique y prend la voie sans onde (mémoire partagée de groupe). Le niveau le plus récent (macOS 15 et GPU Apple de la génération du M2 ou plus) les déclare garanties à l'exécution, avec une taille d'onde de 32 à 32, et déclare aussi les types réels 16 bits garantis : sur la machine de référence, au niveau récent, l'upscaler de l'app de référence utilise donc les opérations d'onde (et la précision 16 bits, tant que le canal alpha est désactivé), et aucune mémoire partagée de groupe. Sur Vulkan, les opérations d'onde sont déclarées prises en charge à l'exécution aussi, mais le 16 bits y est exclu explicitement par le code. Le code annonce, par commentaire, une compilation de plus de cinq minutes par permutation d'onde dans la chaîne de traduction vers SPIRV d'un compilateur donné, et environ 40 secondes de moyenne pour la passe de rejet (qui reçoit pour cela la priorité de compilation la plus haute) ; aucune de ces durées n'est une mesure du dépôt. Les passes de rejet, de géométrie fine et d'ajustement de poids partagent la même famille de variantes (onde 0, 16, 32 ou 64 ; 16 bits ou 32 bits ; alpha ; plus leurs options), réduites par une règle de remplacement (le 16 bits sans opération d'onde n'est pas compilé ; l'alpha est toujours en 32 bits ; la détection de scintillement implique la résurrection) ; la mise à jour de l'historique compile quatre niveaux de qualité dont deux (haut, Epic) donnent le même code ; la réduction compile une variante « Nyquist » à taille d'onde 16 ou 32. Une seule variante par passe est demandée à l'avance, celle du matériel détecté. Le réglage de précision 16 bits est lu ainsi : valeur du code 1 ; sur une plateforme qui déclare ce type garanti à l'exécution (Metal au niveau récent) il est actif sans consulter le réglage ; sur les GPU de bureau AMD, Intel et NVIDIA un réglage propre à chaque fabricant le surcharge ; il n'existe aucune surcharge pour les GPU Apple. Le 16 bits est exclu en dur sur Vulkan. | Temps de compilation et de cache élevés, aggravés par les permutations d'onde ; risque de saccade si une permutation est demandée en jeu ; la voie sans onde reste compilée et validée pour le niveau de shader ancien | D6 | moyenne |
| `TSR-F5` | Vitesse hybride, lacunaire et couplée au flou de mouvement | Seuls les objets mobiles écrivent leur vitesse ; le reste est déduit de la profondeur ; le seuil d'émission dépend d'un réglage de flou de mouvement ; la valeur nulle est réservée | Objets petits ou animés sans déclaration : fantômes ; désactiver le flou modifie l'upscaling ; l'heuristique anti-scintillement aggrave les vecteurs faux | hors liste | haute |
| `TSR-F6` | Passe de vitesse de translucidité contournée par empilement | Position de la passe à quatre emplacements possibles ; copie de profondeur de remplacement et stencil conservé séparément ; exception pour l'eau à couche unique ; plusieurs chemins de profondeur selon la voie | Complexité, copie de profondeur coûteuse, dépendances d'ordre fragiles pour les passes aval qui lisent la profondeur | D8 | moyenne |
| `TSR-F7` | Invalidation d'historique par plusieurs signaux distincts | Coupure explicite, détection automatique par seuil de déplacement, historique absent, changement de format de l'historique, puis règles à part pour la résurrection, plus un signal de réinitialisation des transformations utilisé par le flou et d'autres effets | Comportements incohérents d'un effet à l'autre ; un téléport sous le seuil produit du fantôme ; difficile de raisonner sur ce qui est valide | hors liste | moyenne |
| `TSR-F8` | Heuristiques empilées difficiles à régler | Plus de quarante réglages de console, des qualités regroupées en groupes de scalabilité, des seuils dépendants de la cadence (période d'anti-scintillement ajustée à la fréquence mesurée), un test statistique (seulement sur la couverture de géométrie fine), une chaîne d'opérateurs 3×3 fixes pour le rejet (qui n'est pas un réseau appris) et des cas particuliers de feuillage ; l'aide du code donne une période d'anti-scintillement de 3 images alors que la valeur du code est 2, divisée par le rapport cadence mesurée sur 60 Hz quand la cadence tombe sous 60 | Réglages non portables ; ghosting selon la cadence ; coût d'apprentissage élevé ; documentation et valeur divergentes ; peu de garanties exprimables comme invariants | hors liste | moyenne |
| `TSR-F9` | Un état d'échantillonneur par fraction fine | Le biais de mip, quantifié en 1024 pas par défaut, quasi continu, crée ou change un état d'échantillonneur à chaque variation de fraction | Allocation en boucle chaude quand la résolution dynamique bouge ; une quantification plus grossière l'atténuerait | D4 | moyenne |
| `TSR-F10` | Conflits d'upscalers détectés par assertion | Le renderer plante si deux upscalers temporel et spatial primaire sont posés, ou si l'un est posé avant l'appel des extensions ; aucun mécanisme de négociation | Deux plugins incompatibles produisent un crash plutôt qu'un choix | hors liste | basse |
| `TSR-F11` | Pas de point d'accroche avant le flou de mouvement ni de génération de trames | Les extensions de post-traitement s'abonnent à des positions fixes ; un plugin de l'arbre contourne l'absence de position « avant flou de mouvement » en se déguisant en upscaler temporel ; aucune interface lue pour la génération d'images intermédiaires | Intégration de technologies tierces par détournement ; la génération de trames devra être pensée à part (présentation, pacing) | D15 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Un upscaler « tout en un » qui consomme et produit tout, y compris le sous-ensemble
  réduit** : TSR fournit le demi, quart, huitième de résolution et le niveau de mip du flou
  de mouvement pour économiser des passes ; cela lie le chemin tiers à un chemin plus lent
  sans que le contrat le dise. Raison : optimisation de frame de TSR.
- **Vitesse hybride** : écrire la vitesse seulement pour les objets mobiles tient à
  l'économie de bande passante d'un renderer à rastérisation ; la contrainte
  de bande passante qui la justifie n'est pas celle d'un moteur neuf.
- **Réglages par variables de console dispersées et groupes de scalabilité** pour des
  comportements algorithmiques : raison historique d'un système de configuration
  global.
- **Seuil d'émission de vitesse lié à un réglage de flou de mouvement.**
- **Décision d'activer l'upscale par repli en cascade à travers plusieurs fichiers**
  (méthode d'anti-crénelage choisie dans la vue, redécidée dans le renderer, redécidée au
  post-traitement).
- **Ancien anti-crénelage temporel conservé à côté de TSR** pour des consoles de génération
  précédente.
- **Qualité réduite sur certaines plateformes pour contourner des compilateurs lents.**

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Séparation nette entre rendu à basse résolution et sortie** : rectangles de rendu et
  de sortie explicites, rectangle de borne haute pour éviter les réallocations,
  quantification d'alignement.
- **Jitter bien posé** : séquence à faible discrépance, nombre d'échantillons adapté à la
  fraction pour une densité constante, longueur première pour éviter la cohérence avec
  d'autres signaux aléatoires, projection non décalée conservée, vecteurs calculés avec
  retrait du jitter courant et précédent, biais de mip automatique.
- **Vitesse plus profondeur ensemble** : le delta de profondeur permet de détecter la
  désocclusion par parallaxe sans buffer supplémentaire.
- **Histoire en deux étages** (couleur haute résolution et guide basse résolution) :
  décisions de rejet bon marché, accumulation précise.
- **Composition de la translucidité en connaissance de cause** : la translucidité est
  floutée pour le calcul du rejet et nette pour la couleur ; elle compte dans l'estimation.
- **Exposition traitée explicitement** : correction par rapport de pré-expositions ;
  espace de mesure du rejet proche de l'étalonnage tonal ; quantification stochastique
  pour éviter le banding dans les formats réduits.
- **Contrat d'upscaler tiers net et vérifié** : identité de l'historique par nom, refus
  dur des résultats mal dimensionnés, bornes de fraction publiées et prises en compte par
  la résolution dynamique, copie par famille pour le thread de rendu.
- **Séparation des responsabilités de résolution** : un pilote de fraction et une
  heuristique remplaçables, un historique d'heuristique borné, des événements ordonnés.
- **Détection de désocclusion par dispersion atomique** (le plus proche occulteur) plutôt
  que par seuil de profondeur seul.
- **Chaîne de passes pensée pour le calcul asynchrone**, avec plusieurs niveaux de
  chevauchement documentés.
- **Outils de visualisation internes** : modes de visualisation de l'accumulation, des
  rejets, de la résurrection, du moiré, de la géométrie fine ; quelques variantes pour
  visualiser les vecteurs et la reprojection.
- **Rejet sans variance de couleur** : la boîte de rejet vient de minima et maxima du
  voisinage flou, élargis par l'erreur de quantification de l'écran et la variation totale ;
  le seul test statistique (Student) porte sur la couverture de géométrie fine, pas sur la
  couleur. C'est utile à savoir pour la règle T-NON-5 (aucune boîte moyenne ± écart-type).
- **Contrôle fin des passes** : chaque variante coûteuse n'est demandée que si le réglage
  l'exige (moiré, résurrection, géométrie fine, alpha), et les tuiles de rejet ont un
  recouvrement réglable.
- **Upscale spatial à huit méthodes** (plus proche, bilinéaire, flou directionnel avec
  masque de netteté, Catmull-Rom en 5 lectures [défaut], Lanczos 3 en 13 lectures, gaussien
  avec masque de netteté, lissage, aire) et une netteté adaptative finale optionnelle (défaut 0).
- **Panique hors budget** : réaction immédiate après deux frames consécutives dépassant le
  budget, avec effacement de l'historique de mesure.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Le moteur doit fournir à tout upscaler (maison ou tiers) la même base : jitter
  (valeur en pixels de rendu, indice et longueur de séquence), couleur linéaire
  pré-exposée avant flou de mouvement, profondeur, vecteurs de mouvement, pré-exposition
  et exposition, rectangles de rendu et de sortie, coupure de caméra.
- **EX-2.** Les vecteurs de mouvement doivent inclure le déplacement de la caméra et des
  objets, être calculés en retranchant le jitter courant et précédent, couvrir les objets
  déformés, les matériaux animés dans le pixel, les surfaces translucides qui le
  déclarent, et distinguer « pas de vitesse » de « vitesse nulle ».
- **EX-3.** Les masques de réactivité, d'animation de pixel et de translucidité doivent
  pouvoir être fournis à un upscaler qui les accepte ; un upscaler qui ne les accepte pas
  doit pouvoir les ignorer sans que le renderer ne casse.
- **EX-4.** La séquence de jitter doit être à faible discrépance, de longueur adaptée à
  la fraction de résolution, centrée, et son indice remis à zéro sur coupure ; le jitter
  doit être désactivable par vue (captures, réflexions planaires).
- **EX-5.** Le biais de mip des textures doit être dérivé de la fraction de résolution et
  borné, avec une quantification qui limite le nombre d'états d'échantillonnage distincts.
- **EX-6.** L'historique doit être attaché à l'identité de l'upscaler qui l'a produit et
  invalidé quand cette identité, le format de l'historique ou la taille de sortie
  changent d'une façon qui le rend incompatible.
- **EX-7.** Les causes d'invalidation doivent être uniques et explicites : première
  affichage d'une vue, coupure demandée, saut de caméra au-delà d'un seuil, changement
  de format, perte de ressource ; chaque cause doit être observable.
- **EX-8.** Les décalages d'origine de monde (D12) doivent être répercutés sur les
  matrices de la frame précédente pour que la reprojection reste correcte.
- **EX-9.** La fraction de résolution doit respecter une borne haute annoncée, qui
  dimensionne les cibles ; sa variation doit être bornée en fréquence ; elle doit être
  bornée par la plage supportée par l'upscaler actif.
- **EX-10.** La résolution dynamique doit s'appuyer sur une mesure de temps GPU de frames
  passées, fournir un budget et une marge cibles, réagir vite à un dépassement répété, et
  amortir les hausses ; son heuristique doit être remplaçable.
- **EX-11.** La chaîne d'upscaling doit s'insérer à une position bien définie : après la
  profondeur de champ et la composition de la translucidité d'après profondeur de champ
  selon le choix de l'upscaler, avant le flou de mouvement, le bloom, l'exposition et
  l'étalonnage tonal ; l'upscale spatial final et le secondaire viennent en dernier.
- **EX-12.** L'upscaler doit fournir (ou le renderer produire à un coût équivalent) les
  copies réduites nécessaires au bloom et à l'exposition, afin de ne pas pénaliser les
  upscalers tiers.
- **EX-13.** La sortie de l'upscaler doit être mémorisée comme historique pour les
  réflexions en espace écran de la frame suivante.
- **EX-14.** Une scène et une caméra immobiles ne doivent pas coûter plus qu'une
  accumulation à entrées fixes, et en pause le coût de l'upscaling doit tomber à presque
  rien (D16).
- **EX-15.** Les shaders d'upscale doivent être précompilés, et leurs permutations
  contrôlées au chargement (D6) ; aucune compilation à la demande en jeu.
- **EX-16.** Les niveaux de qualité doivent avoir un coût et une qualité documentés, et
  commutables à l'exécution sans coupure visible hors recréation d'historique annoncée.
- **EX-17.** Les conflits entre upscalers doivent être résolus par une règle explicite
  (priorité, rejet motivé), pas par un arrêt brutal.
- **EX-18.** Tout état et toute action de cette spec (section 16) doivent être pilotables
  sans interface graphique (PIL-1 à PIL-12).

### Questions

État au 2026-12-18 d'après les décisions du mainteneur (DEC-155, DEC-163, DEC-165, DEC-167) et
les techniques retenues (T-RND-41 à T-RND-50) : tranchées Q-3, Q-5, Q-6, Q-7, Q-10 (en
principe) ; tranchées en partie Q-1 et Q-2 ; ouvertes Q-4, Q-8, Q-9, Q-11, Q-12.

- **Q-1.** *(tranchée en partie : T-RND-43, DEC-163 ; les masques de réactivité, de translucidité et d'animation de pixel sont produits pour tous les agrandisseurs et ignorables ; reste ouvert : la couverture de géométrie fine.)* Quel sous-ensemble de masques (réactivité, translucidité, animation, géométrie
  fine) le moteur Rust doit-il produire par défaut, et lesquels sont optionnels selon
  l'upscaler ?
- **Q-2.** *(tranchée en partie : le masque de translucidité est exposé à tous, T-RND-43 ; reste ouverte la forme de la translucidité séparée, liée à Q-4.)* L'upscaler maison peut-il consommer la translucidité séparée, et un upscaler
  tiers doit-il pouvoir la demander (et dans quelle forme) ?
- **Q-3.** *(tranchée : vitesse universelle, T-RND-43, DEC-163.)* Quelle architecture de vitesse retenir : écriture sélective, universelle, ou
  reconstruite à partir des transformations d'instance ? Quel coût et quelle précision ?
- **Q-4.** *(ouverte ; l'étude prévoit un banc B7 pour départager.)* Où se situe, dans la frame Rust, la frontière « avant mise à l'échelle » /
  « après » pour la profondeur de champ, la translucidité et le bruit ?
- **Q-5.** *(tranchée : horodatages GPU, tailles dynamiques, garde-fou, T-RND-49 ; le retard acceptable se chiffre au banc B11.)* Comment la boucle de résolution dynamique reçoit-elle un temps GPU fiable sur
  Metal, D3D12 et Vulkan, et avec quel retard acceptable ?
- **Q-6.** *(tranchée : converger puis geler, T-RND-50.)* Comment concilier une scène immobile à coût quasi nul avec une accumulation
  qui exige un jitter changeant ? (arrêt de l'accumulation, jitter figé, convergence puis
  gel)
- **Q-7.** *(tranchée : module éteint, compté à part, point d'accroche après l'étalonnage tonal, jamais compté dans C-10 ; DEC-155, DEC-163, DEC-167.)* Quelle est l'interface d'un point d'accroche pour la génération de trames
  (jitter, vitesse, profondeur, sortie, cadence) et où doit-elle s'articuler avec la
  présentation ? Que doit rester hors du renderer ?
- **Q-8.** *(ouverte ; T-RND-44 fixe seulement l'identité de l'historique.)* Comment représenter l'historique d'un upscaler tiers de façon à connaître sa
  mémoire GPU, l'invalider à chaud, et le relâcher sans fuite ?
- **Q-9.** *(ouverte.)* L'upscale spatial par défaut doit-il rester dans la chaîne d'upscaling,
  ou être un upscaler comme les autres ?
- **Q-10.** *(tranchée en principe : un contrat unique et des adaptateurs en modules, T-RND-44 ; les conventions par fabricant restent à fixer par adaptateur ; le contrat du cadre d'Apple se lit dans ses en-têtes, voir §15.)* Quel contrat pour un upscaler fourni par un SDK (DLSS, FSR, XeSS, MetalFX)
  concernant précision de la couleur, convention de profondeur, sens du vecteur de
  mouvement, plage d'exposition ?
- **Q-11.** *(ouverte ; fait lu : l'app de référence garde un historique par vue, voir CL-15.)* Les vues multiples (écran partagé) partagent-elles un historique, et que
  devient l'historique en cas de changement du nombre de vues ?
- **Q-12.** *(ouverte.)* Quel moyen d'invalider sans signal explicite un téléport inférieur au seuil
  de coupure automatique ?

## 15. Limites de cette spec

Relecture du 2026-12-18 : tous les points ouverts de la version du 2026-11-16 ont été repris
par une lecture du code et des shaders. Ce qui reste ouvert tient à une cause précise.

- **Lu en profondeur** : l'orchestration de TSR de bout en bout (réglages, tailles, formats,
  rolling des images stockées, extraction) ; les passes de dilatation de vitesse, de
  reprojection du guide, de rejet (y compris la chaîne d'opérateurs 3×3 et la boîte min/max),
  de mise à jour de l'historique (schéma de pondération et de validité) et de réduction ;
  l'anti-scintillement ; l'upscale spatial de rejet (structure) ; la géométrie fine (réglages
  et passes) ; la résolution dynamique (heuristique, état, événements, pilotes, appel depuis
  la boucle de frame) ; la sélection de méthode d'échelle ; la séquence de jitter ; la
  configuration de scalabilité ; l'upscale spatial par défaut du post-traitement.
- **Levé depuis la version précédente** : le « réseau de convolutions » du rejet est une chaîne
  d'opérateurs 3×3 fixes, sans poids appris ; l'historique de TSR est propre à chaque vue
  (CL-15) ; la résurrection est active à la configuration livrée dès le niveau moyen
  (§3, §7) ; une seule copie réduite est produite par TSR (§5) ; la panique de la résolution
  dynamique ne remet pas à zéro l'historique de TSR (TSR-F3) ; le jitter et ses longueurs
  (§4, étape 5) ; le seuil de taille d'objet pour la vitesse vaut 0 par défaut (CL-9) ;
  l'effet d'un GPU Apple sur le 16 bits (aucune surcharge, TSR-F4) ; la liaison entre la
  boucle de frame et la résolution dynamique : l'événement de début est émis juste après le
  début de frame de l'interface graphique (hors éditeur, et seulement si la caméra du monde
  peut bouger ; dans l'éditeur, au début du tick de l'éditeur, après la mise à jour des
  captures de réflexion), celui de fin juste avant sa fin ; un redessin sans début (par exemple
  un changement de taille de fenêtre) est ignoré ; l'heuristique consomme chaque temps GPU de frame passée dès qu'il
  est disponible, au début d'une frame ultérieure (retard d'au moins une frame).
- **Hors périmètre, non lu** : l'ancien anti-crénelage temporel (legacy, ignoré) ; le shading
  des matériaux qui écrivent vitesse et réactivité (relève de `renderer-shading-et-eclairage`) ;
  le détail algébrique du noyau d'upscale, du filtre de remplissage de trous et des formules
  de la détection de géométrie fine (décrits par leur effet).
- **Reste ouvert `[à vérifier]`** : la durée réelle de compilation des permutations d'onde
  sur une chaîne de traduction donnée. Le code n'en donne que des commentaires (plus de cinq
  minutes ; environ 40 secondes pour la passe de rejet) ; seule une compilation chronométrée
  la fixerait, et cette spec ne mesure rien.
- **Upscalers tiers commerciaux** : DLSS, FSR et XeSS sont absents de l'arbre lu ; le seul
  tiers du dépôt est un greffon de production virtuelle qui sert de point d'injection.
  MetalFX n'est présent que par les en-têtes C++ de l'interface d'Apple (licence Apache-2.0),
  que rien dans le moteur n'appelle. Ces en-têtes donnent le contrat de l'agrandisseur
  temporel d'Apple : couleur, profondeur et mouvement de résolution d'entrée, sortie à la
  résolution de sortie ; une taille de contenu d'entrée variable entre une échelle minimale
  et maximale annoncées par l'appareil ; décalage de jitter en x et y ; échelle des vecteurs
  de mouvement en x et y ; pré-exposition en nombre ou exposition automatique ou texture
  d'exposition ; un masque de réactivité optionnel ; un indicateur de remise à zéro de
  l'historique ; un indicateur de profondeur inversée ; une barrière de synchronisation ;
  l'historique appartient à l'objet du fabricant. Les conventions de signe du vecteur et la
  plage exacte du jitter ne sont pas décrites dans ces en-têtes (pas de texte de
  documentation) `[à vérifier]` : seule la documentation du fabricant les donne. Les contraintes
  des autres SDK ne sont pas vérifiables ici.
- **Génération d'images** : aucun point d'accroche dans le rendu, la couche d'accès au GPU,
  le moteur, les greffons ni les modules de présentation lus ; la seule synthèse d'images
  est dans le contexte de la réalité étendue, hors périmètre. Le débruiteur temporel du
  traceur de chemin a sa propre estimation de mouvement, pour son seul usage.
- Les valeurs numériques citées sont des valeurs par défaut ou des seuils lus ; les ordres de
  grandeur de mémoire sont des calculs à partir des formats ; aucune mesure de performance
  n'a été faite.
- Dépendances : `render-graph` (extraction et enregistrement d'historiques, calcul
  asynchrone), `shaders-et-pipelines` (permutations), `presentation-et-latence`
  (cadence et événements de frame), `renderer-shading-et-eclairage` (translucidité,
  vitesse des matériaux, exposition).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Dans l'app de référence, presque tout passe par des
variables et commandes de console ; l'éditeur propose quelques réglages de projet ; peu
d'états sont lisibles par un client distant.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Choix de la méthode d'anti-crénelage (TSR, ancien temporel, spatial, aucun) | réglage | console, réglages de projet de l'éditeur, scalabilité | oui | une variable de projet et une variable d'exécution |
| Activer ou désactiver l'upscaler tiers au profit du moteur | réglage | console | oui | ne fait rien si aucun upscaler tiers n'est posé |
| Fraction de résolution primaire manuelle, mode selon la résolution d'affichage ou l'échelle DPI, bornes en pixels | réglage | console, réglages utilisateur du jeu | oui | table de correspondance dans la configuration |
| Fraction de résolution secondaire (second upscale) | réglage | code (famille de vues), commande de test | partiel | aucune commande de production |
| Activer la résolution dynamique (mode 0 / 1 / 2), budget, marges, bornes, période de changement | réglage | console, réglage utilisateur du jeu | oui | l'éditeur n'autorise qu'un jeu à la fois |
| Forcer une fraction de résolution dynamique pour test | action | console (hors livraison) | oui | |
| Lire l'état de la résolution dynamique (non supportée, désactivée, en pause, active, forcée) et la fraction courante | lecture | code (appel moteur), console de statistiques, profileur | partiel | pas d'API distante lue |
| Réinitialiser l'historique de la résolution dynamique | action | code seulement | non | appelée par le moteur |
| Remplacer l'heuristique de résolution dynamique | réglage | code seulement | non | interface remplaçable |
| Nombre d'échantillons de jitter, inversion X/Y, mise à l'échelle de la séquence | réglage | console | oui | |
| Gel de l'indice de jitter, forçage de l'indice (débogage) | action | console (hors livraison) | oui | |
| Biais de mip automatique (minimum, offset, quantification) | réglage | console | oui | |
| Niveau de qualité de TSR (rejet, qualité de mise à jour, résolution d'historique, champ de reprojection, résurrection, anti-scintillement) | réglage | groupe de scalabilité, console | oui | un niveau (0 à 3, plus cinématique ; défaut 3 = Epic) règle 8 paramètres ensemble : qualité d'anti-crénelage temporel, format 11-11-10, résolution d'historique, qualité de mise à jour, anti-scintillement, anti-crénelage de rejet, champ de reprojection, résurrection |
| Paramètres fins de TSR (échantillons d'historique, rejet, scintillement, vitesse, géométrie fine, calcul asynchrone, ondes, VALU) | réglage | console | oui | 44 variables (plus un ancien nom conservé pour compatibilité), dont une de visualisation et une de débogage |
| Forcer une coupure de caméra (test, vidage de GPU) | action | console (hors livraison), code | oui | l'événement existe aussi via le moteur de jeu |
| Signal de coupure de caméra côté jeu (téléportation, cinématiques) | action | code, séquenceur, gestionnaire de caméra | partiel | pas d'API simple pour un client externe |
| Poser un upscaler temporel ou spatial tiers | action | code (extension de vue) | non | uniquement par plugin C++ |
| Visualiser TSR (accumulation, rejets, résurrection, moiré, géométrie fine, champ de reprojection) | action | commande d'affichage plus variable de mode, menu d'éditeur | oui | la vue est affichée, pas lue |
| Visualiser les vecteurs de mouvement et l'alignement de la reprojection | action | commande d'affichage, menu d'éditeur | oui | |
| Lire les ressources d'un historique (taille mémoire GPU) | lecture | journal, outils de mémoire | partiel | pas de commande dédiée |
| Capture d'image de GPU (dump du graphe) | action | console, outil intégré | oui | force une coupure de caméra |
| Qualité de l'upscale spatial par défaut et netteté finale | réglage | console | oui | |
| Visualisations de la translucidité et de la vitesse (profondeur de champ, flou de mouvement) | action | commande d'affichage | oui | |
| Événement « l'historique a été invalidé » ou « fraction changée » | événement | aucun (statistiques de profilage seulement) | non | à créer côté Rust (PIL-12) |

Trous constatés : l'installation d'un upscaler tiers n'existe que par code ; l'état de
l'historique, la dernière cause d'invalidation et la fraction effective ne sont pas
interrogeables par un client distant ; la coupure de caméra n'a pas de commande de
production ; aucun événement n'est émis.
