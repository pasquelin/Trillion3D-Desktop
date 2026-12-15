# Étude de recherche : l'herbe en temps réel et en cinéma — partie 1/3
Index : [etude-herbe.md](../etude-herbe.md)

## 1. Ce que le mainteneur a décidé, et la question tranchée

Le mainteneur demande (ses mots, 2026-12-15) de regarder « toutes les dernières techniques » (RAGE, Unreal, Unity, les études récentes de performance et de réalisme) pour avoir « de l'herbe qui soit ce que l'on fait de mieux, sans les contraintes du web et surtout sans perte de FPS », avec « peut-être des réglages pour les jeux ou le cinéma » et « une interface enrichie ».

Règles qui cadrent : le moteur rend plus d'images par seconde qu'Unreal, pour une image plus belle (DEC-069, C-10 et C-11) ; le natif vise toutes les plateformes à égalité, tout se lit au démarrage (DEC-148) ; aucune fonction n'est absente parce qu'une machine ne la porte pas, elle est écrite et bloquée seulement là où le matériel manque (DEC-142) ; scène immobile = coût quasi nul (D16) ; aucun appel de dessin par brin (D7) ; aucune allocation par brin (D4) ; rien ne bloque une frame, aucune lecture GPU attendue (D13) ; tout est réglable (règle 4) et pilotable par commande (règle 3).

La question : quelle est la meilleure façon connue de **fabriquer, trier, dessiner, éclairer, ombrer, animer et régler** de l'herbe, avec quelles replis par matériel, quel budget par niveau, quels profils « jeu » et « cinéma », quelle interface, et quelles mesures prouveront qu'on bat Unreal ?

Mots simples, une fois pour toutes :
- **Brin** : un brin d'herbe, dessiné comme un ruban de triangles plié par une courbe.
- **Bézier** : une courbe définie par 3 ou 4 points de contrôle ; on y place les sommets du ruban.
- **Touffe** : un groupe de brins voisins qui partagent hauteur, direction et couleur.
- **Compute** : un programme de calcul sur le GPU, qui n'affiche rien mais prépare des listes.
- **Dessin indirect** : le GPU écrit lui-même « combien de brins dessiner », le processeur ne le sait jamais.
- **Mesh shader** : une façon de fabriquer les triangles directement sur le GPU, sans liste intermédiaire.
- **Couverture constante** : au loin on dessine moins de brins mais plus larges, pour que l'herbe garde le même aspect.
- **TAA / upscaler** : lissage de l'image qui réutilise les images précédentes (et DLSS, FSR, XeSS qui agrandissent l'image).

## 2. L'état de l'art, technique par technique

### 2.1 Brins fabriqués par le GPU, sans mémoire par brin

**Ce que c'est.** Aucun brin n'est stocké. Un calcul GPU parcourt les cellules autour de la caméra ; position, taille, couleur, orientation de chaque brin viennent d'un hachage de la position dans le monde (un nombre « au hasard » toujours le même pour le même endroit).

**Qui le fait.**
- Ghost of Tsushima (Sucker Punch, Eric Wohllaib, GDC 2021) : chaque brin est généré sur GPU avec son aspect et son animation, « dans des limites de mémoire et de performance » (**source** : page de session GDC Vault, résumé officiel, ouverte le 2026-12-15 ; diapositives non lues). Détails de la conférence (**rapporté**, résumés et ré-implémentations publiques) : tuiles avec textures de hauteur, de type et de hauteur d'herbe ; placement en compute avec tri ; dessin sans tampon de sommets (identifiant de sommet et d'instance) ; Bézier cubique ; touffes de type Voronoï ; un seul appel de dessin.
- Ghost of Yōtei (Sucker Punch, blog PlayStation, **2025-10-23**, **source**) : l'équipe a **doublé** la quantité d'herbe et d'objets que le « rendu compute sur GPU » produit ; les instances sont traitées sans processeur (tri par occlusion, allocation mémoire, remplissage des enregistrements de dessin en compute) ; des champs de fleurs générés à l'exécution passent par le même chemin. Détail à retenir : les résultats sont relus par le processeur, qui assemble les listes de commandes de l'image (le texte le dit tel quel) ; les montagnes lointaines contiennent plus d'un million d'arbres, rochers et buissons, ramenés par le tri à environ 60 000 éléments dessinés.
- Horizon Zero Dawn (Guerrilla, GDC 2017, **source** : diapositives ouvertes) : placement GPU de plus de 500 types et plus de 100 000 objets autour du joueur pour environ **250 µs** de GPU en moyenne (matériel non nommé dans les diapositives), cartes d'environ 4 Mo par km², herbe sur une empreinte de 1 m placée par blocs de 32×32 m (contre 128×128 m pour les grands objets), carte de densité de 64×64 par bloc, au plus quatre blocs émis par image pour limiter les pics. Preuve que la génération n'est pas le poste cher : c'est le dessin et l'ombre qui le sont.
- Unreal : l'herbe de paysage est **placée par le processeur**, de façon asynchrone, d'après des cartes rendues sur GPU puis relues (≈ 3 images de retard ; **source** : lecture du source d'Unreal 5.8 par la session de l'audit, valeur à revérifier) ; la génération par GPU existe via PCG (voir 2.2), en bêta.
- Unity : les « détails » du terrain sont posés par le processeur et dessinés en instances par lots d'au plus 1 023 objets, sans sondes de lumière ni cartes de lumière en mode instancié (**source** : documentation Unity 6.3, terrain-grass).

**Piège.** Un hachage mal choisi donne des motifs visibles ou des brins qui sautent quand la grille bouge : la position doit rester ancrée au monde, pas à la caméra (**inférence**). La démo WebGPU étudiée répète le même semis dans toutes les tuiles d'un niveau et le masque par un bruit de couleur (**source** : audit).

**Verdict.** Retenu comme socle (comme Ghost of Tsushima et Yōtei). C'est ce que le web fait déjà ; le natif le fait en plus **sans aucune relecture par le processeur** (D13), contrairement à Yōtei (**inférence**).

### 2.2 Placement procédural et cartes de densité : Unreal PCG sur GPU, Unity, outils pro

- Unreal PCG sur GPU (**source** : documentation PCG GPU, page titrée 5.9, bêta) : les nœuds GPU s'exécutent ensemble en « graphe de calcul » ; les instances sont montées entièrement sur le GPU (composant d'instances procédurales), **non sauvegardées**, donc pour le temps d'exécution. Limites écrites : **pas de collision ni physique, pas de navigation, pas de lancer de rayons, pas de champ de distance, pas de HLOD** pour ces instances GPU ; sélecteurs de maillage limités ; échange CPU↔GPU coûteux s'il y a peu de points. Pour l'herbe de paysage, une option « sauter la relecture vers le processeur » donne « des gains importants » quand on n'échantillonne que sur GPU.
- Chiffre isolé : un développeur indépendant a mesuré 15 → 60 images par seconde en remplaçant l'herbe d'Unreal par un placement PCG sur GPU, en évitant de poser de l'herbe sur d'autres plantes (80.lv, **2025-09-12**, **source**) ; **matériel, nombre d'instances et méthode non indiqués** : ordre de grandeur seulement, pas une référence.
- Unreal 5.8 (sortie annoncée le **2026-06-17**, **source** : message d'annonce sur les forums d'Epic) : éditeur de végétation procédurale (« Nanite-ready », réagit au vent) ; PCG avec édition manuelle non destructive ; « Mesh Terrain » ; MegaLights prêt pour la production ; Lumen « Lite » (jusqu'à deux fois plus rapide que la haute qualité, annonce d'Epic). Un utilisateur signale sur le forum un temps de passe d'ombre de 8 à 11 ms avec des arbres procéduraux dont le cache d'ombre est invalidé à chaque image (**rapporté**, une seule anecdote).
- Unity : mode « instancé » (recommandé), « maillage lissé » (herbe, avec vent), « texture d'herbe » en quads, billboards optionnels ; réglages de densité, bruit, variation de couleur (**source** : doc 6.3). Pas de budget chiffré dans la page.
- Outils pro : Vegetation Studio Pro (biomes, règles d'apparition, masques par texture ou polygone ; **source** : page forum Unity et fiche d'asset), biomes de Houdini (température, précipitations, sol ; **source** : tutoriels SideFX). Voir 6.

**Verdict.** Notre placement lit des **couches de poids par espèce** et un **champ de hauteur 16 bits ou plus** sur GPU, sans relecture ; il garde, sur les instances générées, ce qu'Unreal GPU perd (collision, lancer de rayons, HLOD) (**inférence**).

### 2.3 Tri par brin sur GPU : champ, distance, orientation, occlusion

- Jahrmann et Wimmer, « Responsive Real-Time Grass Rendering for General 3D Scenes », I3D 2017 (**source** : page de TU Wien et brouillon, vérifiés par l'agent de la spec le 2026-12-15) : chaque brin est écarté tôt par occlusion, orientation (brin vu par la tranche) et distance ; **jusqu'à 75 % des brins écartés** dans une image courante ; des « popping » signalés en mouvement. Matériel : carte portable de 2013, 1024×768, 900 000 brins : prouve le principe, pas la vitesse actuelle. Leur LOD utilise la tessellation matérielle.
- Ghost of Tsushima (**rapporté**) : tests rangés du moins cher au plus cher : distance, champ, occlusion, type, hauteur.
- Démo WebGPU Codrops « False Earth » (**2026-04-21**, **source**, page ouverte) : le compute remet le compteur à zéro, teste, ajoute dans une liste par `atomicAdd` ; plus d'un million de brins, 64 octets par brin ; l'auteur estime qu'environ **80 %** des instances n'atteignent jamais le vertex shader (champ de 75°) ; 3 niveaux indirects (15, 5 et 2 segments à 0 à 5 m, 5 à 20 m, au-delà), avec un bruit par brin sur la distance pour adoucir les anneaux. Aucun matériel ni temps publié.
- Unity (tutoriel, **rapporté** : Cyanilux) : 500 000 instances dont 89 000 restent après le tri ; marge de tri sur les bords de l'écran pour que rien n'apparaisse d'un coup.
- Yōtei (**source**, 2.1) : tri par occlusion en compute, sans processeur.
- Démo WebGPU étudiée par l'audit : tri **sur le processeur par tuile** (961 à 2 025 tuiles par image) et **dans le vertex shader par brin**, qui paie le calcul avant de rejeter : le défaut principal (**source** : audit).

**Verdict.** Tri en deux étages sur GPU : d'abord par **tuile** (très peu cher, rejette les tuiles vides, hors champ ou cachées), puis par **brin** seulement dans les tuiles retenues (**inférence**, cohérente avec Horizon : blocs de 32×32 m).

### 2.4 Liste compacte, dessin indirect, mesh shaders, graphes de travail

- **Compute + dessin indirect** : pratique courante (Codrops, Unity-Grass, Yōtei). Portable partout (**inférence**).
- **Mesh shaders** : AMD GPUOpen, « Procedural grass rendering », **2024-03-20** (**source**, page ouverte) : un groupe de travail fabrique un patch de **au plus 32 brins** (8 sommets, 6 triangles par brin, limite de 256 sommets en sortie) ; Bézier quadratique ; le nombre de brins va de 32 à 2 avec la distance ; largeur élargie de `max / courant` ; le dernier brin garde une largeur fractionnaire (aucun saut) ; aucun chiffre de performance ni matériel dans l'article ; l'herbe lointaine en billboards est citée comme travail futur.
- NVIDIA (blog sur les mesh shaders, **rapporté** par la recherche) : pour de petits objets instanciés (touffes), le shader de tâche peut remplacer le dessin indirect, mais « pas toujours plus rapide » ; un compute équivalent peut faire le même travail avec de plus gros groupes. **Aucun banc publié « mesh shader contre compute + indirect » sur de l'herbe n'a été trouvé** : c'est un banc à écrire (partie 7).
- **Graphes de travail avec nœuds de maillage** (D3D12) : démonstration procédurale d'AMD (**2024-07-18**, **source**, page ouverte) : herbe en deux niveaux de nœuds (patches « épars » en un quad, patches « denses » de 16×16 par tuile, 512 groupes de threads par tuile dense) ; aucun matériel ni temps dans la page. Un résumé de recherche attribue à AMD un gain moyen de 1,64× sur le dessin indirect pour sa démo (**non vérifié** : chiffre non retrouvé dans la page). Matériel : niveau 1.1 des graphes de travail ; pilote AMD pour Radeon RX 7000 (**source** : Microsoft, 2024-07-18, résumé) ; en Vulkan, l'extension d'AMD est **expérimentale** (**source** : Khronos). Les shaders d'amplification ne se combinent pas aux nœuds de maillage. HPG 2025 : « Real-Time GPU Tree Generation » (Kuth et coll.) génère « des gigaoctets de géométrie à partir de kilo-octets de code » chaque image par graphes de travail (**source** : page EG Digital Library, résumé ; page principale refusée, texte non lu).
- **Apple Metal** : le tri d'objet + maillage existe depuis Metal 3 (WWDC 2022, session 10162 : exemple de poils fabriqués par un groupe de maillage par brin, **source** : page Apple) ; support « à partir de la famille Apple7 » (M1) ; **les arguments de dessin de maillage indirects et les tampons de commandes indirects contenant des dessins de maillage exigent la famille Apple9** (M3 et suivants) (**source** : résultat de recherche citant la page « limites » d'Apple ; **à revérifier par lecture directe**). Conséquence (**inférence**) : sur la machine de mesure actuelle (M2 Max, famille Apple8), un chemin « le GPU décide combien de patches » par mesh shaders **n'est pas disponible** ; le chemin de base est compute + dessin indirect classique.
- **Vulkan** : l'extension de maillage est ratifiée ; Khronos recommande un repli classique (**source** : registre). La couverture des GPU mobiles Adreno et Mali n'a **pas** pu être établie (**non vérifié**).

**Verdict.** Chemin de base = compute + dessin indirect (partout, y compris Metal sur M2). Chemin « maillage » = **option de banc**, adopté seulement si un banc le montre plus rapide sur un matériel donné. Les graphes de travail : à suivre, jamais à bâtir dessus (expérimentaux, un fabricant, Windows).

### 2.5 Le brin : courbe, normales, touffes

- Bézier (AMD : quadratique à 3 points, 8 sommets ; Ghost of Tsushima : cubique, **rapporté** 15 sommets de près et 7 de loin avec fondu de forme entre les deux, et sommets concentrés vers la pointe, là où le brin se plie).
- Normales inclinées vers l'extérieur de la largeur pour que le brin paraisse rond, puis **fondues vers la normale de la touffe ou du sol avec la distance** pour éviter le scintillement du spéculaire (Ghost of Tsushima **rapporté** ; ré-implémentation Unity : même constat, **source** : page Unity-Grass). AMD mêle la normale à 25 % vers le haut (**source**).
- Touffes de Voronoï : hauteur, direction, couleur et courbure partagées (**rapporté**).
- Ghost of Tsushima, herbe courte : les sommets en trop dessinent un **second brin** dans le même appel (**rapporté**, blog tiers).
- Brin vu par la tranche : réaligner les sommets vers la caméra pour qu'il ne disparaisse pas (**rapporté** ; la démo étudiée tourne le brin de 20 % vers la caméra, **source** : audit).

**Verdict.** Bézier cubique, sommets concentrés vers la pointe, nombre de segments par niveau, touffes, normales fondues (**inférence**).

### 2.6 Niveaux de détail continus et couverture constante

- AMD (**source**) : moins de brins au loin, plus larges (`max / courant`), dernier brin à largeur fractionnaire : aucun saut.
- Ghost of Tsushima (**rapporté**) : tuiles lointaines deux fois plus grandes ; près de la limite, 3 brins sur 4 retirés ; fondu de forme entre 15 et 7 sommets. Le fondu de LOD par « crossfade » est évité par Unity dans Book of the Dead car coûteux (**source**, blog Unity du **2018-06-29**).
- Unreal : fondu de distance continu sur la taille du brin et hystérésis de création (créé à 1,3 fois la distance de fin, détruit à 1,4 fois, durée de vie minimale), quota de création par image ; un LOD tramé avec une distance tirée au hasard par instance (**source** : lecture du source d'Unreal 5.8 par la session de l'audit). **C'est la barre à dépasser** : ce modèle crée et détruit des composants, nous n'avons ni création ni destruction (le semis est sans état).
- Idée proposée par la session de l'audit (**inférence, à mesurer**) : **semis emboîté sans mémoire** : sur un treillis fixé au monde, chaque cellule du niveau k garde le brin d'un de ses quatre enfants, choisi par hachage ; les brins du niveau k sont un **sous-ensemble** de ceux du niveau k−1, aux mêmes positions. Aucun saut de position ; le nombre de cellules par anneau (anneau k = de D0·2^(k−1) à D0·2^k) reste à peu près constant, donc **même coût caméra fixe ou très rapide**. Compatible avec AMD (largeur fractionnaire) et plus simple que le LOD par tuile entière de la démo étudiée.
- **Piège** : le fondu doit être **le même d'une image à l'autre pour un brin donné** (graine par brin, pas par image), sinon le TAA voit un bruit (**inférence**).

### 2.7 Brins plus fins qu'un pixel : élargir, conserver la couverture, ou rastériser en logiciel

- Principe général : un brin plus fin qu'un pixel scintille ; on l'élargit à un pixel et on réduit sa contribution pour conserver la couverture (**inférence** ; AMD élargit par `max / courant`, **source**).
- Idée de la session de l'audit (**inférence, non mesurée**) : élargir à 1 px **et garder le brin avec une probabilité égale à sa largeur** (en pixels, avant élargissement). Elle conserve la couverture moyenne sans transparence (donc sans tri ni mélange). **Risque** : un tirage au hasard à chaque image produit un bruit que le TAA doit lisser ; il faut un tirage **stable par brin** (graine fixe) et jitter compensé. Banc B-herbe-4.
- Nanite Foliage, voxels (**source**, doc 5.9 ouverte) : au loin, les groupes passent en **briques de 4×4×4 voxels** (au plus 128 briques par groupe), rastérisées par un chemin logiciel dédié, du plus proche au plus lointain ; une **distribution de normales** par voxel, **une normale tirée au hasard par pixel** (« bruit » que le TAA absorbe ; la doc annonce une prise en compte directe plus tard) ; réglage « Shape Preservation = Voxelize » ; la taille de voxel automatique vise environ **0,5 pixel par voxel** (**source** : lecture du source par la session de l'audit, formule à revérifier). Il vise les **arbres** (41 millions de triangles pour le plus gros arbre de la démo, 500 000 instances dans la forêt), pas des millions de brins par vue (**inférence**).
- Pour nous : rastériser les brins sous-pixel **dans un compute** (point ou segment, profondeur et identifiant écrits par atomique 64 bits) est l'équivalent pour l'herbe ; il évite le coût des triangles minuscules (**inférence** ; **à vérifier** : support des atomiques 64 bits sur Metal, Vulkan mobile ; non lu).

### 2.8 Ombrage : transmission, contre-jour, racine sombre, couleur du sol

- **Contre-jour réel** : le brin se voit éclairé de dos quand on regarde vers le soleil. La démo étudiée calcule sa « translucidité » d'après la caméra seule, sans lumière : fausse à contre-jour (**source** : audit).
- Modèle d'Unreal (**source** : lecture du source d'Unreal 5.8 par la session de l'audit ; modèles « Two Sided Foliage » et « Subsurface » dépréciés en 5.7 au profit d'un nouveau cadre) : diffus enveloppant tourné vers la face arrière `(−N·L + 0,5)/2,25`, multiplié par un **lobe de contre-jour** (distribution GGX, a² = 0,36) sur `−V·L`, multiplié par la couleur de transmission ; **ombre de transmission séparée** : l'épaisseur vient de la distance à l'objet qui fait l'ombre, transmittance en `exp(−densité × épaisseur)`, opacité bornée à 0,99 ; **couleur de transmission stockée en racine carrée** dans le tampon de surfaces (plus précise dans les verts et bruns sombres). C'est la **barre** : un modèle à deux termes, qui coûte un lobe de plus par pixel d'herbe.
- Unity HDRP (Book of the Dead, **source**) : carte d'épaisseur et profil de diffusion, réglages séparés de transmission directe et indirecte (« hors PBR »).
- Recherche : Habel, Kusternig et Wimmer, translucidité des feuilles en temps réel (2007, **source** : page de TU Wien ; résumé lu) : un BRDF standard devant plus un terme de face arrière. Rien de plus récent n'a été trouvé pour les brins fins (**non vérifié**).
- Assombrissement à la racine et taches de bruit (AMD, Unity-Grass, démo étudiée) : astuces d'AO ; à retirer quand de vrais ombres de contact existent (**inférence**).
- **Couleur du sol à la racine** : Unreal lit la couleur et la normale du sol dans une texture virtuelle de paysage (**source** : lecture du source, 6 types) ; la démo étudiée mélange avec une carte de couleur du terrain ; Ghost of Tsushima remplace les matières lointaines par des textures d'artiste pour éviter les aplats verts (**rapporté**). Pour nous : le sol déjà écrit à l'écran, ou le clipmap de sol (**inférence**, proposition de l'audit).

### 2.9 Ombres : reçues, projetées, et le vent qui invalide tout

- RDR2 : le réglage « Grass Shadows » est jugé coûteux ; « High » n'apporte qu'« un gain placebo », on conseille Low ou Medium (Shacknews, **2019-11-19**, **source** : guide des réglages ; **pas** une source technique de Rockstar). « Grass Level of Detail » au maximum : « grosse perte de performance » (même page).
- Ghost of Tsushima (**rapporté**) : l'ombre complète des brins est jugée trop chère ; **imposteurs de hauteur d'herbe plus ombres en espace écran**.
- Unity Book of the Dead (**source**) : la petite végétation cesse de projeter à environ **15 m** et disparaît à environ 25 m.
- Nanite Foliage (**source**, doc) : avec les cartes d'ombre virtuelles, « la performance exige de couper l'animation à distance ».
- Unreal, **la barre** (**source** : lecture du source par la session de l'audit) : le vent n'est appliqué dans un niveau de la pyramide de cartes d'ombre que si ce niveau est assez proche ; seuil en niveaux de clipmap, **quantifié en puissances de 2** pour ne pas invalider en continu, biais de 2 à 4 ; les niveaux lointains restent en cache ; quatre modes d'invalidation par type d'herbe (auto, toujours, rigide = ignore le vent, statique) ; **invalidation sur GPU, instance par instance**, une instance cachée par la pyramide de profondeur n'invalide rien ; caches statique et dynamique séparés ; un objet sans invalidation pendant 100 images redevient statique ; un budget étale l'invalidation. Unreal : le feuillage animé invalide ses pages d'ombre à chaque image (CL-6 de la spec).
- Proposition de l'audit (**inférence, non mesurée**) : **deux couches** : jusqu'à **10 m**, couche dynamique avec le vent ; de **10 à 30 m**, couche statique en pose de repos, gardée en cache, **jamais invalidée par le vent** ; au-delà, ombres de contact en espace écran et AO. Même logique qu'Unreal, avec un critère en **mètres** (lisible, réglable) plutôt qu'en niveaux de clipmap, et la pose de repos pour l'étage statique : l'ombre « fige » les brins au lieu de disparaître. **Piège** : un brin qui s'ombre lui-même à tort entre l'ombre figée et l'image animée (auto-ombrage décalé) ; biais à régler.
- Ombres de contact : **donnent le détail fin que les cartes ne donnent pas** ; déjà prévues par le moteur (T-RND-38, T-RND-39) (**source** : `docs/regles/03`).

### 2.10 Vent

- Ghost of Tsushima (blog Game Developer, **2021-07-23**, **source**) : un vent global fait d'un vecteur d'auteur et d'un bruit de Perlin dans le temps pour l'intensité, des **vorticles** (particules invisibles qui créent des tourbillons, sommées par émetteur, « jusqu'à des centaines »), un vent guide ; « une petite fraction de la capacité du PS4 » pour des millions d'évents.
- Assassin's Creed Shadows (Ubisoft, Q&R technique, **2025-03-12**) : toute la végétation est animée sur GPU par un vent issu d'une **simulation de fluide** (**rapporté** : extrait de recherche, page non rouverte).
- Unreal (**source** : lecture du source par la session de l'audit) : sources de vent directionnelles et ponctuelles sommées, **rafales par une machine à états** (montée en sigmoïde, maintien, descente) ; **pas de champ de vent global natif** : les projets passent par des collections de paramètres ; le plugin Dynamic Wind (expérimental) : vent global seulement, **sans collision ni champ proche**. Vent des arbres par os : environ **0,1 ms pour 100 000 os**, animation coupée sous une taille d'écran (**source** : doc Nanite Foliage).
- Crysis (GPU Gems 3, ch. 16, **2008**, **source**) : onde triangle lissée, flexion principale et de détail : la base classique, peu chère.
- Démo étudiée (**source** : audit) : une texture de bruit qui défile, trois paramètres par espèce, pas de sinus temporel ; AMD : sinus + bruit de Perlin sur P2 (**source**).
- **Verdict** (**inférence**) : un **champ de vent de monde** unique, lu par l'herbe, les arbres, les particules, l'audio, la physique (exigence EX-14 de la spec), fait de : direction + force + rafales (machine à états) + un petit nombre de sources locales (tourbillons, explosions) ; **échantillonné une fois à la racine** du brin, puis plié par une courbe. Coût quasi nul. Aucune mise à jour quand le vent est nul (D16).

### 2.11 Interaction : pas, véhicules, coupe

- Recette courante (**source**, plusieurs implémentations ouvertes dont un module Skyrim, un tutoriel Unity et un démonstrateur GPU) : une texture qui suit le joueur ; chaque corps y dessine sa forme chaque image ; la déformation **s'efface** par décroissance ou par un ressort amorti ; l'herbe lit la texture à sa racine. Unreal : rien de natif, une cible de rendu faite à la main (**source** : lecture du source par la session de l'audit).
- Démo étudiée (**source** : audit) : 256², ≈ 29 cm par texel, 256 Ko envoyés par image, relevé de 5 % par image **qui dépend de la cadence** (deux fois plus lent à 30 qu'à 60 images par seconde), couchage dans une direction au hasard : trois défauts à ne pas reproduire.
- Ghost of Yōtei (**source**) : l'herbe et les petites plantes se déforment sous le vent et le mouvement des personnages ; les coups d'arme sont dessinés dans un **« tampon de coupe »** que les objets coupables lisent pour émettre des particules ; presque toute l'herbe peut être coupée.
- Ghost of Tsushima (**rapporté**) : la hauteur d'herbe est copiée dans des textures lisibles par le processeur, qui servent à fabriquer des maillages de physique (furtivité : herbe de furtivité ou décorative).
- Horizon Forbidden West : l'équipe n'a pas pu faire réagir toute la végétation aux personnages dans le budget, le gros réagit surtout au vent (**rapporté** : fil de forum, non vérifié).
- **Verdict** (**inférence**) : champ de déformation sur GPU en **fenêtre glissante** qui suit la caméra, écrit par des capsules (personnage, créatures, véhicules, corps physiques proches), relevé par un ressort en **temps réel** (`exp(−dt/τ)`, indépendant de la cadence), couchage **dans le sens du mouvement**, coût indépendant du nombre de brins ; **tampon de coupe** séparé avec repousse ; interrogation du jeu (« quelle hauteur d'herbe ici ? ») par commande, sans relecture bloquante.

### 2.12 Anti-crénelage et upscalers : le piège principal de l'herbe

- Le feuillage est le cas le plus difficile : « géométrie sous-pixel dure à reconstruire de façon stable » (**rapporté**, vue d'ensemble tierce). Le TSR d'Unreal allume de lui-même une détection de géométrie fine quand le feuillage Nanite est actif, classe la géométrie fine en trois cas (ligne de bord, trou de cluster, autre) et relâche plus ou moins le rejet de l'historique ; anticrénelage spatial là où l'historique est rejeté (**source** : lecture du source par la session de l'audit ; valeurs à revérifier).
- Comparatifs tiers 2025–2026 : FSR 2/3 « sautille » sur le feuillage, DLSS fait mieux mais « bruit en mouvement » ; DLSS 4.5 et FSR 4 améliorent nettement les désocclusions et le feuillage (TechSpot, wccftech, **rapporté**, jeux et résolutions variés). Le fil de développeurs NVIDIA sur le « bourdonnement » du feuillage pointe deux causes : le biais de mip et des vecteurs de mouvement insuffisants (**source** : fil du forum NVIDIA ; guide de programmation de DLSS non lu en détail).
- **Piège propre au vent** : un brin animé exige son **état de vent de l'image précédente** pour des vecteurs de mouvement exacts (**source** : lecture du source d'Unreal, pour SpeedTree). Pour nous, le vent étant analytique, recalculer la position à t−dt coûte quelques instructions (**inférence**).
- **Verdict** : (a) vecteurs de mouvement exacts par brin, (b) tirages stables par brin, (c) pas de bruit par pixel (donc pas de normale tirée au hasard par pixel), (d) un masque « géométrie fine » transmis à l'upscaler là où l'API le permet (**non vérifié** pour chaque API), (e) un mode « cinéma » qui accumule beaucoup d'images au lieu de s'appuyer sur un upscaler.

### 2.13 Éclairage global et lancer de rayons sur la végétation

- Unreal, Lumen : le modèle « Two Sided Foliage » n'a **pas été géré correctement** par Lumen en 2022 (réponse d'Epic), avec beaucoup de sur-occlusion en lancer de rayons logiciel ; des utilisateurs de 5.7 signalent encore de l'herbe très sombre du côté non éclairé (**rapporté** : forums d'Epic, anecdotes). Réglages de Lumen sur le feuillage : force d'occlusion du feuillage de 0,7 en haute qualité (**source** : lecture du source).
- NVIDIA, RTX Mega Geometry et système de feuillage (GDC 2026, billet de blog du **2026-03-10**, **source**) : des « structures d'accélération partitionnées » mettent à jour de grandes parties de la scène à chaque image ; objectif : traces de chemins sur « des millions d'éléments de feuillage animés ». CD PROJEKT RED (The Witcher 4) est partenaire. Chiffres de presse (démo à environ **80 images par seconde en 4K avec DLSS Quality sur une RTX 5090**, près de 60 sur une RTX 4070 ; **rapporté** : TweakTown, wccftech) : une démonstration, pas un banc indépendant. Le billet de NVIDIA ne cite **ni herbe ni chiffre d'images par seconde** (**source**).
- Microsoft, « CLAS et PTLAS » en aperçu (**2026-10-28**, **source**, page ouverte) : petits maillages de 256 triangles et 256 sommets au plus regroupés en BLAS de clusters ; TLAS partitionnée ; démo de forêt de plus de **60 millions de plantes** sur 25 km², « entièrement tracée » (aucun matériel ni temps indiqué) ; GPU : toutes les RTX, Radeon RX 9000, Intel Arc B ; SDK d'agilité 1.722.0 en aperçu, modèle de shaders 6.10 en aperçu ; **statut : aperçu**.
- NVIDIA, **linear swept spheres** (RTX 50, blog NVIDIA, **source** : page de recherche) : primitive matérielle pour les courbes (cheveux, poils), avec repli « DOTS » (bandes de triangles tournées vers la caméra) pour les GPU plus anciens. Pas testé sur de l'herbe (**non vérifié**).
- **Verdict** (**inférence**) : en temps réel, l'éclairage indirect de l'herbe vient de la **terre dessous** (sondes, cache de rayonnement) et d'un terme de transmission, pas d'un lancer de rayons par brin ; **le mode cinéma** peut tracer des rayons sur des brins explicites (courbes ou bandes), avec les structures par clusters là où elles existent (aperçu) ; rien de cela n'est le chemin de base.

### 2.14 Herbe lointaine

- Retour à la couleur du sol au-delà de la portée (**rapporté** : Ghost of Tsushima ; **source** : Unity-Grass) : portée de fait infinie pour presque rien.
- Quads croisés et billboards avec alpha-test au loin : Unity (herbe en texture) conseille les billboards pour les champs denses mais « bizarres si clairsemés » (**source** : doc 6.3) ; la démo étudiée a une variante billboard (**source** : audit).
- Voxels ou imposteurs volumiques : réservés aux arbres (Nanite, 2.7).
- **Gaussian splatting** : aucun travail temps réel sur l'herbe trouvé ; la végétation y est un point faible reconnu (« zone d'arbustes et d'herbe mal optimisée », article TVCG ; LeafFit, arXiv 2602.11577, juge les gaussiennes brutes trop lourdes pour le temps réel) (**source** : résultats de recherche, résumés). **Écarté** (**inférence**).
- **Verdict** : trois bandes : brins géométriques ; touffes ou petits brins élargis (couverture constante) ; sol coloré avec micro-variation procédurale (**inférence**). Aucun billboard à alpha-test sur nos cibles à tuiles (voir 2.15).

### 2.15 Alpha-test, GPU à tuiles et visibility buffer

- Apple : les GPU Apple sont à rendu différé par tuiles ; Apple recommande de trier opaque, puis alpha-test, puis profondeur retardée ; sur Apple A11 et suivants « le `discard` n'est plus une pénalité », mais « le surdessin dépend de l'efficacité de la suppression des surfaces cachées » (**source** : WWDC 2020 session 10632, résumé). Chez PowerVR, au contraire : « ne pas utiliser discard » (**source** : guide Imagination). Apple ne donne rien de précis sur l'herbe (**non vérifié** pour le foliage).
- Horizon Forbidden West (Guerrilla, GDC, année non lue) : un **« deferred texturing » en tuiles** (tampon de visibilité puis analyse et ombrage en compute) créé pour accélérer le feuillage et la géométrie à alpha-test ; s'exécute sur les files de calcul de PS4/PS5, en recouvrement du G-buffer et des ombres ; **aucun chiffre en ms** (**source** : article de Guerrilla).
- **Verdict** (**inférence**) : de **vrais brins géométriques opaques**, sans `discard` ni profondeur écrite dans le fragment, plus un tampon de visibilité quand le moteur en a un. Les cartes alpha-testées (cartes croisées) sont un repli bas de gamme.

### 2.16 Cinéma, hors temps réel

- Disney (Zootopia, SIGGRAPH 2016) : végétation procédurale dirigée par l'artiste ; Pixar (SIGGRAPH 2014, Kuruc, Tsang, Nettleship) : canopées dirigeables et ombrage de grandes forêts (**source** : résumés d'archives SIGGRAPH ; textes complets non lus).
- Houdini 22 : « Scatter Instances » crée les instances **au moment du rendu** (procédural Hydra) ; la densité peut venir d'une texture ; les instances USD par `PointInstancer` (**source** : documentation SideFX, NVIDIA Learn OpenUSD). C'est la **même idée** que notre semis sans mémoire : la scène ne stocke pas les brins, le rendu les fabrique (**inférence**).
- Unreal 5.8 : le « Movie Render Graph » est prêt pour la production (**source** : annonce de 5.8, forums d'Epic).
- **Ce qui vient du cinéma au temps réel pour un mode cinéma** (**inférence**) : pas de LOD visible (ou LOD continu seul), ombres complètes, lumière indirecte tracée, flou de mouvement vrai (la position d'un brin est une **fonction analytique du temps**, donc évaluable à plusieurs instants dans l'obturateur pour presque rien), accumulation de plusieurs dizaines d'images, export du semis en instances USD.

### 2.17 Les chiffres publiés et ce qu'ils ne prouvent pas

| Chiffre | Source | Ce qu'il prouve | Ce qu'il ne prouve pas |
|---|---|---|---|
| ≈ 83 000 brins pour ≈ 2,5 ms | blog tiers résumant Ghost of Tsushima (**rapporté**) ; matériel non indiqué par l'auteur | un ordre de grandeur de coût par brin d'un jeu livré sur consoles de 2020 | un coût sur un GPU de 2026 ; ce que mesure « 2,5 ms » (tri, dessin, ombre ?) |
| 250 µs pour placer plus de 100 000 objets | Guerrilla GDC 2017 (**source**) | le placement GPU est négligeable | le coût de dessin |
| 0,1 ms pour 100 000 os de vent | doc Nanite Foliage (**source**) | le vent par os est très peu cher | l'herbe (elle vise les arbres) |
| 15 → 60 images par seconde (PCG GPU contre herbe de paysage) | 80.lv, 2025-09-12 (**source**) | un gain possible en changeant de système | quoi que ce soit de reproductible : ni matériel ni scène |
| ≈ 80 images par seconde en 4K avec DLSS Quality, RTX 5090, forêt tracée | presse, GDC 2026 (**rapporté**) | la faisabilité d'une forêt tracée sur RTX 5090 | l'herbe ; un coût sur une machine moyenne |
| 1,7 million de brins envoyés avant tri en Ultra pour la démo étudiée | audit (**inférence** géométrique, non mesurée) | l'ordre de grandeur du travail inutile | un temps |
| 0,15 à 0,25 ms (semis et tri), 0,8 à 1,1 ms (dessin de 300 000 à 350 000 brins) | plan web de l'audit (**estimations**, rien de mesuré, 1440p sur un Mac à puce M) | des cibles de départ pour le web | une mesure |

**Personne ne publie à la fois brins visibles, ms GPU, matériel, résolution.** Notre propre banc le fera (partie 7).

### 2.18 Les dix techniques qui comptent le plus

1. **Brins fabriqués par hachage de la position monde, sans mémoire** (2.1) : zéro mémoire par brin, zéro motif répété, aucune création ni destruction.
2. **Tri par tuile puis par brin sur GPU, avec occlusion par la pyramide de profondeur** (2.3) : jusqu'à 75 % de brins écartés sans perte visible (2017).
3. **Liste compacte et dessin indirect** (2.4) : quelques appels par vue, au lieu d'un par tuile.
4. **Couverture constante avec LOD continu, semis emboîté et élargissement sous le pixel** (2.6, 2.7) : aucun saut, même coût à l'arrêt et en vitesse.
5. **Brin en Bézier, touffes, normales fondues vers la touffe** (2.5) : un brin rond et stable avec peu de sommets.
6. **Transmission réelle vers le soleil, avec ombre de transmission, couleur du sol à la racine** (2.8) : le plus fort gain de réalisme pour le moins de calcul.
7. **Vent qui ne coûte rien aux ombres** : deux couches d'ombre (dynamique près, figée au milieu, ombres de contact loin) (2.9).
8. **Vent de monde partagé et interaction en temps réel** (2.10, 2.11), avec tampon de coupe.
9. **Vecteurs de mouvement exacts et tirages stables** pour que le TAA et les upscalers ne scintillent pas (2.12).
10. **Chemin cinéma sur les mêmes brins** : accumulation, flou de mouvement analytique, lancer de rayons sur courbes (2.13, 2.16). Et en option de banc : **mesh shaders / graphes de travail** là où le matériel les porte (2.4).

### 2.19 Où Unreal est faible (à dépasser) et ce qu'il fait bien (le minimum)

Il fait bien : fondu de distance continu, hystérésis de création, quota par image, densité comme probabilité de rejet (le poids de la couche est le seuil de rejet, donc des bords naturels, **à reprendre dans l'idée** : c'est aussi ce que fait notre hachage), caches d'ombre séparés statique/dynamique, invalidation GPU par instance, détection de géométrie fine du TSR (**source** : lecture du source par la session de l'audit).

Il est faible : (a) placement **par le processeur** avec ≈ 3 images de retard et 65 536 instances par composant (spec TVG-F2, F3) ; (b) PCG GPU **sans collision, sans lancer de rayons, sans HLOD**, en bêta (doc) ; (c) **pas de champ de vent global ni d'interaction natifs** (lecture du source) ; (d) feuillage animé qui **invalide les ombres** chaque image sauf réglages (spec CL-6 ; forums) ; (e) Lumen et le feuillage mince : sur-occlusion et côté non éclairé trop sombre (forums, **rapporté**) ; (f) tout Nanite Foliage est **coupé par défaut** et **expérimental** (doc, lecture du source) ; (g) voxels : normales tirées au hasard par pixel, bruit pour le TAA (doc).
