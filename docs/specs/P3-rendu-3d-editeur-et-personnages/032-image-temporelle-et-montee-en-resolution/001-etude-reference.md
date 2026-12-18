# Spec — Upscaling temporel (TSR) et point d'insertion des upscalers tiers

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules de l'app de référence parcourus** | Renderer, Engine, RenderCore, greffon de profondeur de champ par accumulation (exemple d'upscaler tiers), configuration de scalabilité et d'informations de plateforme |
| **Design associé** | `docs/design/upscaling.md` |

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
6. Fournir à la suite du post-traitement les copies réduites de l'image dont elle a
   besoin (demi, quart, huitième de résolution), pour éviter de les recalculer.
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
| Résurrection | réutilisation d'une image ancienne conservée à intervalle, quand elle correspond mieux que la précédente | expérimentale, désactivée par défaut |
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
   sous-pixel est tiré dans une séquence à faible discrépance en base 2 et 3 centrée
   sur le pixel, converti en décalage de la matrice de projection. La projection non
   décalée est conservée à côté. Le biais de mip automatique de la vue est calculé à
   partir de la fraction.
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
10. **TSR : passes, dans l'ordre.** Nettoyage de textures atomiques de l'image
    précédente ; dilatation de la vitesse et du plus proche voisin en profondeur, avec
    détection de bords de reprojection, estimation d'erreur de profondeur, champ de
    reprojection (jacobien 2×2 optionnel) et dispersion atomique de la profondeur vers
    l'image précédente ; reprojection du guide de l'historique avec détection de sortie
    d'écran, de désocclusion par parallaxe, d'animation de pixel et remplissage de
    trous ; (si activés) détection de géométrie fine et ajustement des poids de
    relâchement ; rejet par analyse de shading, qui compose la translucidité, mesure
    l'écart entre entrée et historique, analyse le moiré, éventuellement ressuscite une
    image ancienne et met à jour le guide ; anti-crénelage spatial pour les pixels
    rejetés ; mise à jour de l'historique (accumulation à noyau d'upscale, validité sur 8
    bits, mélange pondéré par la tonalité) ; réduction de l'historique à la résolution de
    sortie, avec production des copies réduites et d'un niveau de mip pour le flou de
    mouvement.
11. **Extraction.** L'historique (couleur, métadonnée, guide, moiré, couverture, matrices
    de vue, pré-expositions, rectangles) est extrait du graphe vers l'état de la vue,
    seulement si cet état n'est pas en lecture seule. La couleur de sortie est aussi
    mémorisée pour la réflexion en espace écran de la frame suivante.
12. **Suite du post-traitement.** Flou de mouvement (qui réutilise l'aplatissement des
    vecteurs produit par TSR et le niveau de mip), translucidité d'après flou de
    mouvement, bloom et exposition (qui utilisent les copies réduites), matériaux de
    post-traitement, étalonnage tonal. Si la méthode d'échelle primaire n'était pas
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
| sortie | Copies à 1/2, 1/4, 1/8, niveau de mip pour flou de mouvement | bloom, exposition, profondeur de champ, flou | par frame | TSR seulement |
| sortie | Aplatissement des vecteurs pour le flou de mouvement | flou de mouvement | par frame | TSR seulement |
| sortie | Historique (état de vue) | frame suivante | par frame | écrit sauf lecture seule |
| sortie | Image de sortie mémorisée | réflexions écran | par frame | même chemin pour TSR et tiers |
| interface | Upscaler temporel tiers : ajouter des passes, nom d'identité, bornes de fraction, copie par famille | extensions de vue | à la création de la famille | une seule instance par famille |
| interface | Upscaler spatial tiers (primaire, secondaire) | extensions de vue | par frame | primaire exclusif du temporel |
| interface | Pilote de résolution (bornes haute et courante, copie par famille) | résolution dynamique, éditeur | par frame | peut être remplacé |
| interface | État de résolution dynamique (activer, réinitialiser, événements, bornes) | boucle de frame, moteur | par frame | heuristique remplaçable |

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
asynchrone existent (aucun, passes indépendantes seulement, passes dépendant seulement de
la profondeur et de la vitesse — défaut —, toutes), actifs seulement si la plateforme le
fait efficacement. Le chemin critique reste sur la file graphique. La passe de rejet
enchaîne un réseau de convolutions dans une seule tuile de 32×32 sans retour en mémoire
vidéo, avec un chevauchement de tuile pour masquer la corruption des bords.

**Ce qui ne peut pas être parallèle.** Les passes de TSR sont une chaîne : chacune dépend
de la précédente ; seul l'ensemble amont (nettoyage, dilatation) peut recouvrir la
translucidité ou la profondeur de champ. La mise à jour de l'historique de frame N dépend
de l'historique N-1 : aucun pipelining entre frames n'est possible pour un même état de
vue. L'heuristique de résolution dynamique reçoit un temps GPU avec retard.

## 7. Mémoire

Allocations (constats de lecture) :

- **Historique, par vue, persistant.** Une couleur en tableau de tranches, à la résolution
  d'historique (100 % à 200 % de la sortie), en flottant 16 bits par canal ou en format
  11-11-10 bits selon la qualité (le format réduit est interdit avec canal alpha) ; une
  métadonnée sur 8 bits (validité, soit nombre d'échantillons accumulés) ; un guide à la
  résolution de rendu maximale, en 10-10-10-2 bits (ou flottant avec alpha) ; une texture de
  moiré ; une texture de couverture. Avec la résurrection, le tableau contient jusqu'à
  au moins quatre images (des transitoires plus des persistantes).
- **Plafond.** La taille de l'historique est limitée par la dimension maximale de texture
  et par la taille maximale d'une ressource (un peu moins de 4 Go) ; dépassement : retour
  automatique à 100 %.
- **Dimensionnement par borne haute.** Les cibles de guide sont dimensionnées sur la
  résolution de rendu maximale possible (fraction haute du pilote × fraction secondaire ×
  surbalayage), quantifiée, pour que la résolution dynamique ne force pas de
  réallocation ; en éditeur hors capture de scène, l'étendue est aussi relevée pour
  absorber les changements de taille de fenêtre.
- **Intermédiaires par frame.** Une dizaine de textures transitoires par frame (vitesse
  dilatée, masque de décimation, guide reprojeté, rejet, anti-crénelage, copies réduites,
  champ de reprojection) allouées dans le graphe de rendu ; plusieurs couches de débogage
  possibles en développement.
- **Vitesse.** Cible 16 bits par canal, deux canaux sans profondeur, quatre avec. Les
  pixels non écrits restent à la valeur d'effacement, qui signifie « pas de vitesse ».
- **Objets de vitesse par primitive.** Une table de transformations précédentes par
  composant, purgée toutes les 100 frames pour les composants inutilisés depuis plus de
  10 frames ; le GPU Scene reçoit une mise à jour forcée la frame après un déplacement
  pour transmettre la transformation précédente.
- **Biais de mip.** Chaque valeur distincte du biais de mip crée un état d'échantillonneur ;
  le renderer en garde un en cache par vue, mais en change à chaque variation de fraction
  si la quantification est fine (par défaut : 1024 pas sur [-4 ; +4]).
- **Historique tiers.** Objet compté en références, de taille déclarée (utile au suivi de
  mémoire GPU). Une extension minimale peut déclarer une taille nulle.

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
  de mouvement : désactiver le flou ne devrait pas dégrader l'upscaling.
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
- **CL-15. Captures de scène, réflexions planaires, rendu multi-vues.** Les captures
  peuvent partager le jitter de la vue principale ; certaines passes désactivent le
  jitter ; en écran partagé, les vues se partagent une profondeur et les rectangles sont
  dimensionnés sur la borne haute pour ne pas se chevaucher [à vérifier : comportement des historiques
  multi-vues].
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
| Réseau de convolutions de rejet | travail GPU, pression de registres | chaque frame | pixels de rendu ; surcoût de chevauchement de tuile |
| Niveaux de qualité de mise à jour (4) | travail GPU | choix de scalabilité | pixels de sortie |
| Anti-crénelage spatial de rejet | travail GPU | pixels rejetés | pixels rejetés |
| Détection de géométrie fine et relâchement | travail GPU, mémoire | si activée (forcée avec feuillage de la géométrie virtualisée de l'app de référence) | pixels de rendu |
| Résurrection | mémoire, bande passante | si activée (désactivée par défaut) | nombre d'images stockées |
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
| `TSR-F3` | Boucle de résolution dynamique à mesure retardée et modèle grossier | Le temps GPU total des frames passées pilote une estimation quadratique de coût en fonction de la résolution, que le code reconnaît faux (coûts fixes hors pixels) ; décision au mieux avec une frame de retard ; période minimale de huit frames entre changements ; après deux frames consécutives hors budget, remise à zéro de l'historique et saut immédiat | Une frame hors budget sur un affichage sans contrôle de déchirement est perdue ou répétée ; oscillations ; sur-baisse de résolution ; l'upscaling pâtit du saut | D15 | haute |
| `TSR-F4` | Explosion de permutations des shaders TSR | Chaque passe est déclinée par taille d'onde (0, 16, 32, 64), précision 16 ou 32 bits, canal alpha, niveau de qualité ; le réglage d'utilisation des opérations d'onde dans l'heuristique de rejet de shading vaut 1 par défaut, valeur du code que la configuration livrée ne surcharge pas. Ce réglage ne coupe rien à lui seul : le blocage éventuel vient de la description de la plateforme, qui déclare si les opérations d'onde sont disponibles (lu). Sur Mac, le niveau de shader Metal ancien déclare les opérations d'onde non prises en charge : l'heuristique y prend la voie sans onde (mémoire partagée de groupe). Le niveau le plus récent (macOS 15 et GPU Apple de la génération du M2 ou plus) les déclare garanties à l'exécution, avec une taille d'onde de 32 à 32, et déclare aussi les types réels 16 bits garantis : sur la machine de référence, au niveau récent, l'upscaler de l'app de référence utilise donc les opérations d'onde (et la précision 16 bits, tant que le canal alpha est désactivé), et aucune mémoire partagée de groupe. Sur Vulkan, les opérations d'onde sont déclarées prises en charge à l'exécution aussi, mais le 16 bits y est exclu explicitement par le code. Le temps de compilation actuel de ces permutations d'onde sur les chaînes de traduction n'est pas établi `[à vérifier]`. | Temps de compilation et de cache élevés, aggravés par les permutations d'onde ; risque de saccade si une permutation est demandée en jeu ; la voie sans onde reste compilée et validée pour le niveau de shader ancien | D6 | moyenne |
| `TSR-F5` | Vitesse hybride, lacunaire et couplée au flou de mouvement | Seuls les objets mobiles écrivent leur vitesse ; le reste est déduit de la profondeur ; le seuil d'émission dépend d'un réglage de flou de mouvement ; la valeur nulle est réservée | Objets petits ou animés sans déclaration : fantômes ; désactiver le flou modifie l'upscaling ; l'heuristique anti-scintillement aggrave les vecteurs faux | hors liste | haute |
| `TSR-F6` | Passe de vitesse de translucidité contournée par empilement | Position de la passe à quatre emplacements possibles ; copie de profondeur de remplacement et stencil conservé séparément ; exception pour l'eau à couche unique ; plusieurs chemins de profondeur selon la voie | Complexité, copie de profondeur coûteuse, dépendances d'ordre fragiles pour les passes aval qui lisent la profondeur | D8 | moyenne |
| `TSR-F7` | Invalidation d'historique par plusieurs signaux distincts | Coupure explicite, détection automatique par seuil de déplacement, historique absent, changement de format de l'historique, puis règles à part pour la résurrection, plus un signal de réinitialisation des transformations utilisé par le flou et d'autres effets | Comportements incohérents d'un effet à l'autre ; un téléport sous le seuil produit du fantôme ; difficile de raisonner sur ce qui est valide | hors liste | moyenne |
| `TSR-F8` | Heuristiques empilées difficiles à régler | Plus de quarante réglages de console, des qualités regroupées en groupes de scalabilité, des seuils dépendants de la cadence (période d'anti-scintillement ajustée à la fréquence mesurée), un test statistique, un réseau de convolutions et des cas particuliers de feuillage | Réglages non portables ; ghosting selon la cadence ; coût d'apprentissage élevé ; peu de garanties exprimables comme invariants | hors liste | moyenne |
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

- **Q-1.** Quel sous-ensemble de masques (réactivité, translucidité, animation, géométrie
  fine) le moteur Rust doit-il produire par défaut, et lesquels sont optionnels selon
  l'upscaler ?
- **Q-2.** L'upscaler maison peut-il consommer la translucidité séparée, et un upscaler
  tiers doit-il pouvoir la demander (et dans quelle forme) ?
- **Q-3.** Quelle architecture de vitesse retenir : écriture sélective, universelle, ou
  reconstruite à partir des transformations d'instance ? Quel coût et quelle précision ?
- **Q-4.** Où se situe, dans la frame Rust, la frontière « avant mise à l'échelle » /
  « après » pour la profondeur de champ, la translucidité et le bruit ?
- **Q-5.** Comment la boucle de résolution dynamique reçoit-elle un temps GPU fiable sur
  Metal, D3D12 et Vulkan, et avec quel retard acceptable ?
- **Q-6.** Comment concilier une scène immobile à coût quasi nul avec une accumulation
  qui exige un jitter changeant ? (arrêt de l'accumulation, jitter figé, convergence puis
  gel)
- **Q-7.** Quelle est l'interface d'un point d'accroche pour la génération de trames
  (jitter, vitesse, profondeur, sortie, cadence) et où doit-elle s'articuler avec la
  présentation ? Que doit rester hors du renderer ?
- **Q-8.** Comment représenter l'historique d'un upscaler tiers de façon à connaître sa
  mémoire GPU, l'invalider à chaud, et le relâcher sans fuite ?
- **Q-9.** L'upscale spatial par défaut doit-il rester dans la chaîne d'upscaling,
  ou être un upscaler comme les autres ?
- **Q-10.** Quel contrat pour un upscaler fourni par un SDK (DLSS, FSR, XeSS, MetalFX)
  concernant précision de la couleur, convention de profondeur, sens du vecteur de
  mouvement, plage d'exposition ?
- **Q-11.** Les vues multiples (écran partagé) partagent-elles un historique, et que
  devient l'historique en cas de changement du nombre de vues ?
- **Q-12.** Quel moyen d'invalider sans signal explicite un téléport inférieur au seuil
  de coupure automatique ?

## 15. Limites de cette spec

- Lu en profondeur : l'orchestration de TSR, la dilatation de vitesse, la reprojection du
  guide, la passe de rejet, la mise à jour et la réduction de l'historique, la mesure de
  luminance et de couverture, l'interface temporelle et spatiale tierce, la résolution
  dynamique (heuristique, état, événements, pilotes), la sélection de méthode d'échelle, la
  séquence de jitter, l'invalidation de l'historique.
- Lu seulement en structure ou en commentaires : le noyau d'upscale, le réseau de
  convolutions, l'anti-crénelage spatial de rejet, la visualisation interne, le reste du
  shader d'upscale spatial, la détection de géométrie fine en détail. Les algorithmes sont
  décrits par leur effet, pas par leur formule.
- Lu depuis, dans `ombres-ciel-et-image` (section 4.9) : le calcul de la pré-exposition : teinte de la scène, multipliée par l'exposition de la frame précédente relue du GPU avec retard, multipliée par l'exposition locale moyenne ; le même nombre pré-expose l'éclairage et tous les historiques temporels.
- Non lu : l'ancien anti-crénelage temporel (legacy, ignoré) ; le comportement de l'historique TSR en écran partagé
  [à vérifier] ; la liaison exacte entre la boucle de frame et l'événement de résolution
  dynamique (relève de `presentation-et-latence`).
- Non lu `[à vérifier]` : la durée réelle de compilation des permutations d'onde, et les effets d'un GPU Apple sur la précision 16 bits (réglages propres à certains fournisseurs de GPU de bureau).
- Aucun upscaler tiers commercial (DLSS, FSR, XeSS, MetalFX) n'est présent dans l'arbre lu :
  l'exemple lu est un plugin de production virtuelle qui utilise l'interface comme point
  d'injection. Les contraintes précises de ces SDK ne sont donc pas vérifiables ici
  [à vérifier].
- Aucun point d'accroche de génération de trames n'a été trouvé dans le renderer, la RHI
  ni l'engine publics [à vérifier hors de ces modules] ; un mécanisme de synthèse
  d'images existe seulement dans le contexte XR, hors périmètre.
- Les valeurs numériques citées sont des valeurs par défaut ou des seuils lus ; aucune
  mesure de performance n'a été faite.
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
| Niveau de qualité de TSR (rejet, qualité de mise à jour, résolution d'historique, champ de reprojection, résurrection, anti-scintillement) | réglage | groupe de scalabilité, console | oui | un groupe de scalabilité règle ~9 paramètres ensemble |
| Paramètres fins de TSR (échantillons d'historique, rejet, scintillement, vitesse, géométrie fine, calcul asynchrone, ondes, VALU) | réglage | console | oui | ~40 variables |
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
