# État de l'art : la carte du tour de recherche (DEC-150) — partie 2/4
Index : [etat-de-l-art.md](001-etat-de-l-art.md)

## 2. Les tableaux par domaine

### 2.1 Socle et mémoire

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Données en mémoire | tableaux par colonnes (SoA), lignes de cache alignées, pas de faux partage | T-CPU-1 | P1 | `prep-ecs` | mesurée (premier tour, P1) |
| Instructions vectorielles | SIMD sur les boucles chaudes avec repli scalaire ; `fearless_simd` mis au banc contre `wide` | T-CPU-2, T-CPU-12 | P1 | B5 `prep-maths` lots | mesurée (`wide`) ; `fearless_simd` conçue, à mesurer |
| Résultats identiques d'une machine à l'autre | option `deterministic` qui fige les chemins de calcul ; test de CI ARM contre x86-64 | T-CPU-13 | P1 | T1 identité des maths | conçue, à mesurer |
| Allocateur | mimalloc 3 remesuré, arènes par frame, pools par type | T-CPU-3 | P1 | `prep-memoire` | mesurée (premier tour) ; remesure prévue (DEC-129) |
| Rendre la mémoire au système | gros blocs rendus directement par une voie sûre (`memmap2`) | T-CPU-9 | P1 | B3 « gros blocs directs » | conçue, à mesurer |
| Premières frames sans à-coup | pré-chauffage des arènes au chargement | T-CPU-10 | P1 | B2 « défauts de page » | conçue, à mesurer |
| Identifiants d'objets | handle de 64 bits, handle compact de 32 bits seulement si le banc le justifie | T-CPU-11 | P1 | B6 `bench/pool` | conçue, à mesurer |
| Grandes pages mémoire | réglage éteint par défaut, testé en CI avant d'être allumé | T-CPU-7 | P1, P4 | tests de CI | conçue, à mesurer |
| Pages de 4, 16 et 64 Kio | tests de CI à la place de mesures sur la machine | T-CPU-16 | P1 | tests de CI | conçue, à mesurer |
| Journal | latences par centile (p50, p99, p99,9) avec un lecteur qui suit | T-CPU-14 | P1 | B4 `journal` par centiles | conçue, à mesurer |
| Profilage | Tracy plus le traceur de la plateforme derrière une interface commune, coût nul éteint | T-CPU-15 | P1 | test de branchement | conçue, à mesurer |
| Temps de compilation | éditeur de liens du système sous macOS, `lld` ailleurs, frontal parallèle et Cranelift remesurés | T-BUILD-1 à 4 | P0, P1 | B7 `dev.build_time.run_series` | conçue, à mesurer ; P0 mesurée (Mac) |

### 2.2 Ordonnanceur et frame

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Ordonnanceur de base | topologie des cœurs, un worker par cœur, files sans verrou, pas fixe découplé du rendu | T-CPU-4 à 6 | P1 | `prep-ordonnanceur` | conçue, à mesurer (mesure en cours de relecture) |
| Attente précise | attente propre à chaque plateforme derrière un trait, dossier d'`unsafe` Windows préparé en P1 | T-CPU-17 | P1, P2 | B1 `prep-frame-attente` ; Windows et Linux « conçus sans être mesurés » | conçue, à mesurer |
| Conseil de performance au système | cale `PerfHintSink` (session de conseil d'Android) | T-CPU-18 | P1 | B10 session de conseil Android | conçue, à mesurer |
| Cache et mémoire partagés | domaines de cache et NUMA dans la topologie, vol « domaine d'abord » | T-CPU-19 | P1 | `bench/ordonnanceur` « domaines » | conçue, à mesurer |
| Cœurs inégaux | lecture des CPU Sets (Windows), capacité (Linux) ; règle de fin de nœud en option | T-CPU-20, T-CPU-23 | P1 | `bench/ordonnanceur` « queue » | conçue, à mesurer |
| Écrans à cadence variable | mode `follow_sim` : l'affichage suit la simulation | T-CPU-21 | P1, P2 | B7 `bench/frame-pipeline` « allure » | conçue, à mesurer |
| Allure et énergie | bancs élargis : erreur d'animation, premier pas après repos, énergie par image | T-CPU-22 | P1 | B6 « après repos », B8 « énergie par image » | conçue, à mesurer |
| Repos et chaleur | réveils regroupés, pause du travail de fond sur demande du système | T-CPU-24 | P1 | banc « repos » | conçue, à mesurer |
| Pilote de rythme | horloge de présentation : heure visée de l'image suivante, fin GPU de la précédente | T-LAT-8 | P1 (crochets), P2 | B1 `bench/pilote-de-rythme` | conçue, à mesurer |

### 2.3 ECS (données du monde)

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Stockage de base | stockage par archétypes à nous ; pas de bascule vers une bibliothèque tierce avant essai de trois astuces | T-ECS-9 | P1 | B9 `prep-ecs-classique` ; `prep-ecs` | mesurée (premier tour) ; B9 conçue, à mesurer |
| Écritures sans contention | aucune ligne de cache écrite par chaque tâche ; emprunt du magasin une fois par nœud | T-ECS-1 | P1 | B1 `prep-ecs-contention` | conçue, à mesurer |
| Relations entre entités | relation de première classe avec index inverse, sans fragmenter les archétypes | T-ECS-2 | P1 | B7 `prep-ecs-relations` | conçue, à mesurer |
| Opérations en masse | détruire, ajouter, retirer, créer N par requête, au niveau du bloc | T-ECS-3 | P1 | B2 `prep-ecs-masse` | conçue, à mesurer |
| Groupes de requêtes | `group_by` par clé et itération d'un seul groupe | T-ECS-4 | P1 | B4 `prep-ecs-groupes` | conçue, à mesurer |
| Photo du monde | choisie par bloc ou par ligne selon une part étalonnée | T-ECS-5 | P1 | B3 `prep-ecs-photo-grain` | conçue, à mesurer |
| Déterminisme entre architectures | positions en `f64`, seules les fonctions de `t3dd_math` dans les systèmes prédits ou répliqués | T-ECS-6 | P1 | B5 `prep-ecs-xarch`, B8 `prep-ecs-positions` | conçue, à mesurer |
| SIMD sans `unsafe` | niveau de build x86-64-v3 livré à côté du niveau de base, choisi au lancement | T-ECS-7 | P1 | B6 `prep-ecs-simd` | conçue, à mesurer |
| Passer d'un monde à un autre | `World::extract` pour canaux, hôte apparié et zones | T-ECS-8 | P1 | test de passage avec identités conservées | conçue, à mesurer |
| Réflexion | contrat de forme indépendant de la dérivation | T-ECS-10 | P1 | test de contrat | conçue, à mesurer |
| Changements différés | command buffers appliqués en lot, jamais de changement d'archétype au milieu d'un système | T-CPU-8 | P1 | test | conçue, à mesurer |

### 2.4 Pilotage, réglages et scènes

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Registre de commandes | un registre unique dont dérivent terminal, MCP et UTCP ; mode sans fenêtre ; test de parité | T-PIL-1 à 3 | P1 | test de parité en CI | conçue, à mesurer |
| Serveur MCP | `rmcp` épinglé derrière un trait à nous, serveur minimal à nous en plan B | T-PIL-4 | P1 | test de parité avec les deux serveurs | conçue, à mesurer |
| Texte venu d'un document | marqué `untrusted` ; outil nouveau = accord de l'utilisateur | T-PIL-5 | P1 | tests de schéma et d'approbation | conçue, à mesurer |
| Recherche d'outils | `command.search` : bonne commande dans les 3 premiers dans 95 % des cas | T-PIL-6 | P1 | `prep-commandes-recherche` | conçue, à mesurer |
| Catalogue et nombres 64 bits | OpenAPI 3.1 ; nombres au-delà de 2⁵³ en texte | T-PIL-7, T-PIL-8 | P1 | tests d'aller-retour | conçue, à mesurer |
| Prise locale sous Windows | AF_UNIX mesurée contre TCP | T-PIL-9 | P1 | `prep-commandes-socket-windows` | conçue, à mesurer (bloquée sans Windows) |
| Lecture d'un réglage en système chaud | un chargement de la copie publiée | T-REG-5 | P1 | `prep-reglages-lecture` | conçue, à mesurer |
| Réglages | registre unique, niveaux de rendu nommés, test de couverture ; schéma JSON dans le projet | T-REG-1 à 4 | P1, P3 | test de couverture | conçue, à mesurer ; formats mesurés (`prep-reglages-formats`) |
| Fusion de scènes | fusion à trois voies champ par champ, pilote de fusion branché dans git | T-DOC-5 | P1 | `prep-scene-fusion` | conçue, à mesurer |
| Fichiers d'or | TOML 1.0 écrit, 1.1 lu ; une scène réelle par version | T-DOC-6 | P1 | test de CI | conçue, à mesurer |
| Format cuit | non choisi en P1, choisi en P4 sur mesures | T-DOC-7 | P1, P4 | `prep-cuisson-formats` | conçue, à mesurer ; `prep-scene-formats` mesurée |
| Écriture durable | synchronisation complète et du dossier, renommage de remplacement | T-DOC-8 | P1 | `prep-durable-plateforme` | conçue, à mesurer |

### 2.5 Couche GPU

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Liaison des ressources | bindless complet (tas de descripteurs, tampons de descripteurs, arguments niveau 2) | T-GPU-1 | P2 | B-GPU-1 liaison | conçue, à mesurer |
| Versions des API | Vulkan 1.3+, D3D12 barrières améliorées, Metal 4 avec chemin Metal 3 écrit | T-GPU-2 | P2 | — | conçue, à mesurer |
| Files GPU | graphique, calcul asynchrone, copie, synchronisées par compteurs | T-GPU-3 | P2 | B-GPU-3 asynchrone | conçue, à mesurer |
| Barrières | pas de suivi par ressource en production ; coupures groupées par passe | T-GPU-9 | P2 | B-GPU-2 barrières | conçue, à mesurer |
| Graphe de rendu | compilé, gardé, réordonnant ; alias dans des tas placés ; fusion de passes sur GPU à tuiles | T-GPU-10, T-GPU-8 | P2, P3 | B-GPU-4 tuiles, B-GPU-5 alias, B-GPU-9 graphe immobile | conçue, à mesurer |
| Pilotage par le GPU | dessin indirect à compte écrit par le GPU (niveau 1 partout), commandes générées (niveau 2), graphes de travail en module D3D12 (niveau 3) | T-GPU-11, T-GPU-12, T-RND-13 | P2, P3 | B-GPU-6 | niveau 1 conçue, à mesurer ; 2 et 3 conçus sans être mesurés |
| Shaders | Slang en chaîne unique, inventaire de pipelines à nous exporté vers les caches des trois systèmes | T-GPU-13, T-GPU-5 | P2 | B-GPU-7 pipelines, B-GPU-8 shaders | conçue, à mesurer |
| Rust-GPU | option vérifiée en CI, sans promesse | T-GPU-14 | P2 | B-GPU-8 | conçue, à mesurer |
| Plusieurs GPU | un device par GPU, ressources partageables, un seul usage au départ, pas d'images alternées | T-GPU-4, T-GPU-15 | P2, P10 | B-GPU-10 (bloqué : deux GPU) | conçue, à mesurer (bloquée) |
| Lectures GPU vers CPU | toujours asynchrones | T-GPU-6 | P2 | test | conçue, à mesurer |
| Débogage GPU | trois étages : marqueurs maison, validation en test, crochets des fabricants ; rapports de plantage locaux | T-GPU-16, T-GPU-7 | P2 | B-GPU-11 plantage | conçue, à mesurer |
| Rayons matériels | structures d'accélération comme ressource du graphe ; capacités lues séparément | T-GPU-17 | P2, P3c, P10 | B-GPU-12 rayons (Apple8 et Apple9) | conçue, à mesurer ; Apple9 bloqué ici |

### 2.6 Présentation et latence

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Modes de présentation | attendre le système avant de lire l'entrée ; profondeur de file 1 ou 2 choisie à chaud ; Mailbox ou Immediate, jamais Fifo par défaut | T-LAT-1, T-LAT-2, T-LAT-9 | P2 | B2 `bench/modes-de-presentation` | conçue, à mesurer |
| Entrée | fil dédié, tampon sans verrou, événements datés par le système, lue au dernier instant | T-LAT-3, T-LAT-10 | P2 | B6 `bench/entree-haute-frequence` | conçue, à mesurer |
| Limiteur | attente en deux temps, précise par plateforme | T-LAT-4 | P2 | B5 `bench/precision-limiteur` | conçue, à mesurer |
| Mode basse latence | une interface : Reflex, Anti-Lag 2, XeLL par le pilote, couche ouverte, « aucun » | T-LAT-5, T-LAT-13 | P2 | B1 ; B9 `bench/generation-images` | conçue, à mesurer |
| Fréquence variable | plafond lu sur l'écran moins une marge mesurée ; écrans de 240 à 480 Hz sans plafond en dur | T-LAT-11 | P2 | B4 `bench/regularite` ; B5 | conçue, à mesurer |
| HDR | profils de sortie lus au démarrage et à chaud, interface au blanc de papier | T-LAT-12, T-RND-16 | P2, P3c | B7 `bench/hdr-sortie` | conçue, à mesurer |
| Reprojection de rotation tardive | écrite, éteinte par défaut ; aucun décalage de position avec remplissage | T-LAT-14 | P2 | B3 `bench/reprojection-tardive`, B-repro-1 | conçue, à mesurer ; décalage de position en attente de lecture de brevets |
| Comptage des images | images rendues et images affichées comptées à part ; la génération d'images ne compte jamais pour 120 | T-LAT-15 | P2, P3 | publication de la latence ajoutée | conçue, à mesurer |
| Mesure de latence | marqueurs du moteur, de l'entrée datée à l'heure d'affichage ; jamais « de bout en bout » | T-LAT-16 | P2 | B4 ; B8 `latence-materielle` (conçu, non lancé) | conçue, à mesurer |
| Rien de bloquant dans une frame | ni compilation, ni allocation système, ni I/O | T-LAT-6 | P1, P2 | tests | conçue, à mesurer |
| Génération d'images | option comptée à part, éteinte par défaut en compétitif ; produits des fabricants d'abord | T-RND-11 | P3+ | B9 ; B10 ; B-gen-1 | en attente de lecture de brevets (voir section 4) |

### 2.7 Matières et éclairage (avec géométrie, lumière indirecte et ciel)

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Élimination et dessin | scène GPU persistante, culling en deux passes (frustum puis HZB), une description de vue pour toutes les vues | T-RND-1 | P3 | MAT B1 | conçue, à mesurer |
| Géométrie | paquets de triangles (meshlets), mesh shaders ou calcul + dessin indirect derrière une même interface, mesurés | T-RND-2 | P3 | RND B1 (mesh contre indirect) ; B-GPU-6 | conçue, à mesurer |
| Visibilité | visibility buffer 64 bits classé par matière, plan B 32 bits, chemin en mémoire de tuile | T-RND-3 | P3 | MAT B2, B3 | conçue, à mesurer |
| Géométrie virtualisée | clusters à niveaux continus, rastérisation logicielle des micro-triangles ; LOD classiques et HLOD au cook | T-RND-6 (LOD et HLOD : hors règle 03) | P3, P4, P6, P10 | RND B2, B3, B8, B10 | conçue, à mesurer |
| Nombreuses lumières | grille de lumières unique, arbre de lumières, un tirage par pixel sans réservoir conservé | T-RND-4 | P3 | B-lum, B-lum-1 | en attente de lecture de brevets (tirage par tuile) |
| Lumières surfaciques | LTC, tables refaites par nous | T-RND-20 | P3 | B-lum, B5 (sheen) | en attente de lecture de brevets |
| Matière | OpenPBR en import, modèle interne plus large, multi-diffusion compensée, test « four blanc » | T-RND-21, T-RND-15 | P3, P3b | MAT B4 | conçue, à mesurer |
| Peau | module éteint par défaut ; noyau tabulé ajusté sur profils mesurés ; peau préintégrée par la courbure par défaut | T-RND-22 | P3d | MAT B5 ; B-peau-1 | en attente de lecture de brevets |
| Cheveux et fourrure | brins rastérisés en calcul, bornes dures réglables, auto-ombrage cuit, cartes en repli | T-RND-23 | P3d | MAT B6 | conçue, à mesurer ; auto-ombrage et LTC : lecture de brevets à faire |
| Yeux | modèle analytique à réfraction de la calotte | T-RND-24 | P3d | MAT B4, banc d'œil à écrire | conçue, à mesurer |
| Tissu | duvet par sheen LTC à multi-diffusion compensée | T-RND-25 | P3d | MAT B5 | en attente de lecture de brevets (LTC) |
| Eau et surfaces mouillées | océan par FFT en cascades ; mouillé = vernis d'eau | T-RND-26 | P3c, P6c | MAT B8 | en attente de lecture de brevets (océan en couches, DreamWorks) |
| Décalques et brouillard local | grappes sur un seul niveau de grille, plafond par cellule | T-RND-27, T-EFX-16 | P3, P3c | MAT B9 ; `prep-decalques` | conçue, à mesurer |
| Transparence | sans ordre à voxels adaptatifs, WBOIT en repli | T-RND-17 | P3c | MAT B7 ; `prep-particules-transparence` | en attente de lecture de brevets (AVBOIT) |
| Lumière indirecte | sans rayons matériels : sondes ou cascades ou surfels ou hachage en cache monde, passes à l'écran ; rayons là où le matériel les accélère ; famille ReSTIR écartée | T-RND-9 (premier niveau P3c : hors règle 03) | P3c, P10 | RND B11, B12, B13, B14, B15 ; B-lum-1, B-lum-2 | en attente de lecture de brevets |
| Ciel et atmosphère | petites tables rafraîchies à la demande, un seul cadre air + nuages + brouillard, météo unique, capture asynchrone | hors règle 03 (DEC-138, DEC-146) | P3c, P6 | RND B16, B17, B18 | conçue, à mesurer |
| Qualité de référence | tracé de chemins hors temps réel ; débruitage joint à l'agrandissement ; variable rate shading | T-RND-18, T-RND-19, T-RND-10 | P3c, P10 | RND B14 | conçue, à mesurer |
| Calibration | FLIP écrit en Rust, four blanc, table « capacité, chemin, repli » avec un palier par technique | T-RND-28 | P3, P3c | MAT B4 et tous les bancs de matières | conçue, à mesurer |

### 2.8 Ombres

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Rien ne bouge, rien ne coûte | compteur de version des ombres, aucune passe sans changement | T-RND-29 | P3, P3c | B-om-1 « gel » | conçue, à mesurer |
| Toutes les lumières portent une ombre | atlas à cache puis un rayon stochastique par échantillon sous budget ; ombre de contact écran au-delà | T-RND-30 | P3c, P10 | B-om-6 « foule » | en attente de lecture de brevets (ombres hybrides, cache) |
| Lumières moyennes | atlas à cache, parties statique et dynamique séparées, octaèdre pour l'omnidirectionnel | T-RND-31 | P3c | B-om-6 | en attente de lecture de brevets (cache d'ombres) |
| Pages d'ombre | profondeur seule, sans atomiques 64 bits ; texture éparse en option | T-RND-32, T-RND-7 | P10 | B-om-2 « 32 bits », B-om-3 « éparse » | conçue, à mesurer |
| Gestion des pages | table à deux niveaux, pages sales par compteurs, pages pour le soleil et quelques lumières | T-RND-33 | P10 | B-om-4 « pages » | conçue, à mesurer |
| Soleil mobile | direction quantifiée, pages rafraîchies en roulement | T-RND-34 | P3c, P10 | B-om-10 | conçue, à mesurer |
| Visibilité et pénombre | trois segments (écran, carte, rayon) ; blocage sur les mips, rayons aux pixels incertains | T-RND-35, T-RND-36 | P3c, P10 | B-om-7 « pénombre », B-om-11 « référence » | conçue, à mesurer ; rayons matériels conçus sans être mesurés |
| Débruitage d'ombre | débruiteur à nous, par lumière, sans réservoir ; FidelityFX (MIT) en étalon ; SIGMA écarté | T-RND-37 | P10 | B-om-12 « étalons » | en attente de lecture de brevets (débruiteurs) |
| Ombre par matériau | complète, simplifiée, proxy ou rien ; cheveux par visibilité cuite | T-RND-38 | P3c, P6b, P6c | B-om-8 « cheveux » | conçue, à mesurer |
| Ombre lointaine et grands mondes | champ de distance global ou de hauteur ; tout relatif à la caméra, pages en entiers 64 bits | T-RND-39 | P6, P10 | B-om-5 « loin », B-om-9 « loin de l'origine » | conçue, à mesurer |
| Niveaux de qualité | par palier de matériel lu au démarrage (0 à 4) | T-RND-40 | P3, P3c | valeurs fixées après les B-om | conçue, à mesurer |

### 2.9 Image dans le temps

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Agrandissement, étage 1 | analytique, à nous, sur tous les matériels | T-RND-41 | P3 | IMG B1, B2 | en attente de lecture de brevets (rejet d'historique) |
| Agrandissement, étage 2 | réseau de poids à nous (S, M, L), INT8, mêmes poids partout | T-RND-42 | P3c | IMG B1 à B4 | en attente de lecture de brevets |
| Entrées communes | vitesse universelle, masques de réactivité, de translucidité, d'animation | T-RND-43 | P3 | bande passante mesurée | conçue, à mesurer |
| Contrat d'agrandisseur | un contrat ; DLSS, FSR, XeSS, MetalFX en modules éteints, choisis à la mesure | T-RND-44, T-RND-5 | P3 | IMG B1, B2 | conçue, à mesurer |
| Réseau portable | trois variantes de multiplication choisies par capacité | T-RND-45 | P2, P3c | IMG B3 | conçue, à mesurer ; hors Metal conçue sans être mesurée |
| Entraînement | données et pertes à nous, scènes à licence libre vérifiée | T-RND-46 | P3c | IMG B12 | conçue, à mesurer |
| Chaîne finale | exposition par histogramme, bloom pyramidal, tonalité par table 3D, bruit de lissage | T-RND-47 | P3c | IMG B6, B8, B9 | conçue, à mesurer |
| Effets d'objectif | flou de mouvement par tuiles, profondeur de champ, grain : modules éteints par défaut | T-RND-48 | P3c | IMG B6, B7 | conçue, à mesurer |
| Résolution dynamique | tailles d'entrée dynamiques, hystérésis, garde-fou 120 | T-RND-49 | P3 | IMG B11 | conçue, à mesurer |
| Scène immobile | l'historique converge puis se fige ; coût quasi nul | T-RND-50 | P3 | IMG B5 | conçue, à mesurer |
| Sortie HDR | grande plage et large gamut de bout en bout | T-RND-16 | P3c | AFF B7 | conçue, à mesurer |

### 2.10 Assets et streaming

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Identité d'asset | 128 bits aléatoires en fichier d'accompagnement, liens par identifiant | T-IO-3 | P1, P4 | test de collision et de reconstruction | conçue, à mesurer |
| Cuisson | hermétique, empreinte BLAKE3, identique sur ARM et x86-64 | T-IO-4 | P4 | `prep-cuisson-cache` | conçue, à mesurer |
| Cache de cuisson partagé | local puis partagé par un petit protocole HTTP, rempli par la CI | T-IO-5 | P4 | `prep-cuisson-cache` | conçue, à mesurer |
| Conteneur | blocs de 64 Kio, un codec par bloc (aucun, LZ4, zstd, GDeflate), sans Oodle | T-IO-6 | P4 | `prep-codecs-blocs`, `prep-conteneur-structures` | conçue, à mesurer |
| Textures | formats natifs par plateforme (BC ou ASTC) avec RDO ; Basis seulement pour le web chemin 2 | T-IO-7 | P4, P8b | `prep-textures-qualite` | conçue, à mesurer (voir « Incohérences relevées ») |
| Entrées-sorties | interface de lecture unique remplie par DirectStorage, Metal IO ou io_uring, repli sur fil | T-IO-1, T-IO-8 | P2, P4 | `prep-es-lecture` | conçue, à mesurer ; DirectStorage et io_uring conçus sans être mesurés |
| Résidence et texture virtuelle | gestionnaire unique à budget en ms ; texture virtuelle à deux chemins (éparse matérielle, table logicielle) | T-IO-9, T-RND-8 | P2, P4, P6, P6c | `prep-eparse-contre-table`, `prep-streaming-coupure` | en attente de lecture de brevets (texturage éparse) |
| Retour d'échantillonnage | coût nul au repos, mixte matériel et shader | T-IO-10 | P4 | `prep-retroaction` | en attente de lecture de brevets |
| Rechargement à chaud | poignées, permutation à la frontière d'image | T-IO-11, T-IO-2 | P4 | `prep-rechargement` | conçue, à mesurer |
| Compression neuronale | codec réservé dans le conteneur ; « à la charge » avant « à l'échantillon » | T-RND-14, T-NON-9 | P4, après P10 | `prep-neuronal-charge` | en attente de lecture de brevets |

### 2.11 Physique

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Moteur physique | choisi par banc avant le design : Rapier, Box3D, Jolt, PhysX ; Rust sûr d'abord | T-PHY-1 | P5 | `prep-physique-moteurs` | conçue, à mesurer |
| Pas et solveur | un pas par image à 120 Hz, démarrage à chaud, détection continue par corps | T-PHY-2 | P5, P1 | `prep-physique-solveur`, `prep-physique-continu` | conçue, à mesurer |
| Monde statique | arbres par cellule construits en fond ; positions locales `f32` | T-PHY-3 | P5, P6, P4 | `prep-physique-statique`, `prep-physique-cellules` | conçue, à mesurer |
| Sommeil | par îlot, coût nul à chaque étage | T-PHY-4 | P5 | `prep-physique-sommeil` | conçue, à mesurer |
| Parallélisme | tâches de l'ordonnanceur seules, groupées par domaine de cache | T-PHY-5 | P5, P1 | `prep-physique-scaling` | conçue, à mesurer |
| Retour en arrière | photo complète sans état caché ; hash d'état par pas ; resimulation des seuls îlots touchés | T-PHY-6 | P1, P5, P9 | `prep-physique-retour` | conçue, à mesurer |
| Déterminisme | « même binaire, même machine » par défaut ; identité entre architectures en option | T-PHY-7 | P5, P9 | `prep-physique-determinisme` | conçue, à mesurer |
| Où tourne la physique | de jeu sur processeur ; d'effets sur GPU avec repli processeur | T-PHY-8, T-PHY-9 | P2, P5, P6b | `prep-physique-effets-gpu` | en attente de lecture de brevets (solveur GPU) |
| Requêtes | lots de rayons et formes sur un instantané publié à la fin du pas | T-PHY-10 | P5, P6d | `prep-physique-requetes` | conçue, à mesurer |
| Personnage | contrôleur léger à nous (lancer de capsule, résolution de plans) | T-PHY-11 | P5, P6d | `prep-physique-personnages` | conçue, à mesurer |
| Véhicules | lancers de formes, sous-pas, modèle de pneu ; module éteint | T-PHY-12 | P5 | `prep-physique-vehicules` | conçue, à mesurer |
| Destruction | préfracturée avec graphe de support plus fracture limitée ; débris à budget | T-PHY-13 | P5, P4, P9 | `prep-physique-destruction` | conçue, à mesurer |
| Flottaison | échantillons de la hauteur d'eau sous quelques points | T-PHY-14 | P5, P6c | test de coût | conçue, à mesurer |
| Ragdoll actif | moteurs à ressort amorti, pose cible par articulation, plafond de ragdolls | T-PHY-15 | P5, P6b | `prep-physique-moteurs`, `prep-anim-ik` | conçue, à mesurer |
| Enregistrement du monde physique | rejeu pas à pas dans l'éditeur ; affichage de débogage commun | T-PHY-16 | P3b, P5, P8 | test de rejeu | conçue, à mesurer |

### 2.12 Animation

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Compression de clips | format à nous, erreur mesurée à la distance d'un sommet ; ACL seulement en étalon | T-ANI-1 | P4, P6b | `prep-anim-codec` | conçue, à mesurer |
| Évaluation | par lots SoA et SIMD, graphe compilé en tableaux, inertialisation par défaut | T-ANI-2 | P6b | `prep-anim-eval-lots`, `prep-anim-melange` | conçue, à mesurer |
| Du héros à la foule | un seul format de clip et de pose | T-ANI-3 | P6b, P6d | `prep-foule-anim` | conçue, à mesurer |
| Motion matching | classique, module pour les personnages principaux, recherche à 5-20 Hz, sans variété de phases | T-ANI-4 | P6b | `prep-mm-recherche` | en attente de lecture de brevets (variété de phases écartée) |
| Modèles appris | Learned Motion Matching, diffusion : modules éteints après P8c, données admises | T-ANI-5 | P8c, P6b | `prep-anim-appris` | conçue, à mesurer |
| Cinématique inverse | solveurs à nous ; verrouillage d'orteil par contacts annotés au cook | T-ANI-6 | P6b, P5, P4 | `prep-anim-ik` | conçue, à mesurer |
| Boîtes de combat | déterministes (classe A), requêtes de sol en lots | T-ANI-7 | P5, P6b | `prep-anim-identite` | conçue, à mesurer |
| Visage | contrôles creux (FACS), correspondance ARKit et MediaPipe, visèmes cuits | T-ANI-8 | P6b, P3d, P4 | `prep-face-morphs` | conçue, à mesurer |
| Voix vers visage | appris, éteint par défaut, jamais un seul fabricant | T-ANI-9 | P6b, P8c | `prep-face-morphs` | en attente de lecture de brevets (synchro des lèvres) |
| Déformation | skinning linéaire, quaternions duaux par région, os correctifs | T-ANI-10 | P6b, P3d | `prep-skin-qualite` | conçue, à mesurer |
| Skinning GPU | un seul chemin en calcul, pose inchangée gratuite, vecteurs de mouvement par os | T-ANI-11, T-RND-12 | P2, P3, P6b | `prep-skin-gpu` | conçue, à mesurer |
| Foules animées | évaluées sur GPU avec le format des héros, quatre niveaux alignés sur ceux de l'IA | T-ANI-12 | P6b, P6d | `bench/animation-foule` | conçue, à mesurer |
| Reciblage | fait au cook | T-ANI-13 | P4, P6b | test d'écart de pose | conçue, à mesurer |
| Classes d'état | classe A (autorité) et classe B (cosmétique) dès P1 | T-ANI-14 | P1, P6b, P9 | `prep-anim-identite` | conçue, à mesurer |
| Budget d'animation | en ms, dégradation par niveaux avant tout ralentissement | T-ANI-15 | P1, P6b | `prep-anim-budget` | conçue, à mesurer |
| Débogage d'animation | trace, diagnostic du motion matching, tampon de poses | T-ANI-16 | P6b, P8 | test de rejeu | conçue, à mesurer |

### 2.13 Audio

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Mélangeur | à nous sur `cpal` sans son option `realtime` ; idées de kira et Firewheel, pas leur code | T-AUD-1 | P6b | B-AUD-2 `prep-audio-rappel` | conçue, à mesurer |
| Échanges avec le fil audio | files sans attente un-à-un (`rtrb`) | T-AUD-2 | P1, P6b | B-AUD-2 | conçue, à mesurer |
| Latence | rendu dans le rappel du périphérique, taille de bloc lue à l'ouverture | T-AUD-3, T-LAT-7 | P1, P6b | B-AUD-1 `bench/audio-latence` | conçue, à mesurer |
| Horloge | commandes sonores datées à l'échantillon ; l'horloge du périphérique fait foi | T-AUD-4 | P1, P6b, P6e | B-AUD-10 `prep-audio-horloge` | conçue, à mesurer |
| Codecs | Opus par défaut ; FLAC, WAV, Vorbis à l'import ; décodeurs en Rust sûr | T-AUD-5 | P4, P6b | B-AUD-5 `prep-audio-decodeurs` | conçue, à mesurer |
| Son spatial | HRTF directe pour une trentaine de sources, ambisonique d'ordre 1 à 3 en champ commun | T-AUD-6 | P6b | B-AUD-3 `prep-audio-voix` ; `prep-audio-ordre-ambisonique` | en attente de lecture de brevets (HRTF personnalisée) |
| Objets de plateforme | Atmos, DTS:X, Windows Sonic, Apple par les API du système | T-AUD-7 | P6b, P2 | conçu sans être mesuré hors plateforme | conçue, à mesurer |
| Propagation | graphe de zones et portails partagé avec les PNJ ; occlusion et diffraction par rayons | T-AUD-8 | P4, P5, P6b, P6d | B-AUD-6 `prep-audio-propagation` | en attente de lecture de brevets (champs d'ondes, regroupement de rayons) |
| Audio sur GPU | seulement ce qui tolère un bloc de retard ou le hors temps réel | T-AUD-9 | P2, P6b | B-AUD-7 `prep-audio-gpu` | conçue, à mesurer |
| Milliers de voix | estimateur d'audibilité hors du rappel, trois niveaux de voix | T-AUD-10 | P6b | B-AUD-3, B-AUD-4 `prep-audio-virtuel` | conçue, à mesurer |
| Mixage | bus, instantanés, ducking, chaîne latérale en données de projet | T-AUD-11 | P6b, P8 | test de sonie | en attente de lecture de brevets (texte de Sony) |
| Outils de conception sonore | éditeur de mixage, auditeur qui dit pourquoi un son est inaudible | T-AUD-12 | P8, P6b, P7 | test à quatre cas | conçue, à mesurer |
| Musique interactive | horloge musicale en échantillons dans le fil audio | T-AUD-13 | P6b | test d'alignement sur 10⁴ transitions | conçue, à mesurer |
| Son et autorité | le son est de la présentation, jamais de l'autorité ; événements datés à clé stable | T-AUD-14 | P6b, P9, P6d | test de rattrapage | conçue, à mesurer |
| Rendu hors temps réel | déterministe bit à bit, sans dépendance au périphérique | T-AUD-15 | P6e | B-AUD-9 `prep-audio-hors-temps-reel` | conçue, à mesurer |
| Repos et appareils | « mode repos » qui agrandit le bloc ; latence annoncée par le système | T-AUD-16 | P6b | B-AUD-12 `prep-audio-repos` ; `prep-audio-appareils` | conçue, à mesurer |
| Voix réseau | module `voice` éteint par défaut : Opus et RNNoise | T-AUD-17 | P9b, P6b | essai d'aller-retour de voix | conçue, à mesurer |
| Synthèse procédurale | modale (impacts), granulaire (moteurs) | T-AUD-18 | P6b, P4 | B-AUD-7 | en attente de lecture de brevets (son de moteur) |

### 2.14 Interface en jeu

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Arbre d'interface | retenu dans l'ECS, parent-enfant de première classe, drapeaux sales par aspect | T-UI-1 | P1, P3b | `prep-ui-reactivite` | conçue, à mesurer |
| Mise en page | Taffy derrière nos types, frontières de recalcul à nous, coupée au repos | T-UI-2 | P3b, P1 | `prep-ui-mise-en-page` | conçue, à mesurer |
| Texte : composition | pile Parley (Fontique, HarfRust, Skrifa, ICU4X), cache par contenu | T-UI-3 | P3b, P4 | `prep-ui-ecritures` | conçue, à mesurer |
| Texte : rendu | atlas calé sur la grille de pixels ; courbes exactes sur GPU en second | T-UI-4 | P3b, P3 | `prep-ui-texte` | en attente de lecture de brevets (Loop-Blinn) |
| Dessin et couche | formes par instances en une passe ; interface à la résolution de l'écran | T-UI-5 | P3, P3b | `prep-ui-couche` | conçue, à mesurer |
| Vello | module facultatif, jamais sur le chemin du jeu | T-UI-6 | P3b, P8 | `prep-ui-vecteurs` | conçue, à mesurer |
| Accessibilité | sémantique dans le modèle, arbre AccessKit construit seulement quand une technologie d'assistance est connectée ; lecteur d'écran pour consoles | T-UI-7, T-UI-8 | P1, P2, P3b, P6b | `prep-ui-a11y` | conçue, à mesurer |
| Navigation et saisie | arêtes explicites puis spatiale, focus par joueur, IME, tactile, manette | T-UI-9 | P1, P2, P3b | test de déterminisme de la navigation | conçue, à mesurer |
| Langues | Fluent et ICU4X derrière nos types, mise en page début/fin | T-UI-10 | P3b, P4 | test de pseudo-localisation | conçue, à mesurer |
| Panneaux dans le monde | trois modes : texture si sale, courbes directes, couche de compositeur | T-UI-11 | P6b, P3b | `prep-ui-monde` | conçue, à mesurer |
| Interface à l'export web | chemin 1 : l'arbre se convertit en éléments de page avec ARIA | T-UI-12 | P8b | à étudier en P8b | conçue, à mesurer |

### 2.15 PNJ et foules

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Budget d'IA | temps d'IA par pas réglable, marché de quatre niveaux de détail, jamais la seule distance | T-IA-1 | P6d | `bench/foule-120` | conçue, à mesurer |
| Cadence de décision | 5-20 Hz au-dessus d'un mouvement à 120 Hz | T-IA-2 | P6d | `bench/foule-120` | conçue, à mesurer |
| Décision | trois étages en données Rust : emplois du temps, arbre plat avec utilité, planificateur hiérarchique | T-IA-3 | P6d | `bench/pnj-decision` | en attente de lecture de brevets (transcription vers réseau de tâches écartée) |
| Navigation | tuiles du monde ; `rerecast` et `polyanya` mesurés, les nôtres si ils perdent | T-IA-4 | P6d, P4, P6 | `bench/nav-generation`, `bench/nav-chemins`, `bench/nav-mise-a-jour` | en attente de lecture de brevets (mise à jour de carte) |
| Évitement | ORCA à nous à trois niveaux ; chemin GPU écrit, déclenchement après relecture | T-IA-5 | P6d | `bench/evitement` | en attente de lecture de brevets (chemin GPU) |
| Liens à état | portes, ascenseurs, sauts : un drapeau de coût, jamais une regénération de tuile | T-IA-6 | P6d | `bench/nav-mise-a-jour` | conçue, à mesurer |
| Perception | rayons en lots à budget, ouïe par événements et graphe de zones partagé | T-IA-7 | P6d, P5, P6b | `bench/perception` | conçue, à mesurer |
| IA en réseau | système d'autorité, graine par entité, état compact dans la photo | T-IA-8 | P1, P6d, P9 | `bench/pnj-photo` | conçue, à mesurer |
| PNJ à modèle de langage | module éteint par défaut ; l'IA classique décide, le modèle propose | T-IA-9 | P6d, P8c | `bench/pnj-langage` | conçue, à mesurer |
| Débogage de l'IA | trace de décision, superpositions dans l'éditeur, test par scénarios | T-IA-10 | P6d, P8 | test de rejeu | conçue, à mesurer |
| Circulation et population | graphe de routes et de trottoirs cuit par cellule, quatre niveaux | T-MON-14 | P6d | `bench/foule-120` | conçue, à mesurer |

### 2.16 Grands mondes

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Clé de cellule | entière hiérarchique ; 64 bits par défaut (DEC-217), option 128 bits | T-MON-1 | P1, P6 | `prep-monde-cle` | conçue, à mesurer |
| Précision | matrices en `f64` sur CPU, une réduction vers `f32` relative à la caméra ; origine flottante en option | T-MON-2, T-MON-3 | P3, P3c, P6 | `prep-monde-precision` | conçue, à mesurer |
| Streaming | sources multiples, prédiction au rayon `v × L + r` | T-MON-4 | P6, P4 | `prep-monde-prediction` | en attente de lecture de brevets (flux de visibilité) |
| Contenu d'une cellule | autorité dans le monde simulé, présentation en dehors | T-MON-5 | P1, P6, P9 | test de rejeu ; `prep-monde-cook` | conçue, à mesurer |
| Activation | par lots de colonnes en parallèle, étalée sur plusieurs images | T-MON-6 | P6, P4 | `prep-monde-activation` | conçue, à mesurer |
| Génération | déterministe en deux étages : le lourd au cook, le léger à l'exécution | T-MON-7, T-MON-8 | P1, P4, P6, P6c | `prep-monde-genese` | conçue, à mesurer |
| Assemblage par règles | module facultatif, déterministe par graine | T-MON-9 | P6c, P8 | test d'identité par graine | conçue, à mesurer |
| Terrain | carte de hauteurs par tuile, maillage par quadtree piloté par le GPU contre clipmap | T-MON-10 | P6c | `prep-monde-terrain` | conçue, à mesurer |
| Planète | module `planete` facultatif, quadtree de cube | T-MON-11 | P6, P6c | `prep-monde-precision`, `prep-monde-terrain` | conçue, à mesurer |
| Eau | un seul champ de hauteur lu par physique, son, navigation et rendu ; océan par FFT | T-MON-12 | P6c, P5 | `prep-monde-eau` | en attente de lecture de brevets (océan en couches) |
| Météo, vent, temps | déterministes (graine et temps daté) | T-MON-13 | P6, P6c, P3c | test à deux machines | conçue, à mesurer |
| Sauvegarde du monde | par écarts de cellule, version de génération et migration | T-MON-15 | P4, P6, P9 | `prep-monde-ecarts` | conçue, à mesurer |
| Réseau et zones | pertinence par clé de cellule ; serveurs par zones | T-MON-16, T-MON-17 | P9, P9b | `bench/cmp-traversee` | conçue, à mesurer |
| Monde réel | lecteur de 3D Tiles 1.1 à nous (module `geo`) ; tuiles de Google seulement affichées en ligne | T-MON-18, T-MON-19, T-CAO-6 | P11, P4, P6 | `prep-monde-3dtiles` | conçue, à mesurer |
| Outils de monde | panneau de monde, cook par cellule en fond | T-MON-20 | P8, P8c | test | conçue, à mesurer |

