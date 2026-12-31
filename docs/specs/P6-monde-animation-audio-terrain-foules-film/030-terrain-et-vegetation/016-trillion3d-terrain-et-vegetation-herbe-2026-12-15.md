# Terrain et végétation de Trillion3D : l'herbe — partie 3/3
Index : [trillion3d-terrain-et-vegetation.md](013-trillion3d-terrain-et-vegetation.md)

## 12. L'herbe de Trillion3D, état du 2026-12-15

> **Notion, ni modèle ni plafond (DEC-060).** Cette partie vient d'une session de Trillion3D du 2026-12-15, que le mainteneur a transmise. Elle décrit ce que Trillion3D a et prévoit pour l'herbe, comme cible de l'export web. Le natif n'est pas tenu par ces choix. Rien n'a été mesuré.

### 12.1 L'herbe existante dans Trillion3D

- Une fonction du moteur pose de l'herbe là où une couche du terrain est peinte. Chaque touffe est une copie d'un **modèle compilé**, placée par le **processeur**, cellule par cellule, dans un budget de terrain d'environ 2 ms par image.
- Options par variété : densité (400 par défaut, au plus 1 000 par 100 m²), grille ou suite de Halton avec un jitter, distances de début et de fin de coupe (100 m), plage de densité permise, échelle (uniforme ou par axe), rotation aléatoire, alignement sur la surface, ombre projetée.
- Pièces : au plus 65 536 copies ; bande de pousse à 1,3 fois la distance de fin, abandon à 1,4 fois.
- Qualité : un multiplicateur de densité d'herbe du monde.
- L'éditeur web a sa propre herbe, et note comme écart du moteur « l'herbe générée sur le GPU d'après une couche de poids ».

### 12.2 Ce que le pipeline web a déjà, et ce qui manque

Existe : un rendu piloté par le GPU (calcul, dessins indirects, pyramide de profondeur, occlusion en deux passes), un éclairage différé (tout ce qui écrit dans le tampon de surface reçoit ombres paginées, lumière indirecte par sondes, brouillard de hauteur, ciel), des ombres de contact, un anticrénelage temporel réglé pour la géométrie fine, un drapeau « sous-surface » pour les feuilles minces, des emplacements de passes pour brancher un module de dessin chargé à la demande, et un module de poils qui dessine des brins en calcul et écrit profondeur, surface et vitesse (le modèle à suivre). Les poids des couches du terrain sont lisibles par le GPU.

Manque : des hauteurs et normales du terrain lisibles par le GPU (seulement des échantillons processeur et le maillage) ; un vent de monde (seulement des clips d'os pour les arbres et un vent par émetteur de particules) ; une liste de « pousseurs » lisible par le GPU ; aucune interaction herbe-personnage ; l'herbe générée sur le GPU elle-même.

### 12.3 Défauts à ne pas reproduire

Pour le natif, cinq défauts sont à éviter (spec, EX-27 et suivantes) :

- un motif d'herbe répété d'une tuile à l'autre ;
- un éclairage de l'herbe qui ignore le soleil, donc sans vrai contre-jour ;
- une interaction qui dépend de la cadence : le relevé de l'herbe couchée suit le temps écoulé, et le brin se couche dans le sens du pas ;
- des hauteurs de sol en 8 bits, qui font des marches ;
- un tri de l'herbe sur le processeur, ou un brin rejeté dont le nuanceur de sommets est tout de même payé.

### 12.4 Sources publiques

Sources à vérifier : présentation sur l'herbe procédurale (GDC 2021) ; Jahrmann et Wimmer (I3D 2017) ; AMD GPUOpen sur l'herbe en mesh shaders ; l'article Codrops du 2026-04-21 (grille infinie à graine déterministe, 64 octets par brin, tri en calcul avec compteur atomique, environ 80 % des instances qui n'atteignent jamais le vertex shader avec un champ de 75°, trois niveaux indirects à 15/5/2 segments, désaturation lointaine ; sans chiffre d'images par seconde ni GPU ; page non ouverte ici : accès refusé). Le chiffre « environ 83 000 brins pour 2,5 ms » est **NON VÉRIFIÉ**. Aucun chiffre publié ne donne à la fois brins visibles, ms GPU et matériel.

Écarté pour le web : mesh shaders et tessellation (absents de WebGPU : **un natif peut les avoir**), visibility buffer pour l'herbe, simulation par brin sur toute la masse (à réserver aux proches), carte d'ombre complète des brins (seulement les proches ; le reste par ombres de contact et occlusion).

### 12.5 L'architecture visée pour le web, et son plan

Proposition pour Trillion3D (non décidée, ordres de grandeur, rien de mesuré) :

- **API** : la même fonction d'herbe, avec une variété « brins » (hauteur, largeur, raideur, couleurs de racine et de pointe, densité par 100 m², distance de fin) à côté des variétés « modèle » ; qualité par les réglages du monde ; éditeur web réglable par schéma.
- **Semis sans mémoire** : chaque image, un calcul parcourt les cellules autour de chaque vue ; toutes les valeurs du brin viennent d'un hachage de la position du monde ; densité lue dans la couche peinte, hauteur du sol dans une texture de hauteurs 16 bits ou flottante à créer.
- **Tri par brin en calcul** : champ de vision, distance, brin vu par la tranche, occlusion par la pyramide de profondeur, compaction par compteur atomique, **un dessin indirect par niveau** (3 niveaux, environ 7, 5 et 3 sommets de hauteur) : 3 appels par vue.
- **Couverture constante** : un sous-ensemble stable (même graine) disparaît au loin et les restants s'élargissent d'autant, le dernier à largeur fractionnaire ; jitter de bascule par brin ; brin plus fin qu'un pixel élargi ; au-delà de la portée, la couleur passe au sol.
- **Le brin** : Bézier cubique, normales inclinées sur la largeur et fondues vers celle de la touffe avec la distance, touffes qui partagent orientation et hauteur, occlusion de base par la hauteur, faible reflet atténué au loin.
- **Écriture dans le tampon de surface** (avec profondeur et vitesse) : ombres paginées, lumière indirecte, brouillard, ciel, vrai contre-jour par le drapeau sous-surface, image nette sous l'anticrénelage temporel.
- **Vent de monde** (direction, force, rafales, échelle), un champ de bruit partagé, lu plus tard par les particules et les matières.
- **Pousseurs** : une texture de déformation qui suit la vue, écrite en calcul, couchant dans le sens du mouvement, relevée selon le temps réel.
- **Ombres projetées** : les brins proches dans les ombres du soleil, le détail fin par les ombres de contact existantes.
- **Défauts visés (ordres de grandeur)** : 20 à 30 brins par m² au plus près en haute qualité, environ 150 m de portée en brins, 3 niveaux, préréglages qui échelonnent densité et portée.
- **Mesure** : trois régimes (caméra fixe, en mouvement, très vite), panneau de mesure, dix tours, une mire dédiée, planches avant/après montrées avant toute fusion, seuils de 30 et 60 images/s.
- **Plan en six lots** : 1 hauteurs et normales du terrain lisibles par le GPU, plus vent de monde ; 2 semis, tri, dessin indirect, écriture dans le tampon de surface ; 3 rendu du brin (Bézier, normales, contre-jour, couverture constante, fondu vers le sol) ; 4 traces de pas sur GPU ; 5 ombres projetées ; 6 réglages de qualité, éditeur, mire, exemple. Le plan de branchement détaillé, reçu ensuite, est en 12.5 bis.

Ouvert côté web (avant le plan de 12.5 bis) : branchement exact au rendu (écriture directe à un emplacement de passe, ou classe procédurale dans le tampon de visibilité) ; coût de l'invalidation des pages d'ombre quand le vent bouge ; format de la texture de hauteurs (clipmap ou atlas, mise à jour aux écritures) ; pour le navigateur seulement, la prise en charge du premier indice d'instance en dessin indirect.

### 12.5 bis Plan de branchement détaillé, en dix lots (session web, 2026-12-15)

Notion, ni modèle ni plafond (DEC-060). **Tous les coûts sont des estimations : rien n'est mesuré** ; ils valent pour du 1440p sur un Mac à puce M.

**Choix d'architecture du plan.**
- La même fonction d'herbe garde ses deux sortes de variétés : un modèle (chemin processeur actuel) ou des brins générés sur GPU.
- Il n'existe pas de poids de couche lisibles globalement sur le GPU : le plan crée un **clipmap de sol par vue** (5 niveaux de 256², une texture de hauteurs en flottant 32 bits, une texture de poids, de trous et de poids maximal par bloc de 4×4, adressage torique, seules les lignes qui entrent dans le champ sont envoyées).
- Le tri n'a besoin que d'un test : la pyramide de profondeur de l'image courante est complète au point où les surfaces sont écrites, l'herbe ne cache rien du reste, elle est seulement cachée par lui.
- Rendu par raster matériel direct dans le tampon de surfaces (et non une classe procédurale dans le tampon de visibilité, rejetée parce que l'identifiant de visibilité est décodé partout) : albédo, normale et rugosité, drapeaux (dont sous-surface), couche « mince » (couleur de transmission et opacité), cible de mouvement, profondeur en reverse-Z : 32 octets par pixel, **exactement le minimum que WebGPU garantit** (limite du navigateur : à l'export web, règle de l'export, pas une exigence du moteur natif).
- Contre-jour réel : le moteur web a déjà la transmission de lumière directe avec ombre et énergie, la partie arrière par sondes, et des rayons de sondes qui ignorent ces pixels ; le prix est que les tuiles qui contiennent de l'herbe passent de la classe d'éclairage simple à une classe plus chère.

**Les dix lots.** (1) vent de monde (direction, vitesse, rafales, fréquence, échelle ; une fonction commune de vent ; coût nul) ; (2) options des brins (valeurs de départ, mises à jour par la décision du 2026-12-15 plus bas : hauteur de 0,25 à 0,6 m, largeur au pied de 4 à 9 mm, courbure 0,35, raideur 0,5, variation de couleur 0,15, part de couleur du sol 0,6, rugosité 0,7, transmission 0,5, opacité 0,6, touffes 0,3 ; deux distances d'ombre, 30 m et 10 m ; jusqu'à 500 000 brins par 100 m²) ; (3) clipmap de sol (moins de 0,01 ms ; une téléportation coûte un envoi d'environ 2,6 Mo sans blocage) ; (4) semis et tri en calcul (0,15 à 0,25 ms) avec **semis emboîté** : les brins d'un niveau sont un sous-ensemble de ceux du niveau précédent, à la même position, ce qui évite tout saut ; deux passes (tuiles de 16×16 cellules, puis brins) ; élargissement sous le pixel avec probabilité égale à la largeur ; teinte du sol lue à l'écran ; compaction par compteur atomique en trois plages et trois dessins indirects ; (5) raster (0,8 à 1,1 ms pour 300 à 350 000 brins, environ 2 millions de triangles) : Bézier quadratique, ni découpe ni écriture de profondeur dans le fragment pour garder le test anticipé, dessin du plus proche au plus lointain, vitesse par sommet ; (6) correctif de vitesse pour l'anticrénelage temporel (0,03 ms) ; (7) ombres projetées par pages (0,2 à 0,3 ms, nul sans vent ; dynamique jusqu'à 10 m, figée en pose de repos de 10 à 30 m, ombres de contact au-delà) ; (8) pousseurs : texture de 128² sur 32 m en deux copies, relâchement exponentiel en fonction du temps réel (indépendant de la cadence), dépôt de capsules dans le sens du mouvement ; (9) métriques ; (10) mire de vol rapide, mire de contre-jour, mire avec pousseur, exemple, éditeur web.

**Décision du propriétaire du 2026-12-15 (taille et réalisme).** La vraie taille d'un brin ne dépend jamais de la distance ni de la qualité (sinon l'herbe « pousse » quand la caméra avance) : au loin, des brins sont retirés progressivement, toujours les mêmes (amincissement stable du semis emboîté), et leur couleur rejoint celle du sol ; seul l'élargissement sous le pixel, invisible en taille, conserve la couverture ; l'ancienne hauteur qui tendait vers zéro à la distance de fin est abandonnée. Champs ajoutés aux variétés de brins : largeur au pied en fourchette (de 4 à 9 mm), finesse de la pointe, inclinaison au repos, torsion, variation lente de hauteur à grande échelle (échelle et amplitude), une couche peinte du terrain qui multiplie la hauteur (tonte, chemins, bords de route), couleur sèche, sécheresse et sa variation, touffes dont les brins partagent hauteur, orientation et couleur. Le natif a retenu les mêmes notions (spec, EX-57 à EX-62) ; leurs noms viendront du design.

**Cible** : au plus 1,5 ms pour l'herbe hors éclairage avec 300 à 350 000 brins visibles au préréglage maximal, 0,7 ms au préréglage équilibré. **Risques** : débit des petits triangles sur Apple, surcoût de la classe d'éclairage, pyramide de profondeur instable quand l'herbe bouge, auto-ombrage à tort au-delà de 10 m, ordre des décals, format des vecteurs de vitesse, plusieurs vues à la fois.

**Pour le natif, ce que cela confirme ou contredit** : le semis emboîté, le clipmap de sol, les pousseurs en temps réel et la couverture par probabilité égale à la largeur sont des idées à peser (bancs B-herbe-3 et B-herbe-4 du relevé de l'herbe). Les limites du plan (32 octets par pixel, absence de mesh shaders, un tampon de visibilité décodé partout) sont des règles de l'export web, pas des exigences du natif.

### 12.6 Ce que cette partie propose au natif

Proposition : les exigences EX-27 à EX-62 de la spec (herbe) reprennent ce qui s'applique, à peser (partie 021, §2.2). À l'export web : une herbe fabriquée en calcul avec dessin indirect par niveau, sans mesh shaders ni tessellation. Le vent de monde et les pousseurs n'existent pas encore dans Trillion3D. Le design natif choisit et mesure ses bandes de pousse et sa forme d'instance.
