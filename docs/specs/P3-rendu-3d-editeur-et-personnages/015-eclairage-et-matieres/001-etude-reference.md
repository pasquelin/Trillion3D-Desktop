# Spec — Structure d'une frame différée, shading des matériaux et éclairage direct

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-12-05 (DEC-290) |
| **Modules de l'app de référence parcourus** | Renderer, Engine (partie matériaux), RenderCore (table du G-buffer, réglages du modèle de matière en couches de l'app de référence), RHI (configuration des plateformes, lecture ponctuelle) |
| **Design associé** | `docs/design/eclairage.md` |

## 1. Périmètre

Cette spec décrit : (a) l'ordre des étapes d'une frame du renderer différé et leurs dépendances ; (b) la passe de base, le G-buffer, les modèles de shading, le chemin de la géométrie virtualisée du buffer de visibilité jusqu'au shading des matériaux, les décalcomanies ; (c) les matériaux au moment du rendu : instances, mise à jour des paramètres, caches d'expressions, coût par matériau ; (d) la sélection des lumières (grille de lumières, variantes différée et forward, limites) et le coût des lumières avec ombres, avec un survol de l'approche stochastique ; (e) la place des ombres classiques dans la frame ; (f) la translucidité et le post-traitement, en vue d'ensemble.

Hors périmètre, couvert ailleurs : scène, culling, GPU Scene (`renderer-scene-et-culling`) ; permutations de shaders, PSO (`shaders-et-pipelines`) ; upscaling temporel (`upscaling-temporel`) ; rastérisation de la géométrie virtualisée (`geometrie-virtualisee`) ; ombres virtuelles (`ombres-virtuelles`) ; illumination globale et reflets, y compris la contribution du ciel à l'illumination globale (`illumination-globale`) ; render graph (`render-graph`). Le ciel et l'atmosphère, les nuages, le brouillard, les ombres classiques (cascades, projection, atlas), le post-traitement et la transparence sont couverts par la spec `ombres-ciel-et-image` (chantier P3c), qui reprend aussi l'ordre des passes de post-traitement et le traitement détaillé de la transparence.

Deux précisions de lecture. D'abord, la structure de volumes dite « froxel » n'est pas la grille de lumières : c'est une liste éparse de volumes dérivée du buffer de profondeur, au service des ombres virtuelles. La grille de lumières est une autre structure (section 4.2). Ensuite, la grille de lumières et le « clustered deferred shading » sont deux choses distinctes : la première existe toujours, le second est une passe optionnelle, désactivée par défaut et annoncée comme destinée à disparaître. Les chemins mobile, OpenGL, D3D11, consoles, XR, lightmaps et éclairage précalculé n'ont pas été suivis.

## 2. Rôle du système

1. Ordonner, dans une seule frame, les étapes de rendu : mise à jour de la scène, pré-passe de profondeur, géométrie virtualisée, passe de base, ombres, éclairage, brouillard et ciel, translucidité, post-traitement.
2. Produire le G-buffer : attributs de surface par pixel (normale, couleur de base, rugosité, métal, modèle de shading, données spécifiques) et couleur de scène initiale (émissif et ambiant).
3. Évaluer les matériaux : exécuter les graphes de matériaux compilés avec leurs paramètres, sur le chemin classique (un dessin par commande) et sur le chemin de la géométrie virtualisée (calcul par bacs de matériaux).
4. Appliquer les décalcomanies avant ou après la passe de base.
5. Maintenir les données de matériaux côté rendu : tampons de paramètres évalués à partir des instances, mis à jour quand un paramètre change, avec repli sur un matériau par défaut tant que le shader n'est pas prêt.
6. Sélectionner les lumières utiles pour la vue, les trier, construire une grille spatiale de lumières par vue, et fournir ces données à tous les consommateurs (forward, translucides, brouillard volumétrique, cheveux, éclairage stochastique, ombres virtuelles).
7. Calculer l'éclairage direct de chaque lumière : par lumière, par groupe, ou par échantillonnage stochastique.
8. Placer les ombres (classiques et virtuelles) dans la frame et fournir à l'éclairage les masques correspondants.
9. Rendre la translucidité (éclairée par la grille et par un volume d'éclairage) puis enchaîner le post-traitement jusqu'à l'image finale.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Rendu différé (Deferred Shading) | rendu en deux temps : écrire les attributs de surface, puis éclairer | chemin principal desktop |
| Rendu forward | éclairage évalué dans le shader de matériau | secondaire ; ombres rendues avant la passe de base |
| G-buffer | ensemble de cibles de rendu portant les attributs de surface | 5 à 7 cibles selon options |
| Pré-passe de profondeur (Z prepass) | passe de profondeur seule avant la passe de base | forcée complète avec la géométrie virtualisée de l'app de référence, DBuffer ou dithering de LOD en stencil |
| La géométrie virtualisée de l'app de référence | géométrie virtualisée ; ici seulement son interface avec le shading | rastérisation hors périmètre |
| Visibility buffer | texture 64 bits : profondeur + index de cluster + index de triangle | remplace les dessins par matériau pour la géométrie virtualisée |
| Modèle de shading (Shading Model) | formule d'éclairage choisie par pixel | 13 listés + « venant d'une expression » ; au plus 16 |
| Le modèle de matière en couches de l'app de référence | système de matériaux multicouches remplaçant les modèles fixes | G-buffer « adaptatif » (flux d'octets) ou « blendable » |
| Décalcomanie (Deferred Decal), DBuffer | projection de matériau sur la géométrie déjà rendue ; DBuffer = tampon intermédiaire lu par la passe de base | |
| Grille de lumières (Light Grid) | découpage de l'écran en cellules (écran x profondeur logarithmique) listant les lumières qui les touchent | 64 pixels, 32 tranches par défaut |
| Clustered deferred shading | éclairage différé lisant la grille de lumières dans une passe plein écran | désactivé par défaut, à retirer |
| Lumière simple (Simple Light) | lumière ponctuelle dynamique fournie par des primitives (particules) | chemin dédié |
| L'éclairage à très grand nombre de lumières de l'app de référence | éclairage direct stochastique pour très grand nombre de lumières avec ombres | expérimental, désactivé par défaut |
| Stochastic Lighting | infrastructure commune à l'éclairage global de l'app de référence et l'éclairage à très grand nombre de lumières de l'app de référence : historiques, sous-échantillonnage, classification de tuiles | |
| Light function / atlas de light functions | matériau modulant une lumière ; atlas = rendu mutualisé en texture | |
| Virtual Shadow Maps | ombres virtuelles | hors périmètre ; seulement leurs points de contact |
| Volume d'éclairage des translucides | volumes 3D à 2 cascades où l'on injecte les lumières | |
| Material Instance | variante d'un matériau avec valeurs de paramètres propres | constante ou dynamique |
| Material Parameter Collection | jeu de paramètres globaux partagé par des matériaux | |
| Expressions uniformes | sous-graphe constant d'un matériau, évalué côté CPU en tampon de constantes | |
| TSR / TAA | anti-aliasing et upscaling temporels | hors périmètre |

## 4. Flux de bout en bout

### 4.1 Une frame différée avec géométrie virtualisée et lumières mixtes

La frame est construite sur le thread de rendu par une seule grande séquence qui ajoute des passes à un graphe de rendu, puis exécute ce graphe. Un graphe par renderer ; plusieurs renderers (captures de scène) s'enchaînent dans des graphes successifs. L'ordre des passes est l'ordre d'appel, enrichi de conditions. Ordre principal, avec dépendances :

1. **Préparation.** Mise à jour de la scène et envoi des données de primitives au GPU ; vidage des demandes différées de mise à jour des tampons de paramètres de matériaux ; lancement de tâches d'arrière-plan : calcul de visibilité, préparation des ombres dynamiques, requête de visibilité de la géométrie virtualisée, mise à jour de l'atlas de light functions, rassemblement des lumières. La découverte de visibilité conditionne tout ce qui suit.
2. **Tables du ciel et eau.** Si le ciel est configuré « avant la pré-passe », ses tables sont produites ici en recouvrement avec la pré-passe ; sinon avant la passe de base. Les ombres nécessaires aux rayons volumétriques ne sont pas encore prêtes à cet endroit : le code le signale comme dépendance à résoudre.
3. **Pré-passe de profondeur.** Effacement profondeur/stencil, puis dessin des opaques. Le mode dépend de la configuration (rien, opaques non masqués, tous les occluders, tout), forcé en « tout opaque » dès que la géométrie virtualisée, les DBuffer ou le dithering de LOD en stencil sont actifs. Si des objets dynamiques écrivent leur vélocité, ils peuvent être exclus de la pré-passe et dessinés par la passe de vélocité. Une seconde passe de profondeur, avec copie intermédiaire, existe pour certains matériaux.
4. **Géométrie virtualisée, étage visibilité.** Optionnel : mini-rastérisation basse résolution pour amorcer le HZB. Puis culling et rastérisation à deux passes d'occlusion dans le visibility buffer, puis export vers la profondeur de scène, le stencil, la vélocité et un **masque de shading** (une valeur entière par pixel identifiant le bac de matériau). La profondeur de scène est donc complète avant la passe de base.
5. **Préparation CPU des commandes de shading de la géométrie virtualisée de l'app de référence.** Tâches de configuration lancées tôt pour recouvrir le CPU jusqu'à la passe de base.
6. **Occlusion et HZB.** Après la pré-passe si elle est complète, sinon après la passe de base. Le HZB sert au culling de la géométrie virtualisée (image précédente), à la découpe de la grille de lumières, aux tests d'occlusion.
7. **Lumières.** Attente de la tâche de tri ; construction par vue de la liste de lumières empaquetées et de la grille (4.2). Rendu de l'atlas de light functions. Puis volumes de nuages, brouillard local, ciel, capture de ciel, profondeur personnalisée (avant ou après la passe de base).
8. **Ombres précoces et décalcomanies DBuffer.** Ombres seulement en forward ou sur option (incompatible avec les ombres virtuelles). Décalcomanies de l'étape « avant passe de base » dans les trois textures DBuffer ; éventuellement l'occlusion ambiante écran.
9. **Passe de base.** Effacement des cibles du G-buffer, puis par vue : dessins des opaques classiques (commandes en parallèle quand le RHI le permet), puis la passe de la géométrie virtualisée (4.3), puis éditeur et passe du ciel. Passe d'anisotropie séparée si nécessaire (hors du modèle de matière en couches de l'app de référence). Lecture seule de la profondeur si la pré-passe est complète.
10. **Après la passe de base.** Extraction de l'émissif pour l'exposition ; classification du modèle de matière en couches de l'app de référence ; classification de tuiles de l'éclairage stochastique ; copie des canaux d'éclairage depuis le stencil ; passe de profondeur de l'eau ; vélocité manquante ; **décalcomanies GBuffer** (étape « avant éclairage », étape émissive) ; occlusion ambiante ; effacement du stencil. À partir de ce point, la table des textures de scène expose le G-buffer.
11. **Ombres.** En différé, les ombres sont rendues après la passe de base : le marquage des pages virtuelles lit la profondeur et le G-buffer. Rendu des ombres virtuelles, des atlas d'ombres classiques et des cubes de lumières ponctuelles. L'échantillonnage de l'éclairage à très grand nombre de lumières de l'app de référence précède le marquage des pages pour spécialiser les pages demandées.
12. **Éclairage.** Initialisation de la diffusion sous-surface séparée ; éclairage indirect et AO (illumination globale : autre spec) ; ombres indirectes de capsules/champs de distance ; effacement du volume d'éclairage des translucides ; **éclairage direct** par lumière (4.2) ; l'éclairage à très grand nombre de lumières de l'app de référence ; injection des lumières dans le volume des translucides.
13. **Après l'éclairage.** Translucidité de la « couche avant » ; composition de l'indirect ; reflets et ciel sur opaques ; passe de sous-surface ; réfraction rugueuse le modèle de matière en couches de l'app de référence ; diffusion des cheveux.
14. **Atmosphère.** Brouillard volumétrique, volumes hétérogènes, nuages, rayons de lumière, eau à couche unique, ciel, brouillard de hauteur, brouillard local, exposition.
15. **Translucidité.** Tri des triangles, passes de translucidité (4.5), distorsion, vélocité des translucides, mise à l'échelle de la translucidité séparée.
16. **Résolution et post-traitement.** Résolution de la couleur de scène ; conservation de la profondeur et de la couleur pour les traces d'écran de l'image suivante ; post-traitement par vue (4.6) ; extraction des historiques ; libération des historiques précédents.

Les étapes 3-4 produisent la profondeur ; 7 exige le HZB si l'on veut la découpe par occlusion ; 9 exige 3-4 et 8 ; 11 exige 9 et 10 ; 12 exige 10, 11 et le résultat de 7.

### 4.2 Du jeu de lumières à l'éclairage direct

1. **Rassemblement et tri (tâche, thread de travail).** Parcours linéaire de toutes les lumières de la scène : on retient celles dont la couleur n'est pas noire, non statiques valides, visibles dans au moins une vue (frustum et show flags). On ajoute les lumières simples rassemblées auprès des primitives visibles. Chaque lumière reçoit une clé de 32 bits (type, profil IES, light function, canaux d'éclairage, ombrée, simple ou non, éligible au « groupé » ou non, identifiant, pris en charge par l'éclairage à très grand nombre de lumières de l'app de référence en bit de poids fort). Le tri produit des plages contiguës : lumières simples, lumières « groupables », lumières non groupées (ombre, light function non atlas, canaux d'éclairage, ombre de contact), lumières de l'éclairage à très grand nombre de lumières de l'app de référence.
2. **Données par vue (thread de rendu et tâches).** Pour chaque vue : empaquetage de chaque lumière visible en un enregistrement (position, rayon, couleur multipliée par l'exposition et le fondu, direction, angles, identifiant d'ombre virtuelle, indice de la lumière à l'image précédente) ; tableaux séparés en espace vue (position+rayon, direction+angle, plans de rect lights, estimation de poids) ; tableau d'indirection ; sélection d'une seule lumière directionnelle « forward » (par priorité puis intensité) pour les translucides, l'eau et le brouillard ; paramètres de cascades d'ombres classiques pour cette lumière. Tout est téléversé en tampons à chaque frame et par vue.
3. **Grille de lumières (calcul).** Cellules de 64 pixels sur 32 tranches de profondeur à distribution exponentielle, la dernière étendue jusqu'à une distance maximale d'environ 2,1 km (valeur du code, voir 17.2). Chaque cellule teste chaque lumière locale (sphère, cône ou plans de rect lights) contre sa boîte englobante, avec rejet par HZB ; un thread par cellule par défaut, ou un groupe par cellule en option, ou deux niveaux (désactivé par défaut, seuil 128 lumières). Résultat : liste des indices par cellule, stockée en liste chaînée inverse avec un budget global de 32 entrées par cellule en moyenne. La même passe place aussi les captures de reflets et marque la plage des lumières de l'éclairage à très grand nombre de lumières de l'app de référence, avec une marge pour l'échantillonnage. Exécutable en calcul asynchrone (désactivé par défaut).
4. **Éclairage direct, chemin par défaut.** Pour chaque vue : (a) les lumières simples dans une seule passe qui met à jour les données de lumière en boucle ; (b) les lumières groupables, sans ombre, une passe de rastérisation par lumière : géométrie englobante (sphère, cône) ou rectangle plein écran pour la directionnelle, mélange additif dans la couleur de scène, lecture du G-buffer ; (c) pour chaque lumière non groupée, dans l'ordre : création ou effacement du masque d'ombre d'écran, projection des ombres (ou lecture directe des bits de masque des ombres virtuelles qui évite le masque), rendu de la light function dans le masque, puis la passe d'éclairage de la lumière. Chaque lumière allouant au passage un tampon de constantes propre.
5. **Éclairage direct, chemins alternatifs.** « Groupé par grille » (SM6 + ombres virtuelles, désactivé par défaut) : une passe plein écran par type de tuile du modèle de matière en couches de l'app de référence lisant la grille pour les lumières groupables. L'éclairage à très grand nombre de lumières de l'app de référence : voir 4.4.

### 4.3 Du visibility buffer au shading des matériaux (interface)

1. La rastérisation écrit pour chaque pixel profondeur, index de cluster visible, index de triangle (64 bits). Hors périmètre : comment.
2. L'export de profondeur écrit aussi, par pixel, un identifiant de bac de matériau dans le masque de shading (par table des slots de matériaux de chaque primitive).
3. **Registre de bacs.** Chaque couple (shader compilé, liaisons de matériau) est enregistré une fois, avec comptage de références, dans un bac ; en mode « bindless », les bacs au même shader sont regroupés et ne diffèrent que par l'index du tampon de constantes du matériau. Les indices de bac tiennent sur 16 bits, un maximum de 256 matériaux par primitive. Une requête de visibilité CPU par frame, par frustum de vues, marque les bacs possiblement visibles pour éviter d'enregistrer des dispatches inutiles.
4. **Binning GPU** : un passage compte, par bac, les pixels (en mode pixel ou en mode quad 2x2 selon que le shader utilise des dérivées) ; un passage réserve les plages ; un passage disperse les positions des pixels dans la plage de chaque bac ; des arguments de dispatch indirect sont écrits. Il écrit au passage le masque de métadonnées de compression pour effacer rapidement les tuiles non touchées du G-buffer.
5. **Shading.** Un enregistrement CPU, par tâches parallèles réparties sur les threads de travail, d'un dispatch de calcul indirect par bac ou groupe visible, avec liaisons de matériau ; chaque dispatch lit le visibility buffer, reconstitue la géométrie du triangle (interpolation des attributs), exécute le graphe de matériau et écrit le G-buffer en UAV. Sur les plateformes qui le permettent, des « bundles » de shaders ou des work graphs remplacent la boucle d'enregistrement ; Metal SM6 n'annonce ni l'un ni l'autre dans la configuration lue `[à vérifier côté RHI]`.
6. Le G-buffer est ensuite indistinguable de celui du chemin classique pour l'éclairage. Un shading rate (variable) logiciel ou matériel peut réduire le nombre de pixels shadés.

### 4.4 l'éclairage à très grand nombre de lumières de l'app de référence, survol

Pour chaque vue : (1) classification de tuiles 8x8 par complexité de matériau ; (2) sous-échantillonnage de profondeur/normale, par défaut en demi-résolution (2x2), avec reprojection de l'historique ; (3) génération d'échantillons : un thread par pixel sous-échantillonné parcourt les lumières de la cellule de grille réservées à l'éclairage à très grand nombre de lumières de l'app de référence, estime un poids (luminance de la couleur, atténuation, rapport à un seuil minimal) pour rejeter les lumières négligeables, puis choisit, par échantillonnage stratifié sur bruit bleu, quatre lumières par pixel (valeur par défaut) en tenant compte d'un hash de visibilité par tuile issu de l'image précédente pour éviter de rééchantillonner des lumières cachées ; (4) un rayon d'ombre par échantillon, par la technique choisie par lumière (ray tracing matériel, champs de distance logiciels, ombres virtuelles, traces d'écran) ; (5) shading des échantillons visibles, au passage accumulation dans la couleur de scène ; (6) débruitage temporel puis spatial. Volume du brouillard, volume des translucides, couche avant, cheveux, light functions, profils IES, canaux d'éclairage sont couverts. Limites : au plus 32768 lumières locales ; les directionnelles exclues par défaut ; désactivé par défaut au niveau projet ; exige du ray tracing (matériel ou logiciel) ou des ombres virtuelles.

### 4.5 Translucidité

Sur les commandes de dessin classiques, tri par distance, axe ou Z projeté par vue, mis à jour à chaque frame. Sept types de passe : standard, modulé, après profondeur de champ, après profondeur de champ modulé, après flou de mouvement, holdout, tout. Chaque type peut rendre à résolution réduite puis être remonté, selon la configuration. L'éclairage d'un translucide combine : la grille de lumières par pixel (boucle sur les lumières de la cellule), la lumière directionnelle forward, un volume d'éclairage (2 cascades, 64³, 1500 et 5000 unités) alimenté par injection de lumières (par lot ou une par une), et les volumes de l'éclairage à très grand nombre de lumières de l'app de référence ou de l'éclairage global de l'app de référence quand ils sont actifs. Un tri de triangles par instance et un OIT par pixels triés existent en option. Les caméras sous l'eau et le ray tracing ajoutent des « vues » de translucidité.

### 4.6 Post-traitement, vue d'ensemble

Par vue : chaîne de matériaux de post-traitement avant bloom, profondeur de champ, anti-aliasing et upscaling temporels (TSR/TAA), flou de mouvement, sous-échantillonnages pour le bloom, exposition locale, histogramme ou adaptation basique, bloom (convolution FFT ou pyramide), reflets d'objectif, combinaison de LUT de colorimétrie, tonemap, FXAA ou SMAA, matériaux de post-traitement après tonemap, mise à l'échelle spatiale, puis visualisations de débogage et dessin d'aides. Les passes sont activées par une séquence configurable ; les extensions de vue peuvent s'insérer entre elles.

### 4.7 Changement d'un paramètre de matériau (chemin court)

1. Le thread de jeu modifie la valeur sur l'instance ; si elle est identique, rien ne se passe.
2. Sinon, une commande de rendu est postée par paramètre modifié, qui met à jour la valeur du représentant côté rendu puis invalide son cache d'expressions et l'ajoute à un ensemble « à réévaluer ». L'invalidation attend d'abord la fin de la tâche asynchrone globale de mise à jour des caches et des tâches de graphe asynchrones en cours.
3. Au prochain point de vidage (mise à jour des primitives de la scène, rendu d'un élément isolé, changement de qualité), tous les représentants de l'ensemble sont réévalués ensemble, éventuellement dans une tâche d'arrière-plan : les expressions constantes du matériau sont calculées sur CPU dans un tampon temporaire de la pile mémoire, puis copiées dans le tampon de constantes existant, mis à jour en place (créé seulement s'il est absent ou si sa structure change). Les piles de textures virtuelles et collections de textures sont (ré)allouées au passage.
4. Les paramètres d'une collection de paramètres de matériau suivent un chemin plus économe : mises à jour différées, fusionnées par frame, un tampon par collection mis à jour en place.

### 4.8 Chemin « rien ne change » et chemins dégradés

Rien ne change : le graphe est reconstruit en entier, les lumières retriées, rempaquetées, retéléversées et la grille recalculée pour chaque vue ; le G-buffer est redessiné ; seules les ombres virtuelles ont un cache persistant, hors périmètre. Matériau dont le shader n'est pas prêt : repli immédiat sur un matériau par défaut (les shaders complets sont attendus en arrière-plan) ; une lumière dont le shader précompilé manque utilise un shader « ubershader » générique. Dépassement de capacité de la grille de lumières : avertissement unique dans le journal, puis lumières perdues dans certaines cellules.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | primitives visibles, commandes de dessin classiques, données d'instances | scène, culling | par frame | le contrat de géométrie est hors périmètre |
| entrée | résultats du rastériseur de la géométrie virtualisée : visibility buffer, clusters visibles, bacs raster | géométrie virtualisée | par frame, par vue | |
| entrée | lumières de la scène (propriétés, visibilité, ombres demandées) et lumières simples | scène, FX | par frame | |
| entrée | représentants de matériaux, tampons de constantes, shaders, repli | matériaux, shaders | par changement | |
| entrée | HZB et historiques par vue | culling, upscaling | par frame | |
| entrée | tampons de pages et masques d'ombres virtuelles | ombres virtuelles | par frame | |
| entrée | indirect et AO (cache de surface, reflets) | illumination globale | par frame | |
| sortie | profondeur, stencil, vélocité, G-buffer, couleur de scène | tous les consommateurs de la scène, post-traitement | par frame | table de textures de scène à contenu progressif |
| sortie | grille de lumières, liste de lumières par vue, lumière forward, volume d'éclairage des translucides | translucides, brouillard, cheveux, l'éclairage à très grand nombre de lumières de l'app de référence, ombres virtuelles | par frame | |
| sortie | masque de shading, HZB | éclairage, culling de l'image suivante | par frame | |
| sortie | image finale | présentation | par frame, par vue | |
| sortie | extractions d'historiques | image suivante | par frame | |

Ce qu'attendent les autres systèmes : un G-buffer complet avant toute lecture d'éclairage ; la liste des lumières et la grille disponibles avant la passe de base pour les translucides et le brouillard (la grille n'a pas besoin du G-buffer) ; une profondeur stable avant le marquage des pages d'ombres ; la possibilité d'insérer des passes d'extension à des points nommés (avant la passe de base, après les opaques, après la translucidité, avant le post-traitement).

## 6. Modèle d'exécution

Threads : le thread de jeu poste des commandes (dont les mises à jour de paramètres : une commande par valeur) ; le thread de rendu exécute la construction de la frame, la requête de visibilité de la géométrie virtualisée, l'empaquetage des lumières par vue et pose les tâches ; des workers du système de tâches exécutent la visibilité, le tri des lumières, le rassemblement des ombres, la construction des commandes de dessin, l'enregistrement des dispatches de shading, la mise à jour des caches de matériaux ; le graphe de rendu s'exécute ensuite avec enregistrement parallèle dans des listes de commandes (jusqu'à 8 par défaut). Le tri des lumières attend la fin du calcul des ombres dynamiques et de l'atlas de light functions.

Propriété : le thread de rendu possède les représentants de rendu, les tampons de constantes et le registre de bacs ; les workers lisent des vues immuables ou écrivent dans des tableaux qu'ils possèdent le temps d'une tâche ; les verrous sont par représentant de matériau et sur le registre de bacs visibles.

Synchronisations : attente de la tâche de tri avant la grille ; attente des tâches de configuration de la géométrie virtualisée de l'app de référence avant la passe de base ; vidage du cache de matériaux avant la mise à jour de scène ; attente de la tâche globale de cache de matériaux dans l'invalidation ; passage de la visibilité au dessin.

Parallélisme possible : pré-passe en parallèle avec les tables du ciel ; calcul asynchrone pour la grille, l'AO, l'éclairage à très grand nombre de lumières de l'app de référence (échantillons, volumes), l'éclairage global de l'app de référence, nuages, effacement du volume des translucides ; enregistrement des dessins en listes parallèles par passe. Non parallèles : l'ordre des passes d'un graphe, la lecture de la profondeur avant le marquage des pages.

## 7. Mémoire

- Par frame, dans les arènes du graphe de rendu : listes de lumières par vue (autant d'enregistrements que de lumières visibles), tableaux en espace vue, tampon d'indirection, grille (nombre de cellules maximal x tranches x 32 entrées, plus la liste chaînée, dimensionnée sur l'étendue maximale des cibles de scène pour éviter de réallouer en résolution dynamique), tampons de dispatch indirect et de binning (de l'ordre de 8 octets par pixel de vue pour les positions), masque de shading (4 octets/pixel), volume d'éclairage des translucides.
- Index de lumière : 16 bits si le RHI sait convertir les types à la lecture de tampon, 32 bits sur Metal (pas de conversion annoncée) : la mémoire de la grille double sur la plateforme de référence.
- G-buffer : cible de lumière 11:11:10 ; cible de normale 10:10:10:2 ; cible de métal, spéculaire, rugosité et identifiant de modèle de shading ; cible de couleur de base 8 bits sRGB (ou 16 bits en haute précision) avec occlusion ambiante ou irradiance indirecte ; cible de données spécifiques au modèle ; cible de facteurs d'ombre précalculés si éclairage statique ; cible de tangente et d'anisotropie ; vélocité optionnelle 16:16. Le modèle de matière en couches de l'app de référence adaptatif : 80 octets par pixel par défaut (entre 20 et 256, multiples de 4), nombre de « closures » par pixel limité par plateforme (1) et par projet (4) ; seules lumière, vélocité, ombre précalculée et eau restent en cibles de rendu.
- DBuffer : trois textures 8 bits par composante plus masque.
- Matériaux : un tampon de constantes par représentant et par niveau de fonctionnalité, durée de vie multi-frame ; tables de paramètres des instances (16 octets par entrée de nom, limites 32767 index et 16384 noms par type) ; table GPU de slots de matériaux par primitive avec téléversement incrémental.
- Indirections sur le chemin chaud : lumière → représentant de lumière → empaquetage ; bac → pipeline de shading → représentant de matériau → tampon de constantes (pointeur ou index bindless copié dans les métadonnées de bac).

## 8. Invariants

- **INV-1.** Le G-buffer est complet et la profondeur finale connue avant tout éclairage direct.
- **INV-2.** Chaque pixel opaque porte un identifiant de modèle de shading valide ; le nombre de modèles ne dépasse pas la largeur du champ qui les stocke (16).
- **INV-3.** Avec la géométrie virtualisée, une pré-passe complète a lieu ; la passe de base n'écrit pas la profondeur dans ce cas.
- **INV-4.** Les lumières d'un tri donné forment des plages contiguës dans l'ordre : simples, groupables, non groupées, l'éclairage à très grand nombre de lumières de l'app de référence.
- **INV-5.** Toute lumière visible apparaît dans la liste par vue exactement une fois, et l'indice de grille la désigne dans cette liste.
- **INV-6.** Une lumière prise en charge par l'éclairage à très grand nombre de lumières de l'app de référence n'est pas éclairée par le chemin par lumière.
- **INV-7.** Les lumières éclairent par mélange additif, sans ordre significatif entre elles.
- **INV-8.** Un représentant de matériau ne peut pas être évalué pendant qu'une mise à jour de son cache est en cours sur un autre thread.
- **INV-9.** Un bac de shading enregistré a au moins une référence ; le dernier retrait libère l'indice.
- **INV-10.** Une décalcomanie n'est évaluée que dans l'étape pour laquelle elle est déclarée.
- **INV-11.** La grille de lumières est calculée avec la vue courante ; les index stables de lumière à l'image précédente servent seulement à guider les historiques.

## 9. Cas limites et pièges

- **CL-1. Pré-passe forcée complète.** Activer les DBuffer, le dithering de LOD en stencil ou la géométrie virtualisée impose de dessiner deux fois la géométrie classique (profondeur puis base). Un projet sans géométrie virtualisée paie ce doublon seulement pour des raisons de configuration.
- **CL-2. HZB indisponible pour la grille.** Sans pré-passe complète, le HZB n'existe pas à l'étape de la grille ; la découpe par occlusion est silencieusement désactivée et les cellules cachées gardent leurs lumières.
- **CL-3. Dernière tranche de profondeur.** Elle est étendue jusqu'à la distance maximale, donc ses boîtes sont très larges et la découpe y est mauvaise ; une lumière lointaine y apparaît dans trop de cellules.
- **CL-4. Dépassement d'indices.** Au-delà de 65 536 lumières (16 bits) ou du budget global de liens, des lumières sont perdues. Deux avertissements distincts, rapportés à retard depuis le GPU : celui du dépassement du budget d'entrées par cellule repart à chaque fois que le budget en vigueur dépasse le plus haut budget déjà signalé en dépassement (il est donc silencieux tant que la capacité ne monte pas, puis reparle à chaque nouveau plus haut niveau) ; celui du dépassement du budget de liens n'est émis qu'une fois pour toute la session.
- **CL-5. Plus d'une directionnelle.** Une seule est « la lumière forward » pour translucides, eau et brouillard (priorité puis intensité) ; l'éditeur avertit, le jeu non.
- **CL-6. Light function non compatible avec l'atlas.** La lumière quitte le chemin groupé et coûte une passe de masque d'ombre propre.
- **CL-7. Shader de lumière non précompilé.** Le chemin utilise une version ubershader plus lente jusqu'à ce que la bonne variante soit prête.
- **CL-8. Matériau non compilé.** Repli sur un matériau par défaut ; la surface change d'aspect plusieurs frames puis « saute ».
- **CL-9. Pointeur de constantes périmé.** Les bacs de shading copient le pointeur (ou l'index bindless) du tampon de constantes ; recréer ce tampon (changement de structure, recompilation) sans réenregistrer le bac laisse un état périmé, d'où un numéro de série et une validation optionnelle.
- **CL-10. Paramètre modifié plusieurs fois dans la frame.** Chaque modification identifiable de la valeur poste une commande et marque le cache ; la réévaluation est fusionnée, mais le coût de la file de commandes et des invalidations (attente) reste par modification.
- **CL-11. Matériaux le modèle de matière en couches de l'app de référence complexes.** Plus les matériaux ont de « closures », plus les tuiles classées « complexes » augmentent ; le chemin non groupé fait alors une passe d'éclairage par type de tuile présent et par lumière.
- **CL-12. Ombres et ciel.** Les tables du ciel sont produites avant que les ombres existent ; les rayons volumétriques de ces tables ne voient pas d'ombre de la frame.
- **CL-13. Résolution dynamique.** Les tampons de grille et de G-buffer sont dimensionnés sur la taille maximale ; la résolution dynamique ne réduit pas la mémoire mais évite la réallocation.
- **CL-14. Translucide dans l'eau et sous l'eau.** L'ordre des étapes change selon la position de la caméra : translucidité sous l'eau avant l'eau, au-dessus après.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Parcours et tri de toutes les lumières | travail inutile (scène immobile) | chaque frame | nombre de lumières x nombre de vues |
| Empaquetage et téléversement des lumières par vue | allocation, I/O | chaque frame, par vue | lumières visibles ; tampon de données de taille égale au plus grand identifiant de lumière |
| Grille de lumières (calcul) | travail GPU | chaque frame, par vue | cellules x lumières locales (un thread par cellule parcourt toutes les lumières) |
| Une passe de rastérisation par lumière non groupée | indirection, travail GPU, CPU | chaque frame, par vue | nombre de lumières, surface à l'écran, relectures du G-buffer et de la couleur de scène |
| Masque d'ombre d'écran par lumière ombrée | travail GPU | chaque frame | lumières ombrées x pixels concernés ; chaque lumière ajoute d'autres passes (effacement, projection, light function) |
| Rendu des cartes d'ombre classiques | travail GPU, CPU | chaque frame | lumières ombrées ; 6 passes par lumière ponctuelle ; coût de dessin de la géométrie par ombre |
| Tampon de constantes par lumière | allocation | chaque frame | nombre de lumières non groupées |
| Dessins classiques | CPU (enregistrement) | chaque frame | nombre de commandes de dessin distinctes (objets x matériaux), deux fois avec pré-passe |
| Culling d'instances et arguments indirects | travail GPU | chaque frame | instances |
| Shading de la géométrie virtualisée : binning | travail GPU | chaque frame | pixels |
| Shading de la géométrie virtualisée : enregistrement | CPU (tâches) | chaque frame | bacs ou groupes visibles |
| Requête de visibilité des bacs | CPU (verrou court, table de hachage) | chaque frame | primitives de la géométrie virtualisée |
| Réévaluation des expressions de matériaux | CPU, allocation temporaire, attente | à chaque changement de paramètre | représentants modifiés x tailles de leurs tampons |
| Commandes de rendu de paramètres | thread / file | à chaque modification | nombre de paramètres modifiés |
| Décalcomanies | CPU (un dessin par décalcomanie), GPU | chaque frame | décalcomanies visibles x étapes |
| Passe d'éclairage le modèle de matière en couches de l'app de référence | passes multiples | chaque frame | types de tuiles x lumières non groupées |
| Translucidité | CPU (tri), GPU (overdraw x boucle de lumières) | chaque frame | commandes translucides, lumières par cellule, overdraw |
| L'éclairage à très grand nombre de lumières de l'app de référence | GPU | chaque frame | pixels sous-échantillonnés x échantillons ; boucle sur les lumières de la cellule ; rayons |
| Post-traitement | GPU | chaque frame | pixels, nombre de passes activées |
| Reconstruction du graphe de rendu | CPU (allocation en arène) | chaque frame | nombre de passes et de vues |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SHG-F1` | L'éclairage direct par défaut est une passe de rastérisation par lumière et par vue | pour chaque lumière non groupée : géométrie englobante, relecture du G-buffer, mélange additif sur la couleur de scène ; les lumières ombrées y ajoutent effacement, projection, light function | coût CPU et GPU linéaire en nombre de lumières, lectures répétées du G-buffer ; mille lumières avec ombres impraticables | D7 | haute |
| `SHG-F2` | Quatre chemins d'éclairage direct coexistent avec règles d'éligibilité par lumière | simples, « groupé par grille » (désactivé et annoncé comme retiré), par lumière, l'éclairage à très grand nombre de lumières de l'app de référence ; clé de tri encodant l'éligibilité | combinatoire de tests et de chemins ; la grille existe sans être le chemin principal de l'éclairage | hors liste | moyenne |
| `SHG-F3` | Rien n'est conservé d'une frame à l'autre pour les lumières | parcours linéaire des lumières, tri, rempaquetage et téléversement par vue, grille recalculée | une scène immobile avec beaucoup de lumières coûte autant qu'une scène animée | D16 | haute |
| `SHG-F4` | Limites de la grille de lumières mal signalées et paramètres fixes | index sur 16 bits (32 sur Metal), budget global de liens, dernière tranche étendue, cellules de 64 pixels sans adaptation, test de toutes les lumières par cellule, avertissement des liens unique pour la session et avertissement des entrées répété seulement quand la capacité monte | pertes de lumières silencieuses, découpe médiocre au loin, coût en cellules x lumières ; mémoire doublée sur Metal | hors liste | haute |
| `SHG-F5` | Le chemin classique du shading reste piloté par le CPU | un dessin enregistré par commande distincte (objet x matériau) malgré le culling GPU d'instances ; pré-passe complète forcée qui double la géométrie | CPU proportionnel aux matériaux distincts ; géométrie dessinée deux fois | D7 | haute |
| `SHG-F6` | Le shading de la géométrie virtualisée enregistre un dispatch CPU par bac visible chaque frame | requête de visibilité CPU, tri des commandes, enregistrement parallèle ; état de matériau dupliqué (pointeur de constantes dans le bac) avec numéro de série et validation | coût CPU qui croît avec les matériaux distincts ; risque d'état périmé ; fonctions de bundle ou work graph hors Metal | D7 | moyenne |
| `SHG-F7` | Mise à jour des paramètres d'instance non regroupée côté jeu et bloquante côté rendu | une commande par valeur modifiée ; l'invalidation attend la tâche globale et les tâches de graphe asynchrones ; réévaluation de tout l'ensemble des constantes ; invalide aussi la sortie du path tracer | latence et stalls du thread de rendu pour des changements fréquents (animation de paramètres) | hors liste | moyenne |
| `SHG-F8` | L'ordre de la frame est l'ordre du code d'une fonction géante | dépendances implicites ; occlusion appelée en trois endroits selon la pré-passe ; ombres tôt en forward, tard en différé ; tables du ciel avant ou après ; un ordre que le code laisse non résolu | difficulté de vérifier les dépendances et d'ajouter une étape sans régression ; options mutuellement incompatibles | hors liste | moyenne |
| `SHG-F9` | Les décalcomanies sont dessinées une par une | un cube par décalcomanie et par étape, tri par ordre, mélange sur le G-buffer ou DBuffer | CPU et overdraw proportionnels au nombre de décalcomanies ; DBuffer impose la pré-passe complète | D7 | moyenne |
| `SHG-F10` | Multiplication des passes par type de tuile du modèle de matière en couches de l'app de référence | tri par type de tuile en critère externe du chemin non groupé ; stencil écrit et effacé à plusieurs endroits | passes d'éclairage = lumières x types de tuile ; G-buffer large (80 octets par pixel par défaut) | D7 | moyenne |
| `SHG-F11` | Translucidité triée et éclairée à plein coût chaque frame | clés de tri recalculées par vue sur toutes les commandes translucides ; boucle de lumières par pixel ; plusieurs types de passes | CPU et GPU fonction de l'overdraw et du nombre de lumières par cellule | D16 | moyenne |
| `SHG-F12` | L'éclairage à très grand nombre de lumières de l'app de référence garde un coût en lumières par cellule | boucle sur toutes les lumières de la cellule par pixel sous-échantillonné ; exige RT ou champs de distance ou ombres virtuelles ; fantômes liés à l'historique | seule la partie des rayons est à coût constant ; expérimental, pas de directionnelles par défaut | hors liste | moyenne |
| `SHG-F13` | Le shader d'éclairage et celui du groupé ont des dimensions de permutation très larges | 15 dimensions pour le shader de lumière ; shader groupé à 11 s de compilation moyenne ; repli ubershader quand le PSO manque | compilation lente, variantes rares tard, repli plus lent | D6 | basse |
| `SHG-F14` | Le G-buffer dépend de la configuration | cibles et ordre variables selon vélocité, tangente, ombre précalculée, le modèle de matière en couches de l'app de référence adaptatif ou blendable ; plusieurs formats de précision | chaque consommateur gère plusieurs mises en page ; tests multipliés | hors liste | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Chemin forward complet en parallèle du différé**, avec ombres rendues avant la passe de base, brouillard volumétrique avant, lumière directionnelle unique : surcoût de maintenance, usage minoritaire sur desktop.
- **Éclairage précalculé (lightmaps, cache d'éclairage indirect)** multipliant les variantes de la passe de base : hors cible.
- **Une seule lumière directionnelle « forward »** choisie par priorité et intensité, avec avertissement seulement dans l'éditeur.
- **Mise en page de G-buffer variable**, héritée de formats historiques, au lieu d'une mise en page décidée une fois.
- **Light functions rendues dans le masque d'écran** quand elles ne tiennent pas dans l'atlas.
- **Réécriture complète du graphe et des listes de lumières chaque frame** même sans changement (hors défaut principal).
- **Pointeurs de tampons de constantes recopiés dans des tables à durée de vie plus longue** : contrainte du modèle de liaison classique.
- **Une commande de rendu par paramètre modifié**.
- **Limite de 16 modèles de shading dans un champ de 16 bits** : contrainte d'encodage.
- **Chemin groupé par grille retiré mais encore compilé** : traîne d'une expérimentation.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Une pré-passe qui fournit une profondeur complète avant la passe de base, et un visibility buffer pour la géométrie virtualisée : plus de dessins sur les pixels cachés.
- Le **shading par bacs de matériaux** : on trie les pixels par matériau sur GPU puis on shade avec une occupation régulière, en mode pixel ou quad selon les dérivées. C'est l'idée la plus transposable du chemin de la géométrie virtualisée.
- Le tri des lumières par clé compacte qui produit des plages contiguës par type de traitement, et la **fusion des lumières simples** dans une seule passe.
- Une grille de lumières unique partagée par tous les consommateurs (forward, translucides, brouillard, cheveux, l'éclairage à très grand nombre de lumières de l'app de référence, ombres virtuelles), avec découpe par HZB, liste chaînée pour éviter une limite par cellule, et distribution exponentielle de la profondeur.
- L'**échantillonnage stochastique guidé par historique** : poids estimé par lumière, rejet des lumières sans effet, échantillonnage stratifié sur bruit bleu, guidage par ce qui était visible à l'image précédente.
- Les **ombres virtuelles lues directement par bits de masque**, qui évitent le masque d'écran.
- Les **expressions uniformes** : évaluer les constantes d'un matériau une fois par changement et non par pixel ou par frame ; mises à jour différées et fusionnées pour les collections ; réévaluation possible en tâche d'arrière-plan.
- Le **repli immédiat** sur un matériau ou un shader générique plutôt qu'un blocage pendant la compilation.
- L'**atlas de light functions** dédupliqué par matériau.
- Le **calcul asynchrone** pour la grille, l'indirect, l'éclairage à très grand nombre de lumières de l'app de référence et les effacements.
- La **classification de tuiles** de complexité de matériau (simple, unique, complexe, complexe spécial) pour limiter le coût aux pixels qui le demandent.
- La dimension des tampons sur la taille maximale pour éviter les réallocations en résolution dynamique.
- L'outillage de visualisation : complexité de lumière, grille de lumières, buffers de scène, visualisation de la géométrie virtualisée, modèles de shading, complexité des shaders.

## 14. Exigences et questions pour le design

**Exigences**

- **EX-1.** Les dépendances entre étapes de frame sont explicites, vérifiables et testables ; ajouter une étape ne modifie pas silencieusement l'ordre des autres. (D8)
- **EX-2.** Le coût de l'éclairage direct ne croît pas par passe CPU avec le nombre de lumières ; il est borné par pixel et par cellule, non par lumière. (D7)
- **EX-3.** Une lumière avec ombre, avec light function ou avec canal d'éclairage ne multiplie pas le nombre de passes de la frame.
- **EX-4.** Les limites de lumières par cellule et par vue sont documentées, mesurables par commande, et leur dépassement est signalé de façon répétée et dégrade de manière définie, jamais par perte silencieuse.
- **EX-5.** Scène et lumières immobiles : pas de tri, de rempaquetage, de téléversement ni de recalcul de grille qui n'est pas nécessaire. (D16)
- **EX-6.** Aucune allocation tas par frame dans les chemins chauds de l'éclairage et du shading (listes de lumières, grille, commandes). (D4)
- **EX-7.** Le coût CPU du shading des matériaux ne croît pas avec le nombre de matériaux distincts visibles, ou la croissance est bornée et mesurée. (D7)
- **EX-8.** Modifier un paramètre de matériau est amorti en O(1) par paramètre ; les modifications d'une frame sont regroupées ; aucune attente bloquante du thread de rendu sur une tâche d'arrière-plan.
- **EX-9.** Un matériau ou un shader non prêt n'arrête jamais la frame ; le repli est défini et observable ; aucune compilation en cours de jeu. (D6)
- **EX-10.** Les décalcomanies ne coûtent pas un dessin CPU chacune. (D7)
- **EX-11.** Le contrat du G-buffer (contenu, formats, modèles de shading, canaux) est fixé en un endroit et testé ; le nombre de modèles de shading n'est pas limité par un champ trop étroit.
- **EX-12.** Les mêmes données de lumières servent aux chemins opaques, translucides, brouillard et stochastique ; une lumière n'est empaquetée qu'une fois par vue.
- **EX-13.** La plateforme de référence est macOS/Metal d'abord ; toute fonction qui suppose un bundle de shaders, un work graph, un test de bornes de profondeur ou une conversion de type de tampon doit avoir une alternative sur Metal.
- **EX-14.** Toute étape, tout réglage et tout état de ce système est pilotable et lisible par commande (section 16). (PIL-1, PIL-4)

**Questions pour le design**

- **Q-1.** Tout l'opaque passe-t-il par un buffer de visibilité et un shading par bacs, ou un chemin classique à G-buffer subsiste-t-il pour certains cas (cheveux, eau, géométrie non virtualisable) ?
- **Q-2.** Quel est le contenu minimal du G-buffer pour les modèles de shading que le moteur supportera, et comment étendre les modèles sans casser le format ?
- **Q-3.** Comment décider quelles lumières ont des ombres, quelles lumières sont stochastiques et lesquelles sont groupées, et qui en tient la politique (projet, lumière, budget par frame) ?
- **Q-4.** Quelle structure spatiale pour sélectionner les lumières par pixel (grille écran x profondeur, autre découpage), avec quelle résolution et quelle règle de dégradation ?
- **Q-5.** Que garder d'une frame à l'autre pour les lumières (listes, grille, tri) et comment en détecter l'invalidation ?
- **Q-6.** Les décalcomanies sont-elles évaluées dans la passe de base, dans une passe dédiée, ou fusionnées avec l'éclairage, et sur quelle structure de visibilité ?
- **Q-7.** Quel modèle de mise à jour des paramètres de matériaux (instances constantes et dynamiques, collections) concilie lots par frame, accès concurrents et absence d'état périmé dans les structures qui copient des adresses ?
- **Q-8.** Comment représenter le coût par matériau et par frame et l'exposer aux outils (par matériau, par bac, par lumière) ?
- **Q-9.** Quelle place pour le calcul asynchrone sur Metal, et comment ordonner grille, indirect, éclairage direct et translucidité sans sérialiser inutilement ?
- **Q-10.** Comment représenter l'ordre de frame de sorte que les options (forward, ombres précoces, ciel, occlusion avant ou après) ne créent pas des variantes d'ordre non testées ?
- **Q-11.** Le design vise-t-il un seul G-buffer pour tous les matériels, ou une variante pour GPU à tuiles ?
- **Q-12.** Le chemin groupé par grille doit-il subsister comme chemin de série ?

## 15. Limites de cette spec

- **Non lu :** les formules d'éclairage (modèles de shading, rect lights, IES, transmission) dans les shaders ; le détail de la projection des ombres classiques (cascades, preshadow, capsules) ; le débruitage et l'état temporel de l'éclairage à très grand nombre de lumières de l'app de référence en détail ; l'encodage bit à bit du modèle de matière en couches de l'app de référence ; les shaders de la géométrie virtualisée côté shading ; l'eau à couche unique, le brouillard volumétrique, les nuages, le ciel, les cheveux (seulement leur place dans la frame) ; le post-traitement pass par pass.
- **Lu depuis (section 17) :** le chemin d'éclairage groupé par grille en entier, la grille de lumières (valeurs, distance maximale, découpe par profondeur), les contraintes du G-buffer sur les GPU à tuiles. Restent non lus : le gain mesuré du chemin groupé ; ce que le pilote Apple fait de la mémoire de tuile (hors du source).
- **À vérifier :** les points marqués dans la section 17 ; ont été établis le 5 décembre 2026 : l'absence côté Metal des groupes de commandes pré-enregistrées et des graphes de travail, la distance maximale de la grille, le test de bornes de profondeur sur Metal, l'interaction de la grille avec la pyramide de profondeur.
- **Dépend d'autres specs :** culling, GPU Scene, requêtes de visibilité (scène) ; rastérisation et streaming de la géométrie virtualisée (géométrie virtualisée) ; permutations de shaders, PSO, compilation (shaders et pipelines) ; ombres virtuelles ; illumination globale et reflets ; upscaling temporel ; render graph. Le ciel, l'atmosphère, les nuages, le brouillard, les ombres classiques, le post-traitement et la transparence sont décrits dans `ombres-ciel-et-image` ; ils ne le sont ici que par leur place dans la frame. Lus depuis dans cette spec : les cascades et le cache des ombres classiques, la loi de découpe, la projection et son filtrage, les tables du ciel, les nuages, le brouillard volumétrique, le tri et l'éclairage des translucides, l'ordre du post-traitement, l'exposition et la pré-exposition.
- Les réglages par défaut cités sont ceux lus dans le code de cette version ; les profils de qualité peuvent les modifier.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Presque tous les leviers de l'app de référence sur ce système sont des réglages de console (variables et commandes) ou des propriétés d'éditeur ; le calcul lui-même (ordre des passes, politique de tri, empaquetage) n'est pas pilotable autrement que par code.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Choisir le mode de pré-passe de profondeur | réglage | console, réglages de projet | oui | sans effet à chaud sur certains modes |
| Choisir le mode de nettoyage de la scène avant la passe de base | réglage | console | oui | |
| Activer la passe de base parallèle | réglage | console | oui | |
| Forcer l'écriture de profondeur en passe de base | réglage de débogage | console | oui | |
| Choisir le format de précision du G-buffer | réglage | console | oui | |
| Format du G-buffer le modèle de matière en couches de l'app de référence, octets par pixel, closures par pixel | réglage | réglages de projet, console en lecture seule | partiel | lecture seule à l'exécution |
| Taille de cellule, nombre de tranches, budget par cellule de la grille de lumières | réglage | console | oui | |
| Liste chaînée, culling HZB, deux niveaux, calcul asynchrone, distance maximale de la grille | réglage | console | oui | |
| Mode de tampon de lumières (locales, avec directionnelles, index stables) | réglage | console | oui | |
| Visualiser la grille et le nombre de lumières par cellule | action | console, mode d'optimisation de l'éditeur | partiel | grille : seulement dans l'éditeur |
| Visualiser la complexité de lumières, le culling des lumières, les modèles de shading, les buffers de scène, la géométrie virtualisée | action | console, modes de vue de l'éditeur | partiel | |
| Activer ou non l'éclairage global, direct, différé ; chaque type de lumière ; light functions ; profils IES ; ombres dynamiques | réglage | console, indicateurs d'affichage | oui | |
| Activer l'éclairage à très grand nombre de lumières de l'app de référence (projet, volume, post-process), nombre d'échantillons, méthode d'ombre, résolution d'échantillonnage | réglage | console, volume de post-traitement, propriété de lumière | partiel | par lumière : éditeur ou script |
| Réinitialiser l'historique de l'éclairage à très grand nombre de lumières de l'app de référence, fixer son index de frame | action / réglage | console | oui | |
| Visualiser le coût de l'éclairage à très grand nombre de lumières de l'app de référence, ses rayons, ses lumières | action | console, éditeur | partiel | |
| Activer le clustered deferred | réglage | console | oui | annoncé comme à retirer |
| Activer le volume d'éclairage des translucides, sa résolution, ses distances, son filtre | réglage | console | oui | |
| Activer la translucidité séparée et sa résolution | réglage | console | oui | |
| Activer le tri de triangles ou l'OIT | réglage | console, projet | partiel | OIT : projet |
| Activer les décalcomanies DBuffer ; seuils de normale | réglage | console, projet | partiel | |
| Régler les paramètres d'un matériau sur une instance dynamique | action | script (graphe visuel), code | non | pas de commande générique de console |
| Lire la valeur d'un paramètre de matériau | lecture | script, code, éditeur | partiel | |
| Régler une collection de paramètres de matériau | action | script, code | non | |
| Propriétés des lumières : couleur, intensité, rayon, ombres, light function, canaux, l'éclairage à très grand nombre de lumières de l'app de référence | réglage | éditeur, script, API distante, code | partiel | pas de commande console pour une lumière précise |
| Compteurs : nombre de lumières groupées, non groupées, ombrées ; durées par passe ; compteurs de bacs de shading | lecture | console de statistiques, CSV, traces GPU | partiel | |
| Capturer une frame (outil de capture graphique) ; dumper toutes les ressources | action | console | oui | |
| Afficher le nom des événements de dessin | réglage | console | oui | surcoût |
| Choisir l'ordre des passes ou le brancher de ses extensions | réglage | code seulement | non | trou à ne pas reproduire |
| Forcer la réévaluation d'un matériau ou vider les caches de matériaux | action | code, console de recompilation | partiel | |

Les actions qui n'existent que par code ou que par l'éditeur (ordre des passes, politique de tri, empaquetage, choix d'une lumière précise) sont les trous que le moteur Rust ne doit pas reproduire.

## 17. Lectures complémentaires du 5 décembre 2026 (DEC-290) : éclairage groupé par grille, grille de lumières, G-buffer sur GPU à tuiles

Cette section comble ce que la section 15 annonçait pour le design de l'éclairage. Rien n'a été mesuré ; chaque chiffre est lu dans le code ou la configuration livrée.

### 17.1 L'éclairage groupé par grille, en entier

- **Statut dans le moteur étudié.** Un commentaire du source annonce son retrait dans une version future, « à cause de sa faible utilité et donc de son faible emploi ». Deux réglages le commandent : un réglage de projet, lu au démarrage et actif par défaut, qui décide de compiler les shaders ; un réglage d'exécution, éteint par défaut, qui décide de l'employer. Conséquence : ses shaders sont compilés dans tout projet à ombres virtuelles et au niveau de fonctionnalité SM6, même quand personne ne s'en sert. Le shader de pixel est annoncé à 11 secondes de compilation en moyenne, d'où une priorité de compilation maximale.
- **Conditions pour qu'il serve.** Projet qui l'autorise, réglage d'exécution actif, niveau SM6, plateforme capable des ombres virtuelles, et lumières effectivement placées dans la grille. Si la grille n'a pas été calculée (réglage de qualité de découpe éteint), un avertissement est écrit et le moteur retombe sur le chemin par lumière.
- **Quelles lumières.** Une lumière est « groupable » si elle n'est pas directionnelle (insérer une directionnelle dans chaque cellule n'aurait pas de sens), n'a pas d'ombre classique (les lumières ombrées par les ombres virtuelles en une passe sont admises si cette projection est active), n'a pas de fonction de lumière hors atlas, n'a pas d'ombre de contact, n'est pas une lumière de première personne à auto-ombre, et n'est pas prise par l'éclairage à très grand nombre de lumières de l'app de référence. Le tri place toutes les lumières groupables au début de la liste ; le shader s'arrête à la première lumière non groupable rencontrée dans la cellule.
- **La passe.** Une passe plein écran en mélange additif dans la couleur de scène : une par vue et par type de tuile du modèle de matière en couches de l'app de référence présent (quatre au plus, en dessin indirect par tuiles), plus une passe pour les cheveux. Le G-buffer est lu comme des textures ordinaires (aucune mémoire de tuile). Pour chaque pixel : cellule = (position / 64 pixels, tranche de profondeur), puis boucle sur les lumières de la cellule, bornée par le nombre de lumières locales ; pour chacune : test de portée par pixel, canaux d'éclairage, atténuation par ombre virtuelle (masque de bits compact lu une fois par pixel), profil de lumière, calcul de la lumière. Les permutations sont peu nombreuses (visualisation de la découpe, cheveux, type de tuile, atlas de fonctions de lumière, lumières rectangulaires, anisotropie).
- **Ce qu'elle ne fait pas.** Pas de directionnelles (passe plein écran classique, à part), pas d'ombres classiques, pas de texture propre à une lumière rectangulaire (source de texture éteinte, faute d'atlas), pas d'ombres de contact. Le source dit que le profil d'occupation du GPU est « très pauvre » : le shader est compilé avec des groupes de 32 threads pour compenser.
- **Ce qu'elle gagne.** Le G-buffer et la couleur de scène ne sont lus et écrits qu'une fois pour toutes les lumières groupables, au lieu d'une fois par lumière ; plus d'une géométrie englobante par lumière ; le coût ne dépend plus de la surface de la lumière à l'écran mais du nombre de lumières par cellule. Le gain n'est pas mesuré dans le source `[à vérifier : banc]`.
- **Ce qu'elle coûte.** Boucle par pixel sur toutes les lumières de sa cellule (la cellule est large : 64 pixels sur 64, et une tranche de profondeur) ; faible occupation ; compilation lente ; un chemin de plus à maintenir (défaut SHG-F2).

### 17.2 La grille de lumières : valeurs et règles lues

- **Cellules.** 64 pixels de côté et 32 tranches de profondeur par défaut, tous deux réglables. Distribution exponentielle des tranches ; le paramètre d'échelle de la distribution est écrit en dur dans le code (4,05 : valeur du code, non réglable). La dernière tranche est réservée à tout ce qui reste jusqu'à la distance maximale et sa découpe est volontairement large.
- **Distance maximale (lève le `[à vérifier]` de la section 15).** Un cinquième de la moitié de l'ancienne taille de monde du moteur (2 097 152 centimètres), soit 209 715 centimètres : environ 2,1 km. Un réglage la remplace, en kilomètres. La grille s'arrête à la plus lointaine des lumières et des captures de reflet, sans dépasser cette distance, plus une marge de 10 centimètres.
- **Deux types d'entrées** : lumières locales et captures de reflet, d'où deux fois plus de cellules en mémoire. Les tampons sont dimensionnés sur la taille maximale des cibles de scène (pas de réallocation en résolution dynamique).
- **Test d'une cellule.** Sphère de la lumière contre la boîte de la cellule (distance au carré) ; pour un projecteur, test du cône ; pour une lumière rectangulaire, test des plans, avec un affinage optionnel ; pour les lumières prises en charge par l'éclairage à très grand nombre de lumières de l'app de référence, un test de poids estimé (puissance et exposant de chute) écarte les lumières dont la part est sous un seuil. Une marge d'échantillonnage s'ajoute si l'éclairage à très grand nombre de lumières de l'app de référence est actif, une marge de cellules de brouillard si le brouillard volumétrique l'est.
- **Découpe par pyramide de profondeur (lève le `[à vérifier]` sur son interaction avec l'occlusion).** La grille emploie la pyramide de profondeur « la plus lointaine » de la vue courante, si elle existe à ce moment. Elle existe avant la grille seulement quand l'occlusion a été lancée avant la passe de base, c'est-à-dire quand la pré-passe est complète ou que le mode de pré-passe retient tous les occludeurs ; sinon la grille est construite sans découpe par profondeur, silencieusement (une permutation sans cette étape). L'historique de la frame précédente n'est pas employé pour la grille.
- **Plusieurs vues.** Les vues instanciées secondaires partagent la grille de la vue primaire avec un décalage de translation.
- **Index.** 16 bits par défaut, 32 bits quand la plateforme ne sait pas lire des types 16 bits dans un tampon (cas de Metal d'après la section 7). Au-delà du nombre de lumières indexables (65 536 en 16 bits), un avertissement est écrit une seule fois par session.
- **Calcul asynchrone.** Réglage éteint par défaut. La pyramide de profondeur peut aussi être construite en calcul asynchrone en attendant la fin du compactage des liens de la grille.

### 17.3 Metal : deux points vérifiés

- **Test de bornes de profondeur.** Le RHI de Metal ne pose jamais l'indicateur de capacité ; seuls Vulkan et D3D12 le posent. Sur Metal, les lumières du chemin par lumière sont donc dessinées sans ce test (le travail de pixels hors de la plage de profondeur de la lumière n'est pas évité par ce moyen).
- **Groupes de commandes pré-enregistrées et graphes de travail.** Aucun des deux indicateurs n'est posé par le RHI de Metal : absence confirmée par la lecture du RHI (et non plus déduite de la fiche de plateforme).

### 17.4 Le G-buffer sur GPU à tuiles

- **Ce que le moteur étudié déclare.** Un indicateur « GPU à tuiles » par plateforme : posé pour iOS (niveaux ES3.1 et SM5), tvOS, Android et une configuration Vulkan ES3.1 ; **explicitement éteint pour iOS SM6**, donc le matériel Apple récent est traité comme un GPU de bureau dès qu'il vise le renderer complet ; absent pour Mac.
- **Ce que l'indicateur commande dans le source lu.** Trois choses seulement : la fusion de passes de rendu du graphe (exclusive du calcul asynchrone ; voir `render-graph`) ; la variante « mobile » du shader de lissage temporel (sans mémoire partagée de groupe, sans échantillonnage du pochoir) ; un test du RHI OpenGL, hors cible. **Il ne modifie ni le format ni l'ordre du G-buffer du renderer complet.**
- **Le G-buffer qui exploite les tuiles n'existe que dans le renderer mobile** (niveau ES3.1), qui est un autre renderer : la passe de base écrit le G-buffer dans une première sous-passe, une deuxième lit la profondeur (décalcomanies), la troisième calcule l'éclairage en relisant le G-buffer comme attachements d'entrée (lecture de tampon d'image sur Metal d'iOS, sous-passes sur Vulkan). Contraintes lues : (a) les cibles du G-buffer sont « sans mémoire » (jamais écrites en mémoire principale) quand une seule passe de rendu suffit ; (b) elles ne peuvent alors pas avoir d'accès non ordonné (pas de calcul sur le G-buffer) ; (c) elles sont forcées en format à quatre canaux d'ordre standard plutôt que d'ordre inversé, mieux pris en charge pour les attachements d'entrée ; (d) jusqu'à cinq cibles de G-buffer (A à E), lues en entrée ; la vitesse a sa cible propre ; (e) sans lecture de tampon d'image sur la plateforme, le moteur retombe sur plusieurs passes de rendu et le G-buffer est alors stocké en mémoire ; (f) plusieurs options forcent aussi la conservation de la profondeur (brouillard volumétrique, lissage temporel, pyramide de profondeur, séparation de vues, capture), donc un aller-retour mémoire. Les lumières locales y sont dessinées dans la troisième sous-passe, avec comme variantes le type de lumière radiale, le profil de lumière et l'ombre radiale (projecteurs mobiles, ou points si un masque d'ombre d'écran existe).
- **Ce qu'en tire le renderer complet : rien.** Sur Mac et sur iOS SM6, le G-buffer est lu et écrit en mémoire à chaque passe, comme sur un GPU de bureau. Le moteur étudié ne cherche à exploiter la mémoire de tuile ni par les shaders de tuile d'Apple, ni par le stockage sans mémoire, pour le renderer complet. Ce que le matériel Apple permet de gagner (nombre de cibles en tuile, taille maximale par pixel, fusion entre éclairage et passe de base) est une question de plateforme (`rhi`, P-4 et P-5), pas une lecture du source.
- **Pour le design.** Le seul exemple lu de G-buffer pensé pour la tuile est donc plus étroit que le G-buffer large du renderer complet (le modèle de matière en couches de l'app de référence : 80 octets par pixel par défaut, section 7) ; les deux ne coexistent pas dans le moteur étudié. Le design devra décider s'il veut un G-buffer qui change de forme selon le matériel, et au prix de quels deux chemins d'éclairage.

Les questions Q-11 et Q-12 de la section 14 en découlent.
