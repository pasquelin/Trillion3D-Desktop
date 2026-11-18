# État de l'art : la carte du tour de recherche (DEC-150)

Cette carte rassemble, sujet par sujet, ce que les études de `docs/references/` retiennent
comme la meilleure technique connue pour le moteur. Elle ne recommande rien de nouveau : elle
reprend ce qui est écrit et verrouillé dans les études, dans
`docs/regles/03-techniques-de-pointe.md` (section « Techniques retenues par le tour de
recherche ») et dans `docs/plan/decisions.md` (DEC-136 à DEC-218). Quand une décision a
choisi autrement que l'étude, c'est la décision qui compte.

## 1. À quoi sert la carte, et comment la lire

**À quoi elle sert.** Le mainteneur veut savoir, pour chaque fonctionnalité du moteur, ce qui
se fait de mieux. La cible est 120 images par seconde avec une image réaliste, sur toutes les
plateformes et tous les matériels à égalité (DEC-148). La carte donne, en une ligne par sujet,
la technique retenue, où elle est inscrite, d'où elle vient, quel chantier la construit et quel
banc dira si elle gagne.

**Les colonnes.**

| Colonne | Ce qu'elle dit |
|---------|----------------|
| Sujet | la fonctionnalité du moteur |
| Meilleure technique retenue | la technique choisie, en mots simples |
| Id | l'identifiant dans la règle 03 (par exemple `T-GPU-9`) ; une plage (`T-CPU-17 à 24`) regroupe des lignes voisines ; « hors règle 03 » dit que l'étude n'a pas d'identifiant (voir « Incohérences relevées ») |
| Chantier | le chantier du plan qui l'écrit (P1, P2, P3…) |
| Banc | la mesure qui dira si la technique gagne ; `prep-…` est un banc de préparation proposé, `bench/…` un banc de chantier ; `B-…` ou `B#` renvoie à la liste de l'étude |
| État | voir ci-dessous |

**Les trois états.**

- **conçue, à mesurer** : la technique est écrite dans la règle 03, aucun chiffre n'est encore
  une mesure faite chez nous. C'est le cas de presque tout. Ce que la machine de mesure du
  moment (un MacBook Pro M2 Max, Metal) ne peut pas exécuter reste « conçu sans être mesuré »
  jusqu'à une machine qui le porte (DEC-142, DEC-148).
- **mesurée** : un résultat versé existe dans `bench/resultats/`. Aujourd'hui, seulement les
  premiers bancs de P1 (maths, mémoire, ECS, formats de scène et de réglages, commandes). Un
  chiffre d'une plateforme ne vaut pas pour une autre.
- **en attente de lecture de brevets** : un brevet « non tranché » touche la technique ;
  elle s'écrit, ou elle s'allume, seulement après la lecture d'un conseil en brevets
  (section 4). Ces études ne sont pas un avis juridique.

**Ce qu'il ne faut pas croire.** Aucun chiffre de ces études n'est une mesure de notre moteur :
ce sont des chiffres d'autres machines, avec leur source. Les études marquent chaque phrase
« source », « inférence » ou « non vérifié » ; la carte renvoie à elles et ne les remplace pas.

**Les études citées** (sigles de la colonne « Source », toutes dans `docs/references/`) :

| Sigle | Étude | Sigle | Étude |
|-------|-------|-------|-------|
| SOCLE | `etude-p1-socle-memoire.md` | PHY | `etude-physique.md` |
| ORDO | `etude-p1-ordonnanceur-frame.md` | ANI | `etude-animation.md` |
| ECS | `etude-p1-ecs.md` | AUD | `etude-audio.md` |
| PIL | `etude-p1-commandes-reglages-scene.md` | IHM | `etude-interface-jeu.md` |
| GPU | `etude-gpu-shaders.md` | PNJ | `etude-pnj-navigation.md` |
| AFF | `etude-affichage-latence.md` | MON | `etude-monde-ouvert.md` |
| MAT | `etude-matieres-eclairage.md` | EFX | `etude-effets-visuels.md` |
| OMB | `etude-ombres.md` | JEU | `etude-code-de-jeu.md` |
| IMG | `etude-image-temporelle.md` | EDI | `etude-editeur.md` |
| AST | `etude-assets-streaming.md` | HJ | `etude-usages-hors-jeu.md` |
| BRE | `etude-brevets-rendu.md` | WEB | `etude-export-web.md` |
| BRL | `etude-brevets-lumiere.md` | RND | `etude-rendu.md` |
| MJ | `etude-multijoueur.md` | DBG | `etude-debug.md` |
| EQP | `etude-equipe.md` | IA | `etude-modeles-ia.md` |

Le chiffre après le sigle est le paragraphe de l'étude, tel que la règle 03 le cite
(`ECS R2` = recommandation 2 ; `PNJ 10.5` = paragraphe 10.5).

---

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

### 2.17 Effets visuels

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Particules | un seul moteur sur GPU, listes des mortes et des vivantes, dessin indirect | T-EFX-1 | P6b, P2 | `prep-particules-gpu` | conçue, à mesurer |
| Particules et ECS | une particule n'est ni dans l'ECS ni dans la photo ; un effet est une entité | T-EFX-2, T-NON-37 | P1, P6b | test de sauvegarde | conçue, à mesurer |
| Particules qui touchent le jeu | simulées deux fois : version de jeu sur processeur, version visuelle sur GPU | T-EFX-3 | P6b, P5 | test d'identité | conçue, à mesurer |
| Collision d'effets | contrat unique « distance et normale », quatre sources | T-EFX-4, T-EFX-19 | P3c, P6b, P5 | `prep-collision-effets` | conçue, à mesurer |
| Rendu des particules | trois chemins choisis par effet d'après le recouvrement | T-EFX-5 | P3, P6b | `prep-particules-rendu` | conçue, à mesurer |
| Transparence et temps | sans ordre avec WBOIT prêt ; vecteurs de mouvement et masque de réactivité | T-EFX-6, T-EFX-7 | P3, P3c, P6b | `prep-particules-transparence` | en attente de lecture de brevets (AVBOIT) |
| Chaleur et distorsion | passe à part avant la translucidité sans ordre | T-EFX-8 | P3c | image de référence | conçue, à mesurer |
| Lumières des effets | grille de lumières partagée, plafond par cellule | T-EFX-9, T-EFX-10 | P3, P3c, P6b | `prep-lumieres-effets` | en attente de lecture de brevets (tirage de lumières) |
| Fumée et feu | trois paliers : flipbooks, grille 3D creuse, explosions précalculées | T-EFX-11 à 13 | P4, P6b, P10 | `prep-flipbook-mouvement`, `prep-fumee-grille` | en attente de lecture de brevets (grille creuse NVIDIA) |
| Fluides d'effet | MLS-MPM et rendu de fluide en espace écran | T-EFX-14 | P6b | `prep-fluide-mpm` | en attente de lecture de brevets |
| Éclairage neuronal de la fumée | piste de recherche, hors chemin principal | T-EFX-15 | après P10 | comparé à `prep-flipbook-mouvement` | conçue, à mesurer |
| Décalques | cuits dans la texture virtuelle, à grappes, sur personnages animés en espace UV | T-EFX-16, T-EFX-17 | P3, P4, P6b | `prep-decalques` | en attente de lecture de brevets (subdivision hiérarchique écartée) |
| Rubans, météo, éclairs | rubans en calcul, météo en trois étages, éclairs par graine, effets d'écran | T-EFX-18, T-EFX-20 à 22 | P6b, P6c | `prep-meteo` | conçue, à mesurer ; pluie à échantillons réels écartée |
| Outil d'auteur | modules ordonnés plus graphe de valeurs, aucune compilation sur une frame | T-EFX-23 | P6b, P3b, P8 | test de rechargement | conçue, à mesurer |
| Budget d'effets | en ms GPU mesurées, quatre niveaux | T-EFX-24 | P2, P6b | `prep-budget-effets` | conçue, à mesurer |
| Déterminisme et réseau | générateur par instance, tirage par hachage ; seul l'événement d'effet voyage | T-EFX-25 à 27 | P1, P6b, P6e, P9, P9b | `prep-effets-determinisme` | conçue, à mesurer |
| Chemins et repli | table « capacité, chemin, repli, état » ; effets de fond à basse priorité ; lancer de rayons au cinéma | T-EFX-28 à 30 | P2, P6b, P10 | `prep-effets-cpu-gpu` | conçue, à mesurer |

### 2.18 Code de jeu

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Itération | trois couches : données partout, code natif sur poste par correctif binaire (`subsecond`), mods en WebAssembly | T-JEU-1, T-JEU-2 | P7, P4 | `prep-recharge-code`, `prep-liaison-rechargement` | en attente de lecture de brevets (rechargement à chaud) |
| Frontière moteur-jeu | descripteurs de données à nom stable, refus d'un module d'empreinte différente | T-JEU-3, T-JEU-4 | P7, P1 | test d'empreinte | conçue, à mesurer |
| État à travers un rechargement | sérialisation des seuls champs `saved`, échange entre deux pas | T-JEU-5, T-JEU-6 | P1, P7 | `prep-etat-recharge` | conçue, à mesurer |
| Une réponse par plateforme | table « plateforme, voie, état » | T-JEU-7, T-JEU-9 | P7 | `prep-liaison-rechargement` | conçue, à mesurer |
| Panique dans un système | attrapée à la frontière du système, le système fautif est coupé | T-JEU-8 | P1, P7 | `prep-panne-systeme` | conçue, à mesurer |
| Mods | WebAssembly seulement, hôte Wasmtime derrière une interface à nous | T-JEU-10 | P7, P8b | test de limites | conçue, à mesurer |
| Entrées | couche d'intentions, carte d'entrées rechargeable, remappage et accessibilité (plancher Xbox XAG 107), échantillon relu au dernier instant | T-JEU-11 à 13 | P2, P6b, P7 | `prep-entrees-intentions` | en attente de lecture de brevets (IA d'entrées, gestes libres) |
| Caméra | pile de comportements en données, collision par requêtes en lots, scénarios nommés | T-JEU-14, T-JEU-15 | P7, P5, P6e | `prep-camera-collision`, `prep-rejeu-jeu` | en attente de lecture de brevets (caméra liée à la visée) |
| Contrôleur de jeu | machine à états compacte, transition en fonction pure | T-JEU-16 | P7, P5 | test « même entrée, même monde » | conçue, à mesurer |
| Sauvegarde | photo de l'autorité écrite par tâche de fond ; migrations déclarées ; interface de stockage par plateforme | T-JEU-17 à 19 | P1, P6, P7, P9 | `prep-sauvegarde-fond` | en attente de lecture de brevets (sauvegarde en nuage) |
| Inventaire | définition en ressource, instance compacte, conteneur en relation | T-JEU-20 | P7 | test d'échange rejoué | conçue, à mesurer |
| Capacités et effets de jeu | attribut = base + pile de modificateurs ordonnée ; échéancier en roue de temps | T-JEU-21, T-JEU-22, T-NON-50 | P7, P9 | `prep-effets-jeu` | conçue, à mesurer |
| Événements | trois sortes jamais mêlées : commandes, événements de jeu, événements de présentation | T-JEU-23 | P7, P6b | `prep-evenements-jeu` | conçue, à mesurer |
| Dialogues et quêtes | deux graphes de données dans le format de scène, conditions en expressions | T-JEU-24 | P7, P8 | tests de pseudo-localisation | conçue, à mesurer |
| Tests de jeu | un seul format : commandes datées plus empreintes d'état | T-JEU-25 | P1, P7 | `prep-rejeu-jeu` | conçue, à mesurer |
| Mécaniques en modules | une crate par mécanique, outils dans l'éditeur | T-JEU-26, T-JEU-27 | P7, P8 | `bench/build-application` | conçue, à mesurer |

### 2.19 Éditeur

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| « Jouer » | processus enfant lancé d'un instantané de la scène, image par surface partagée | T-EDI-1 | P2, P3b, P8 | `prep-editeur-image-partagee`, `prep-editeur-jouer-demarrage` | conçue, à mesurer |
| Éditeur et jeu livré | l'éditeur complet n'entre jamais dans un jeu livré ; vue de débogage en lecture seule en module | T-EDI-2 | P3b, P8 | `bench/build-application` | conçue, à mesurer |
| Actions | toute action de l'éditeur est une commande enregistrée | T-EDI-3 | P1, P3b | test de parité | conçue, à mesurer |
| Annulation | un historique par document, fusion des gestes, lot atomique | T-EDI-4 | P1, P3b, P6c | `prep-editeur-historique` | conçue, à mesurer |
| Inspecteur | par réflexion, édition multiple en un lot atomique | T-EDI-5 | P1, P3b | `prep-editeur-inspecteur-multi` | conçue, à mesurer |
| Fenêtres | natives détachables, une surface et un rythme par fenêtre, rien au repos | T-EDI-6 | P2, P3b | `prep-editeur-fenetres`, `prep-editeur-latence-entree` | conçue, à mesurer |
| Manipulateurs | déplacer, tourner, mettre à l'échelle, écrits par nous | T-EDI-7 | P3b, P2 | `bench/editeur-vue-3d` | en attente de lecture de brevets (accrochage) |
| Recherche | par la même surface que `command.search` | T-EDI-8 | P3b, P8 | durée sur 10⁶ assets | conçue, à mesurer |
| Graphes | un seul composant et un seul modèle pour matière, effets, dialogues, quêtes, animation | T-EDI-9 | P3b, P6b, P8 | `prep-editeur-graphe` | conçue, à mesurer |
| Index d'assets | persistant, incrémental, lu sur un instantané immuable | T-EDI-10 | P4, P8 | `prep-editeur-index-assets`, `prep-editeur-vignettes` | conçue, à mesurer |
| Shaders | recompilation en fond, le dernier pipeline correct reste actif | T-EDI-11 | P2, P3b | `prep-editeur-shaders-rechargement` | conçue, à mesurer |
| Édition à plusieurs | hôte qui ordonne les commandes, annulation de chacun ; CRDT seulement pour le texte long | T-EDI-12 à 14 | P8, P1 | `prep-editeur-session-commune` | en attente de lecture de brevets (édition collaborative) |
| Séquenceur | évaluation sans état ; pré-roulement et cache aux repères ; échange OpenTimelineIO | T-EDI-15 à 17 | P6e, P3b | `prep-sequenceur-evaluation`, `prep-pistes` | en attente de lecture de brevets (paires de clés, ligne de temps) |
| Extensions | deux étages (Rust de confiance, WebAssembly isolé) ; panneau d'extension en données | T-EDI-18, T-EDI-19 | P3b, P8, P7 | `prep-extension-wasm` | conçue, à mesurer |
| Assistant d'IA | niveaux d'accès par classe d'effet, lecture seule par défaut, texte `untrusted` | T-EDI-20, T-EDI-21 | P8, P8c, P1 | test sans accord | conçue, à mesurer |
| Modélisation | blockout et booléens à nous ; pinceaux de terrain sur GPU | T-EDI-22, T-EDI-23 | P8, P6c | `prep-editeur-booleens` | conçue, à mesurer |
| Profileur et réalité virtuelle | panneau de coûts lisant les compteurs par commande ; éditeur en VR bloqué sans casque | T-EDI-24, T-EDI-25 | P8 | test | conçue, à mesurer |

### 2.20 Usages hors jeu (cinéma, industrie, production virtuelle, réalité virtuelle et augmentée)

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Temps du cinéma | cadence rationnelle (24000/1001), code temporel avec images sautées, horloge image par image | T-FILM-1, T-FILM-2 | P1, P3c, P6e | `prep-temps-rationnel`, `prep-image-par-image` | conçue, à mesurer |
| Séquenceur à pistes | temps en ticks entiers, courbes, sous-séquences, plans avec caméra | T-FILM-3 | P1, P6e | `prep-pistes` | en attente de lecture de brevets (montage non linéaire) |
| Montage | OpenTimelineIO en lecture et écriture ; USD pour l'animation | T-FILM-4 | P6e, P4 | aller-retour sur montages publics | conçue, à mesurer |
| Rendu par accumulation | échantillons temporels et spatiaux, flou et profondeur de champ exacts | T-FILM-5, T-FILM-6 | P3c, P6e, P10 | `bench/film-accumulation` | conçue, à mesurer |
| Sorties image et vidéo | EXR multicouche, AV1 et codecs du système ; passes de composition (AOV) | T-FILM-7 à 9 | P3, P6e | `bench/film-export`, `bench/film-passes` | conçue, à mesurer |
| Couleur | espace déclarable dès P1, opérateurs en Rust, lecture d'OpenColorIO, ACES 2.0 | T-FILM-10 | P1, P2, P3c, P6e | `bench/film-couleur` | conçue, à mesurer |
| File de rendu | travaux reprenables, ferme de calcul sur les serveurs de P9b | T-FILM-11 | P6e, P9b | `bench/film-ferme` | conçue, à mesurer |
| Caméra de cinéma | physique, alignée sur OpenTrackIO | T-FILM-12 | P3, P6e | test d'aller-retour | conçue, à mesurer |
| Import de CAO et BIM | glTF et OpenUSD (TOSL 1.0 admise), STEP et IFC 4.3, retessellation selon la distance | T-CAO-1 à 3 | P4 | `prep-tessellation-cao` | conçue, à mesurer |
| Grandes maquettes | sous-arbre chargé à la demande, instances, `f64` puis `f32` relatif | T-CAO-4 à 6 | P1, P3, P6, P11 | `prep-grande-maquette` | conçue, à mesurer |
| Configurateurs et jumeaux | variante = commande ; liaisons OPC UA et MQTT | T-CAO-7, T-CAO-8 | P11 | `bench/jumeau-liaisons` | conçue, à mesurer |
| Rendu physiquement exact | unités photométriques dès P1, profils IES, ciel physique | T-CAO-9 | P1, P3c, P10 | test de conformité | conçue, à mesurer |
| Mur LED et suivi | projection hors axe, lecteur OpenTrackIO (FreeD en second), code temporel LTC | T-PV-1 à 3 | P3, P9c, P1 | `bench/pv-frustum`, `prep-opentrackio` | conçue, à mesurer |
| Grappe de machines | horloge commune, pas daté, barrière de présentation ; genlock en module bloqué | T-PV-4, T-PV-5 | P9c, P2 | `prep-synchro-noeuds` | conçue, à mesurer ; genlock conçu sans être mesuré |
| Vidéo professionnelle | NDI, SDI chargés à l'exécution ; ST 2110 par la bibliothèque Intel ; incrustation et habillage | T-PV-6 à 10 | P9c, P3c | `bench/pv-video-ip`, `bench/pv-incrustation` | conçue, à mesurer ; SDI et ST 2110 conçus sans être mesurés |
| Réalité virtuelle | module `xr` : OpenXR 1.1 et visionOS en même temps ; « vues » au pluriel dans P2 | T-XR-1, T-XR-2 | P2 | essai sur simulateur du runtime | conçue, à mesurer ; conçue sans être mesurée sur casque |
| Stéréo et fovéation | multivue en un seul tour pour deux yeux ; fovéation par le matériel et suivi du regard | T-XR-3, T-XR-4 | P3, P2 | `prep-stereo-multivue` | fovéation en attente de lecture de brevets (Intel, Meta) |
| Reprojection et données sensibles | rotation seule libre ; regard et mains jamais journalisés sans accord ; latence publiée de la pose à la soumission | T-XR-5 à 7 | P2, P9 | marqueurs du moteur | conçue, à mesurer |
| Réalité augmentée, passthrough | module `ar` par plateforme ; passthrough avec le premier casque | T-XR-8, T-XR-9 | P7, P8b, P2, P11 | à écrire avec le premier appareil | conçue, à mesurer |

### 2.21 Multijoueur

Les lignes ci-dessous n'ont pas d'identifiant propre dans la règle 03 (sauf `T-NET-1`) ; elles
viennent de l'étude `etude-multijoueur.md` et de DEC-136, DEC-137, DEC-147.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Modèle de réseau | serveur qui fait foi, client qui prédit, correction par retour en arrière puis rejeu ; une partie solo est une partie dont le réseau est éteint | T-NET-1 ; DEC-136 | P9 | coût du retour en arrière (12 et 24 pas) | conçue, à mesurer |
| Photo et restauration rapides | l'état prédit seul est photographié et rejoué | T-ECS-5, T-PHY-6 ; MJ § 3 | P1, P9 | `prep-ecs-photo-grain`, `prep-physique-retour` | conçue, à mesurer |
| Commandes | toute action datée du pas visé, attribuée, numérotée, même en solo | hors règle 03 (MJ § 4) | P1, P9 | test d'invariance 1, 2 et 8 workers | conçue, à mesurer |
| Bande passante | écart contre la dernière version acquittée, quantification par champ, pertinence et priorité | T-NET-1 ; MJ § 5 | P9 | `bench/reseau-serveur` | conçue, à mesurer |
| Déterminisme | « même binaire, même machine » par défaut ; identité entre architectures sur demande | T-ECS-6, T-CPU-13, T-PHY-7, T-IA-8 | P1, P5, P9 | `prep-ecs-xarch` | conçue, à mesurer |
| Transport | interface à quatre réalisations : bouclage, QUIC natif (quinn), WebTransport, WebSocket | T-NET-1, T-WEB-18 ; MJ § 7 | P9 | `bench/latence` ; `prep-web-transport` | conçue, à mesurer |
| Sécurité | le client est un adversaire ; jetons de connexion, limite d'amplification, fuzzing de chaque décodeur | hors règle 03 (MJ § 7.8) | P9 | cible de fuzz par décodeur | conçue, à mesurer |
| Serveur extractible | un seul programme, plusieurs rôles, trois tailles ; canaux ; services autour | hors règle 03 ; DEC-137 | P9b | `bench/serveurs-simulation` | conçue, à mesurer |
| Zones | une zone est un ensemble de cellules, la migration est l'extraction d'entités | T-MON-17, T-ECS-8 | P9b | à concevoir en P9b | conçue, à mesurer |
| Effets en réseau | seul l'événement d'effet voyage, jamais une particule | T-EFX-27 | P9, P9b | test de taille du message | conçue, à mesurer |
| Pair à pair et plateformes | un annuaire et un relais restent inévitables ; consoles sous accord de confidentialité | hors règle 03 (MJ § 10, 11) | P9, P9b | conçu sans être mesuré (consoles) | conçue, à mesurer |
| Module réseau d'un nouveau projet | `net` par défaut, `server` seulement pour le serveur dédié | DEC-147, DEC-101 | P1, P9 | test de build | conçue, à mesurer |

### 2.22 Débogage

Les lignes ci-dessous viennent de `etude-debug.md` et de DEC-144 ; la règle 03 ne porte pas
d'identifiant propre à cette étude. Les lignes voisines sont citées dans la colonne « Id ».

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Dessin de débogage | un seul dessin (capsules, boîtes, flèches, texte) en données dans des tampons par pas, catégories allumables, compilé à vide en production | hors règle 03 (DBG 3.2) | P1, P3, P8 | `debug-off` et `debug-draw` | conçue, à mesurer |
| Inspecteur vivant | sur la réflexion, par commande, abonnement aux changements (au plus un message par pas) | hors règle 03 (DBG 3.3) | P1, P8 | banc « observation » | conçue, à mesurer |
| Protocole de fil | un seul protocole (`link`) pour l'éditeur, le terminal, l'IA, l'appareil et le serveur | hors règle 03 (DBG 3.3) | P1, P8 | banc « observation » | conçue, à mesurer |
| Enregistrement et retour dans le temps | cadence, graine, commandes datées, photos, empreintes ; bâti sur le rejeu exact | T-PHY-16, T-IA-10, T-ANI-16, T-JEU-25 | P1, P8 | banc « photo du monde » | conçue, à mesurer |
| Profileurs | un seul flux de mesures, Tracy sur demande, petit bloc de compteurs en production | T-CPU-15, T-CPU-14, T-EDI-24 | P1, P8 | test de branchement | conçue, à mesurer |
| Débogage GPU | marqueurs, validation, crochets des fabricants | T-GPU-16 | P2 | B-GPU-11 | conçue, à mesurer |
| Vues par système | chaque module déclare ses vues avec un coût annoncé ; menu construit du catalogue | hors règle 03 (DBG 3.6) | P8 | banc « allumer ne change rien » | conçue, à mesurer |
| Console de commandes | module `console` : présente en test, absente par défaut du jeu livré | DEC-144 | P1, P8 | test de build | conçue, à mesurer |
| Principe | allumer un outil ne change jamais la simulation ; trois sorties (développement, test, production) | hors règle 03 (DBG 3.10) | P1 | banc « allumer ne change rien » | conçue, à mesurer |

### 2.23 Équipe (travail à plusieurs, versions)

Étude `etude-equipe.md`, décisions DEC-143 et DEC-145. Les bancs de l'étude sont numérotés,
sans nom `prep-…`.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Fusion de scènes | pilote de fusion champ par champ, branché dans git, installé par commande | T-DOC-5 ; DEC-143 | P1, P8 | EQP banc 1, 2, 3 | conçue, à mesurer |
| Diff lisible | `scene.diff` sémantique (déplacé, renommé, chemins lisibles) | hors règle 03 (EQP 3.4) | P1, P8 | EQP banc 4 | conçue, à mesurer |
| Découpage des scènes | par zone de travail avec `include` ; tranches par hachage pour les données denses | hors règle 03 (EQP 3.5) | P1 | EQP banc 5 (migration paresseuse) | conçue, à mesurer |
| Projet prêt pour l'équipe | `project.create` écrit les fichiers ignorés, Git LFS, verrous et pilote de fusion | DEC-145 | P1, P4 | test | conçue, à mesurer |
| Identité d'asset | indépendante du chemin | T-IO-3 | P1, P4 | test de collision | conçue, à mesurer |
| Cache de cuisson partagé | rempli par la CI | T-IO-5 | P4 | EQP banc 6 ; `prep-cuisson-cache` | conçue, à mesurer |
| Fichiers lourds | LFS, verrouillables (`asset.lock*`), jamais de verrou sur du texte | DEC-145 ; T-NON-54 | P4 | — | conçue, à mesurer |
| Édition en direct | un hôte ordonne les commandes, terminée par un commit ordinaire avec co-auteurs | T-EDI-12, T-EDI-14 | P8, P1 | `prep-editeur-session-commune` | en attente de lecture de brevets |
| Commandes de versions | écrites contre une interface (git d'abord, puis Perforce, Diversion ou Lore) ; programme `git` du système | hors règle 03 (EQP 3.13) | P1, P8 | — | conçue, à mesurer |

### 2.24 Export web (deux chemins, DEC-215)

Chemin 1 : l'export par Trillion3D (le projet est converti vers lui). Chemin 2 : notre moteur
dans le navigateur avec WebGPU. « Les deux » vaut pour les deux chemins.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Compilation WebAssembly | contrôle statique des crates de l'ensemble d'export ; profil Cargo web à part (`panic = "abort"`) | T-WEB-1, T-WEB-2 | P1, P7, P8b | `prep-web-wasm-compile` | conçue, à mesurer |
| Fils d'exécution | fournisseur de fils ; zéro fil de travail possible ; deux binaires (avec fils et SIMD si la page est isolée) | T-WEB-3, T-WEB-8, T-WEB-9 | P1, P8b | `prep-web-threads` | conçue, à mesurer |
| Boucle de frame | appelée par l'hôte ; point d'entrée « avance d'une image avec cette heure » | T-WEB-4 | P1, P7, P8b | test avec un hôte de test | conçue, à mesurer |
| Stockage | interface asynchrone (fichiers natifs, OPFS, mémoire) ; cache d'assets dans OPFS et IndexedDB | T-WEB-5, T-WEB-16, T-NON-64 | P1, P4, P8b | `prep-web-storage`, `prep-web-streaming` | conçue, à mesurer |
| Mémoire | budget par classe d'appareil, arènes réutilisées ; pas de Memory64 | T-WEB-6, T-NON-62 | P1, P8b | `prep-web-memory` | conçue, à mesurer |
| Fil principal | jamais bloqué ; commandes par canal asynchrone | T-WEB-7, T-NON-63 | P1, P8b | analyse statique | conçue, à mesurer |
| Outillage | cargo, `wasm-bindgen`, `wasm-opt` ; compilateur de nuit à date épinglée isolé dans l'outil | T-WEB-10, T-NON-67, T-NON-68 | P8b | test d'isolement | conçue, à mesurer |
| Démarrage | petit module de départ, modules chargés à la demande | T-WEB-11 | P7, P8b | `prep-web-wasm-compile` | conçue, à mesurer |
| GPU (chemin 2) | WebGPU seul, variantes de capacités, limites demandées à l'ouverture | T-WEB-12 | P2, P8b | `prep-web-shaders` | conçue, à mesurer |
| Shaders (chemin 2) | Slang vers WGSL hors ligne, validé par Naga et Tint | T-WEB-13 | P2, P8b | `prep-web-shaders` | conçue, à mesurer |
| Commandes GPU (chemin 2) | peu de commandes, fusion de passes, dessin indirect niveau 1 | T-WEB-14 | P2, P3, P8b | `prep-web-dispatch` | conçue, à mesurer |
| Textures | chemin 2 : format universel Basis par défaut ; chemin 1 : formats de l'outil d'assets de Trillion3D | T-WEB-15, T-IO-7 | P4, P8b | `prep-web-textures` | conçue, à mesurer |
| Audio (chemin 2) | AudioWorklet, tampon circulaire sans attente | T-WEB-17 | P6b, P8b | `prep-web-audio` | conçue, à mesurer |
| Réseau | WebTransport d'abord, WebSocket en repli ; un navigateur est toujours client | T-WEB-18, T-NON-66 | P9, P8b | `prep-web-transport` | conçue, à mesurer |
| Rapport d'export | honnête : ce qui est gardé, réduit ou retiré ; navigateurs garantis (Chrome, Edge, Safari 26, Firefox) | T-WEB-19, T-WEB-20 | P8b | test par navigateur | conçue, à mesurer |
| Chemin 1 | liste de ce qui manque à Trillion3D (chargeur de module, appels au moteur) ; arbre d'interface en éléments de page | T-WEB-21, T-UI-12 | P7, P8b | test de la liste | conçue, à mesurer |
| Chargement d'assets en flux | à ne pas écrire avant la lecture du conseil | T-NON-71 | P4, P8b | — | en attente de lecture de brevets |

### 2.25 Modèles d'IA (éditeur)

Étude `etude-modeles-ia.md` (non verrouillée), DEC-135, DEC-216, DEC-132. Aucun identifiant
propre dans la règle 03.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Catalogue, téléchargeur, stockage | catalogue en données, reprise après coupure, empreinte SHA-256, stockage adressé par contenu | hors règle 03 (IA 10) ; DEC-135 | P8c | à écrire au design | conçue, à mesurer |
| Exécution | process enfant sans réseau (prouvé par le graphe des crates), mémoire plafonnée, un modèle à la fois | hors règle 03 (IA 4, 10) | P8c | banc du moteur d'inférence (IA 9) | conçue, à mesurer |
| Moteur d'inférence | à trancher par banc : candle, llama-cpp en process enfant, mistral.rs, ort, tract, burn | hors règle 03 (IA 9) | P8c | banc d'inférence (IA 9) | conçue, à mesurer |
| Squelette et poids de peau | un algorithme classique d'abord ; le modèle seulement s'il le bat à la mesure | T-ANI-5, T-ANI-9 | P8c, P6b | à écrire au design | conçue, à mesurer |
| Pilotage | toutes les actions sont des commandes (`ai.models.*`) ; destructrices confirmées | T-EDI-20, T-EDI-21, DEC-132 | P8c, P1 | test | conçue, à mesurer |
| Connexion d'un agent d'IA | lecture seule par défaut (`mcp.grants = observe`) | DEC-216 ; T-NON-60 | P1, P8c | test sans accord | conçue, à mesurer |
| Licences des poids | vérifiées contre une liste de poids admis ; le catalogue les montre | hors règle 03 (IA 13) ; DEC-135 | P8c | — | conçue, à mesurer |
| PNJ à langage | module éteint par défaut, interface en P6d, mise en œuvre après P8c | T-IA-9 | P6d, P8c | `bench/pnj-langage` | conçue, à mesurer |

---

## 3. Ce qu'on fait mieux qu'Unreal

Ici seulement, Unreal se cite, pour comparer. Chaque ligne vient d'une étude ; ce sont les
constats des études, pas des mesures de notre moteur. Le gain se prouve par le banc de la
section 1.

| Sujet | Unreal d'après l'étude | Ce que nous retenons à la place | Source |
|-------|------------------------|---------------------------------|--------|
| Graphe de rendu | reconstruit à chaque image | graphe compilé, gardé et réordonnant : une scène immobile ne coûte presque rien | GPU R4 (T-GPU-10) |
| Latence d'affichage | trois images de retard dans un régime où la carte est la limite | présentation pilotée par l'heure d'affichage réelle, 1 ou 2 images en vol choisies à chaud | AFF R1, R2 (T-LAT-8, T-LAT-9) |
| Variables de réglage | pas de bornes ni d'unités déclarées, pas de provenance | registre de réglages avec défaut, bornes, unité et portée, lu sans coût | PIL (T-REG-1, T-REG-5) |
| Fusion de scènes | un fichier par acteur ; conflits possibles | fusion champ par champ, pilote branché dans git | PIL 7, EQP (T-DOC-5) |
| Ombres | cartes virtuelles à pages fondées sur des atomiques 64 bits | pages sans atomiques 64 bits ; « rien ne bouge, rien ne coûte » ; toutes les lumières portent une ombre à coût plafonné | OMB 1, 2 (T-RND-29, T-RND-32, T-RND-30) |
| Lumière indirecte et nombreuses lumières | tirage guidé par l'historique (MegaLights) qui exige rayons, champs de distance ou ombres virtuelles | grille de lumières unique, arbre de lumières, un tirage par pixel sans réservoir, caches de lumière en espace monde | MAT 2.4, BRL (T-RND-4, T-RND-9) |
| Végétation | feuillage de la géométrie virtualisée avec les défauts relevés par l'étude | feuillage proche en pièces instanciées, moyen en enveloppe à couverture conservée, lointain en impostor | RND recommandation 6 |
| Textures virtuelles | un échantillon virtuel coûte au moins deux lectures plus du calcul | rétroaction à coût nul au repos, deux chemins (éparse matérielle, table logicielle) | AST (T-IO-9, T-IO-10) |
| Interface en jeu | aucun cache par défaut, tout l'écran repeint à chaque image | arbre dans l'ECS, mise en page coupée au repos, texte à deux chemins | IHM (T-UI-1, T-UI-2, T-UI-4) |
| Particules | transparence sans ordre éteinte par défaut, limitée au bureau ; collision de pluie seulement avec la vue | transparence sans ordre dans le chemin principal avec WBOIT en repli ; contrat de collision unique à quatre sources | EFX (T-EFX-6, T-EFX-4) |
| Animation | budget d'animation désactivé par défaut | budget en millisecondes lu par la boucle, dégradation par niveaux avant tout ralentissement ; un seul format du héros à la foule | ANI 5 (T-ANI-15, T-ANI-3) |
| Réseau | compare chaque objet à une copie d'ombre à chaque passage | écart contre la dernière version acquittée, pertinence par clé de cellule, retour en arrière sur l'état prédit seul | MJ § 3, § 5 (T-NET-1) |
| Code de jeu | liaisons par nom de chaîne | descripteurs à nom stable, signature et accès déclarés ; refus d'un module d'empreinte différente | JEU (T-JEU-3, T-JEU-4) |

---

## 4. Ce qui attend le conseil en brevets

La règle du dépôt : ce qui est « non tranché » ne s'écrit pas, ou ne s'allume pas, tant qu'un
conseil en propriété industrielle n'a pas lu les revendications. Les études ont lu des pages
publiques, souvent seulement des résumés ; ce n'est pas un avis juridique. Les échéances sont
des estimations des études (vingt ans après le dépôt, ajustements éventuels) ; « — » dit que
l'étude n'en donne pas. Les brevets que les études ont tranchés sans réserve (par exemple
reprojection de rotation seule, libre selon BRE) ne figurent pas ici.

### 4.1 Brevets relevés

| Numéro | Titulaire | Sujet | Échéance estimée | Étude | Chantier qui attend |
|--------|-----------|-------|------------------|-------|---------------------|
| US 10,129,523 | Microsoft | décalage de position avec profondeur et remplissage (reprojection à 6 degrés de liberté) | — | BRE | P2 |
| US 12,568,184 | NVIDIA | interpolation entre images (génération d'images), à contourner | 2040-07 | BRE | P2, P3 |
| US 11,783,533 | Meta | extrapolation d'image avec profondeur, à contourner | 2042-02 | BRE | P2, P3 |
| US 10,733,783 | Valve | vecteurs pris à l'encodeur vidéo, à écarter | 2038-10 | BRE | P2, P3 |
| US 9,659,404 | Disney | peau : profil de Burley à deux exponentielles, à écarter | 2035-03 | BRE | P3d |
| US 8,064,726 | NVIDIA | peau : somme de gaussiennes, à écarter | 2030-09 | BRE | P3d |
| US 8,633,948 | Sunfish | transparence en trame par pointillés | 2030-11 | BRE | P3c |
| US 12,039,633 | NVIDIA | tirage de lumières par tuile à réservoirs, à contourner | 2041-06 | BRE | P3, P3c |
| US 11,663,773 ; US 12,299,801 | NVIDIA | famille du tirage de lumières (étude précédente) | 2041-02 ; 2040-09 | BRE, BRL | P3, P3c |
| US 2022/0262060 (demande) | Warner Bros | cache d'ombres statiques et dynamiques, à lire | — | BRE, OMB | P3c, P10 |
| US 11,315,310 ; US 12,423,906 ; US 11,935,177 | NVIDIA | cache de lumière en espace monde ; leurs suites | 2041-01 ; 2041-06 ; 2042-01 | BRL | P3c, P10 |
| US 11,948,246 ; US 12,646,247 | NVIDIA | famille ReSTIR (chemins) et suite | 2042-03 ; 2042-05 | BRL | P3c, P10 |
| US 12,361,635 ; US 11,922,556 ; US 12,437,371 | NVIDIA | famille de la lumière indirecte à réservoirs | 2043-11 ; 2041-04 ; 2043-07 | BRL | P3c, P10 |
| US 11,816,781 | AMD | rééchantillonnage de rayons, éventuellement dans une table de hachage | 2041-06 | BRL | P3c |
| US 11,610,360 ; US 11,631,210 | NVIDIA ; non lu | cache de radiance neuronal ; réseau « tout fusionné » | — | BRL | P10 |
| US 2021/0012562 (demande) | NVIDIA | sondes de lumière (DDGI), état non vérifié | — | BRL | P3c |
| US 10,116,916 | NVIDIA | rejet d'historique par moyenne et écart-type (anti-crénelage temporel) | environ 2037-04 | IMG | P3, P3c |
| US 11,783,455 | non précisé | écrêtage d'historique pour le débruitage | — | IMG | P3c, P10 |
| US 12,039,694 | NVIDIA | agrandissement vidéo par réseaux de neurones | — | IMG | P3c |
| US 12,657,655 | NVIDIA | mélange temporel d'images par réseaux de neurones | — | IMG | P3c |
| Texturage éparse, retour d'échantillonnage, compression neuronale | NVIDIA, Intel, AMD, Qualcomm (numéros non lus) | titres vus seulement | — | AST | P4 |
| US 9,940,689 | NVIDIA | simulation de fluide sur grille creuse, mémoire prédite par le CPU | — | EFX | P6b |
| US 10,580,198 ; US 12,651,098 | NVIDIA | rendu de fluide creux par seaux de profondeur ; simulations de particules sur volumes creux | — | EFX | P6b, P10 |
| US 12,064,688 | Activision | décalques : subdivision hiérarchique de la vue | — | EFX | P3 |
| US 7,692,647 | Microsoft | pluie à partir d'échantillons d'images réelles | accordé 2010 | EFX | P6b, P6c |
| US 6,989,840 | NVIDIA | transparence sans ordre, probablement expiré, non vérifié | — | EFX | P3c |
| Transparence sans ordre à voxels adaptatifs | Activision (brevets éventuels non trouvés) | AVBOIT | — | BRE, EFX | P3c |
| US 10,776,532 ; US 11,256,835 | NVIDIA | solveur de corps rigides à masses efficaces ; solveur linéaire parallèle | 2033-09 ; 2033-03 | PHY | P5 |
| US 10,614,541 | NVIDIA | pipeline rigide réparti CPU et GPU | 2037-06 | PHY | P5 |
| US 12,412,328 | Roblox | solveur primal (AVBD) | 2044-03 | PHY | P5 |
| US 12,403,400 | Electronic Arts | motion matching à variété de phases | — | ANI | P6b |
| US 12,154,204 ; US 12,518,455 ; US 11,887,238 | non précisé | synchronisation des lèvres apprise | — | ANI | P6b |
| US 9,510,125 | Microsoft | codage paramétrique de champs d'ondes sonores | 2034-08 | AUD | P6b |
| US 10,679,407 | Univ. de Caroline du Nord | regroupement de rayons sonores par morceaux de surface | 2035-06 | AUD | P6b |
| US 12,099,784 ; US 12,328,569 ; US 12,243,510 | à lire | son par patchs ; réponse impulsionnelle neuronale ; synthèse de son de moteur | — | AUD | P6b |
| US 11,778,403 ; US 12,096,200 ; US 10,659,908 | Dolby | personnalisation de la HRTF | — | AUD | P6b |
| Texte de Sony sur le mixage | Sony | mixage interactif, à relire | — | AUD | P6b, P8 |
| US 7,564,459 | Microsoft | Loop-Blinn, courbes de Bézier cubiques en texte (famille Slug : brevet public depuis 2026-03-17) | à confirmer | IHM | P3b |
| US 10,702,778 | Disney | mise à jour de la carte de navigation en cours de jeu | — | PNJ | P6d |
| US 8,810,590 | AMD | chemin global sur GPU avec tri en cases | 2032-09 | PNJ | P6d |
| US 12,403,402 | Bitpart AI | transcription vers réseau de tâches et « directeur » | — | PNJ | P6d |
| US 8,232,999 | DreamWorks | océan en couches de fréquence | 2031-05 | MON | P6c |
| US 9,489,762 | Primal Space Systems | flux d'événements de visibilité par région de vue | 2033 | MON | P6, P9 |
| US 2010/0113159 (demande) | non précisé | partition de mondes virtuels par serveur | — | MON | P9b |
| US 11847433 ; US 11249879 | Microsoft ; non lu | rechargement à chaud (édition et reprise ; débogage à voyage dans le temps) | 2041-12 ; — | JEU | P7 |
| US 6154878 ; US 6199203 ; US 7886287 ; US 2004/0107416 | divers | remplacement en ligne de code | — | JEU | P7 |
| US 6811490 ; US 5971856 ; US 8517839 ; US 2021/0038983 | divers ; Sony | sauvegarde de partie, partagée et en nuage | — | JEU | P6, P7 |
| CA 3056269 (famille WO 2018/167319) | Unity | collision et composition de caméra | 2038-03 | JEU | P7 |
| US 7,470,195 ; US 8,523,677 ; US 9,327,191 ; EP 2030661 | Microsoft ; Nintendo ; non lu | changements de vue de caméra liés à l'état du jeu | — | JEU | P7 |
| WO 2025/006277 ; demandes Sony sur les entrées (dont US 2022/0241688) | Microsoft ; Sony | narration générative ; entrées adaptées par IA, gestes libres | — | JEU | P7, P6b |
| US 12,211,005 (famille US 11,227,448, US 12,100,112) | NVIDIA | édition collaborative en temps réel | — | EDI | P8, P1 |
| US 10,902,684 | Microsoft | verrou de région | — | EDI | P8 |
| US 10,063,603 ; US 10,171,581 | LiveLoop | annulation collaborative | — | EDI | P8, P1 |
| US 12,468,682 ; US 10,325,014 ; US 12,038,897 | Apple ; non lu | édition collaborative | — | EDI | P8 |
| US 7,805,678 | Apple | ligne de temps et montage | — | EDI | P3b, P6e |
| US 8,134,558 ; US 6,686,918 | non lu ; Avid | édition d'animation par paires de clés ; montage non linéaire d'animations 3D | vers 2027 si accordé (inférence de l'étude) ; voir l'étude | HJ, EDI | P6e |
| US 2015/0165323 ; US 9,776,087 | Microsoft ; non lu | annulation analogique d'un monde virtuel ; conservation d'état de jeu | — | EDI | P8 |
| US 10,649,524 ; US 11,269,409 ; US 11,262,839 | Intel | rendu fovéal piloté par le regard ; prédiction du regard | — | HJ | P2, P3 |
| US 11,176,637 ; US 2022/0076373 ; US 12,141,935 | Meta | rendu fovéal selon le mouvement de l'œil | — | HJ | P2, P3 |
| US 2024/0335746 (demande) | Six Impossible Things Before Breakfast | chargement incrémental d'assets de jeu en flux | — | WEB | P4, P8b |
| US 10,987,579 | Electronic Arts | rendu 2,5D, streaming de textures et maillages depuis un serveur | — | WEB | P4, P8b |

### 4.2 Les lignes `T-NON` qui dépendent d'une lecture

Chacune interdit d'écrire un morceau avant la lecture, ou fixe la voie de contournement.

| Ligne | Ce qui attend | Chantier |
|-------|---------------|----------|
| T-NON-1, T-NON-2 | ReSTIR et tout réservoir de lumière gardé ; tirage à deux étages par cellule | P3, P3c, P10 |
| T-NON-3 | peau : profil de Burley et somme de gaussiennes ; échantillonnage par inverse de répartition | P3d |
| T-NON-4 | génération d'images : vecteurs vers l'avant, deux masques à poids imposés, décalage de position | P2, P3 |
| T-NON-5 | rejet d'historique par moyenne ± écart-type ; vecteurs basse résolution recalés par jitter | P3, P3c |
| T-NON-6 | transparence en trame par pointillés | P3c |
| T-NON-7 | ombres : hybrides, cartes à pages, cache, cascades, débruiteurs écrits avant lecture | P3c, P10 |
| T-NON-8 | chemin maison en logiciel pour réordonnancement d'appels de rayons, micro-cartes d'opacité, graphes de travail | P2, P3, P10 |
| T-NON-9 | compression neuronale « à l'échantillon » | P4, P6b |
| T-NON-13 | PNJ : transcription vers réseau de tâches ; déclenchement du chemin GPU de foule | P6d |
| T-NON-14 | physique : AVBD, solveur GPU par contrainte, pipeline rigide réparti CPU et GPU | P5 |
| T-NON-16 | animation : motion matching à variété de phases ; synchronisation des lèvres apprise | P6b |
| T-NON-21 | fovéation par le regard ; séquenceur à paires de clés ; reprojection 6 degrés de liberté | P2, P3, P6e |
| T-NON-23 | audio : champs d'ondes précalculés, regroupement de rayons, HRTF personnalisée, son de moteur | P6b |
| T-NON-26 | interface : Loop-Blinn avant confirmation de son échéance | P3b, P6b |
| T-NON-27, T-NON-28 | monde : deltas de visibilité par région ; océan en couches de fréquence | P6, P6c, P9 |
| T-NON-31, T-NON-32 | effets : mémoire de grille creuse prédite par le CPU ; volume creux en seaux de profondeur | P6b, P10 |
| T-NON-33 | décalques : subdivision hiérarchique de la vue | P3 |
| T-NON-34 | transparence à voxels adaptatifs avant relecture | P3c |
| T-NON-35 | pluie à partir d'échantillons d'images réelles | P6b, P6c |
| T-NON-46 | entrées adaptées par IA ; gestes mains libres | P6b, P7 |
| T-NON-49 | code de jeu : rechargement à chaud, sauvegarde partagée, caméra liée à la visée | P7 |
| T-NON-55, T-NON-56 | édition collaborative ; annulation sélective par clés ; séquenceur et manipulateurs | P8, P1, P3b, P6e |
| T-NON-71 | chargement d'assets en flux | P4, P8b |

---

## 5. Ce qui n'est pas vérifié

Les grands manques des études, réunis par thème, une ligne chacun.

**Plateformes non mesurées**
- Aucune mesure sur Windows, Linux, Android, iOS, consoles ni PC à GPU séparé : tout ce qui ne s'exécute pas sur Metal est « conçu sans être mesuré » (DEC-142, DEC-148).
- Aucun coût en ms sur Apple Silicon pour les sondes, cascades, surfels, GTAO, SSR, mesh shaders, rastérisation logicielle, nuages, tables du ciel (RND § 7).
- Absence d'aide matérielle aux rayons sur M2 Max déduite des tables de capacités, pas lue (RND § 7) ; limites des mesh shaders sur Apple8 : témoignages seulement.
- Ce qui exige du matériel absent : deux GPU (B-GPU-10), un casque, du genlock, un capteur de latence (AFF B8), des écrans à 240-480 Hz, un PC hybride (ORDO).
- Capture GPU déclenchée par programme sous Metal ; disponibilité et coût de MetalFX débruitant sur M2 Max (DBG, RND).
- x86-64 : maths, journal, SIMD, déterminisme inter-architectures : conçus, jamais mesurés ici (SOCLE, ECS).
- Kits de consoles sous accord de confidentialité : exigences non lues (MJ, HJ).

**Chiffres de seconde main**
- Présentations de studios (GDC 2011, 2017, 2018, 2024), billets d'Epic sur Nanite, diapositives de Karis 2021, Hillaire 2020 (accès refusé) : résumés ou liens non lus (RND, MJ).
- Chiffres de Tracy (miroirs de son dépôt), de bibliothèques de physique, d'agrandisseurs : de miroirs ou de documentations, matériel souvent non précisé (DBG, PHY, IMG).
- Comparaisons de vendeurs (Perforce, Diversion, Anchorpoint) sans mesure indépendante (EQP).
- Chiffres de grande échelle (joueurs par serveur, EVE, Fortnite, GTA Online, Warzone) : presse ou sources contradictoires (MJ).
- Coûts de calcul du réseau à 120 Hz et dimensionnement à un million de joueurs : des hypothèses, pas des mesures (MJ).

**Licences à relire**
- Toute la chaîne réseau (quinn, rustls, wtransport, iroh…) : `cargo deny` n'a pas été lancé pendant l'étude (MJ).
- Licences de `gix`, `libgit2`, `yrs`, GPUI, Feathers, `csgrs`, `transform-gizmo`, Draco, METIS, SHaRC et NRC, Stellarium, catalogues d'étoiles : de mémoire ou non lues (EQP, EDI, RND).
- Licences des poids de modèles d'IA et des données d'entraînement (LAFAN1, AMASS, RNNoise) : à relever au design (IA, ANI, AUD).
- Compatibilité de la licence de Gaia (CC BY-SA 3.0 IGO) avec la distribution du moteur : non tranchée (RND).

**Brevets**
- Aucune revendication lue en entier pour code de jeu, éditeur, export web, audio, usages hors jeu ; statuts « actif » non confirmés (JEU, EDI, WEB, AUD, HJ).
- Étude des brevets de rendu : environ 25 recherches faites sur 150 prévues ; ombres (hors cartes virtuelles), cheveux, LTC non cherchés (BRE).
- Pays où le jeu sera vendu, état réel des taxes, brevets non encore publiés : non vérifiés (BRL).

**Comportement des autres produits**
- Documentation d'Unreal (Nanite, verrous Perforce, Multi-User Editing, Network Profiler) : 403, résumés ou forums (RND, EQP, DBG).
- Existence d'un décodeur GPU des codecs de meshoptimizer, de `meshopt` conforme à `deny.toml`, présence d'outils de Godot et d'Unity dans un jeu exporté : inconnus (RND, DBG).
- Tout le code de l'export web de Trillion3D et le code des nuages et de l'atmosphère du moteur web : non relus (RND, WEB).

**Données et usages**
- Besoins réels des artistes et des designers : synthèse des produits, aucune étude indépendante (EQP).
- Valeurs de la grille de niveaux du ciel : points de départ proposés, aucun mesuré (RND).
- Plusieurs GPU : non étudié dans l'étude de rendu ; foudre, arc-en-ciel, halos, neige, flaques : pratique décrite, aucune présentation de studio lue (RND).

---

## 6. Bancs à écrire

Liste dédoublonnée des bancs de préparation proposés par les études, par chantier. Aucun n'est
une mesure faite ; chacun se lance seul sur la machine de mesure du moment, avec la machine, la
commande et le commit publiés. Un banc qui exige un autre matériel est écrit et bloqué
(DEC-142). Les bancs de P1 déjà mesurés (`prep-maths`, `prep-memoire`, `prep-ecs`,
`prep-scene-formats`, `prep-reglages-formats`, `prep-commandes-compilation`,
`prep-commandes-mcp-liste`) ne sont pas repris ; leur remesure est citée dans les tableaux.

### P1 (cœur, ordonnanceur, frame, ECS, commandes, réglages, scènes)

- Socle : `prep-maths` (lots, `fearless_simd`), `prep-memoire` (défauts de page B2, gros blocs B3, journal par centiles B4, `bench/pool` B6, temps de build B7), test d'identité des maths T1.
- Ordonnanceur et frame : `prep-frame-attente`, `prep-ordonnanceur`, `bench/ordonnanceur` (domaines, queue), `bench/frame-pipeline` (allure), `bench/frame-pipeline` (après repos B6, énergie par image B8), session de conseil Android B10.
- ECS : `prep-ecs-contention`, `prep-ecs-masse`, `prep-ecs-photo-grain`, `prep-ecs-groupes`, `prep-ecs-xarch`, `prep-ecs-simd`, `prep-ecs-relations`, `prep-ecs-positions`, `prep-ecs-classique`.
- Commandes, réglages, scènes : `prep-commandes-recherche`, `prep-commandes-socket-windows`, `prep-reglages-lecture`, `prep-scene-fusion`, `prep-cuisson-formats`, `prep-durable-plateforme`.
- Temps et couleur : `prep-temps-rationnel`.
- Débogage : `debug-off` et `debug-draw`, banc « photo du monde », banc « observation », banc « allumer ne change rien », capture GPU par programme sous Metal.
- Équipe : fusion par pilote contre git seul, variante (a) de git, 10 000 fusions au hasard, diff sémantique, migration paresseuse, cache de cuisson partagé (six bancs de l'étude, EQP § 6).
- Multijoueur : coût du retour en arrière (resimulation par pas, 12 et 24 pas), `bench/reseau-serveur`, `bench/latence`.
- Export web (socle) : `prep-web-wasm-compile`, `prep-web-threads`, `prep-web-memory`, `prep-web-storage`.

### P2 (couche GPU, présentation, latence)

- GPU : B-GPU-1 liaison, B-GPU-2 barrières, B-GPU-3 asynchrone, B-GPU-4 tuiles, B-GPU-5 alias, B-GPU-6 pilotage GPU, B-GPU-7 pipelines, B-GPU-8 shaders, B-GPU-9 graphe immobile, B-GPU-10 second GPU (bloqué), B-GPU-11 plantage, B-GPU-12 rayons.
- Présentation : `bench/pilote-de-rythme`, `bench/modes-de-presentation`, `bench/reprojection-tardive`, `bench/regularite`, `bench/precision-limiteur`, `bench/entree-haute-frequence`, `bench/hdr-sortie`, `bench/latence-materielle` (conçu, non lancé), `bench/generation-images`.
- Brevets de rendu : B-repro-1 « rotation + marge », B-gen-1 « interpolation sans masques ».
- Casque : `prep-stereo-multivue`.
- Export web : `prep-web-shaders`, `prep-web-dispatch`.
- Éditeur : `prep-editeur-image-partagee`, `prep-editeur-fenetres`, `prep-editeur-latence-entree`.
- Hors jeu : `prep-synchro-noeuds`, `prep-opentrackio`.

### P3, P3b, P3c, P3d (rendu, interface de l'éditeur, matières)

- Matières et éclairage : B1 à B9 de l'étude des matières, B-lum, B-lum-1 « nombreuses lumières », B-lum-2 « hachage ».
- Peau : B-peau-1 « noyau tabulé » (avec les bancs de peau, cheveux, yeux et tissu des matières).
- Géométrie et lumière indirecte (étude de rendu) : B1 mesh shaders ou calcul, B2 rastérisation 64 bits, B3 taille de paquet, B4 visibility buffer 64 bits, B5 traversée par niveaux, B9 transition de niveau, B11 candidats de lumière indirecte, B12 structure de scène pour les rayons, B13 AO et reflets, B14 MetalFX débruitant, B15 scène immobile avec GI et ciel, B16 ciel, B17 nuages et réutilisation, B18 HDR sur écran, B19 sélection des chemins.
- Ombres : B-om-1 « gel », B-om-5 « loin », B-om-6 « foule », B-om-7 « pénombre », B-om-8 « cheveux », B-om-10 « soleil mobile », B-om-11 « référence », B-om-12 « étalons ».
- Image dans le temps : B1 qualité, B2 coût, B3 produit scalaire contre matrices, B4 rejet, B5 scène immobile, B6 chaîne finale, B7 place de la profondeur de champ, B8 bloom, B9 histogramme, B10 génération d'images, B11 résolution dynamique, B12 entraînement.
- Interface : `prep-ui-reactivite`, `prep-ui-mise-en-page`, `prep-ui-ecritures`, `prep-ui-texte`, `prep-ui-couche`, `prep-ui-vecteurs`, `prep-ui-a11y`, `prep-ui-monde`.
- Éditeur (rendu) : `bench/editeur-vue-3d`, `prep-editeur-graphe`, `prep-editeur-shaders-rechargement`.
- Cinéma et vidéo : `prep-image-par-image`, `bench/film-accumulation`, `bench/film-passes`, `bench/film-couleur`.

### P4 (assets, cuisson, streaming)

- `prep-cuisson-cache`, `prep-codecs-blocs`, `prep-conteneur-structures`, `prep-textures-qualite`, `prep-es-lecture`, `prep-eparse-contre-table`, `prep-streaming-coupure`, `prep-retroaction`, `prep-rechargement`, `prep-neuronal-charge`.
- Autres études : `prep-tessellation-cao`, `prep-grande-maquette`, `prep-anim-codec`, `prep-audio-decodeurs`, B6 décodage des codecs de meshoptimizer, B7 ordre des triangles contre recouvrement, B10 qualité du simplificateur, `prep-editeur-index-assets`, `prep-editeur-vignettes`.
- Export web : `prep-web-textures`, `prep-web-streaming`.

### P5 (physique)

- `prep-physique-moteurs`, `prep-physique-solveur`, `prep-physique-continu`, `prep-physique-statique`, `prep-physique-cellules`, `prep-physique-sommeil`, `prep-physique-scaling`, `prep-physique-retour`, `prep-physique-determinisme`, `prep-physique-effets-gpu`, `prep-physique-requetes`, `prep-physique-personnages`, `prep-physique-vehicules`, `prep-physique-destruction`.

### P6, P6b, P6c, P6d, P6e (monde, animation, audio, effets, PNJ, film)

- Animation : `prep-anim-eval-lots`, `prep-anim-melange`, `prep-anim-ik`, `prep-anim-identite`, `prep-anim-budget`, `prep-anim-appris`, `prep-mm-recherche`, `prep-face-morphs`, `prep-skin-qualite`, `prep-skin-gpu`, `prep-foule-anim`, `bench/animation-foule`.
- Audio : B-AUD-1 `bench/audio-latence`, B-AUD-2 `prep-audio-rappel`, B-AUD-3 `prep-audio-voix`, B-AUD-4 `prep-audio-virtuel`, B-AUD-6 `prep-audio-propagation`, B-AUD-7 `prep-audio-gpu`, B-AUD-9 `prep-audio-hors-temps-reel`, B-AUD-10 `prep-audio-horloge`, B-AUD-12 `prep-audio-repos`, `prep-audio-ordre-ambisonique`, `prep-audio-appareils`.
- Effets : `prep-particules-gpu`, `prep-particules-rendu`, `prep-particules-transparence`, `prep-collision-effets`, `prep-lumieres-effets`, `prep-flipbook-mouvement`, `prep-fumee-grille`, `prep-fluide-mpm`, `prep-decalques`, `prep-meteo`, `prep-budget-effets`, `prep-effets-determinisme`, `prep-effets-cpu-gpu`.
- Monde : `prep-monde-cle`, `prep-monde-precision`, `prep-monde-prediction`, `prep-monde-cook`, `prep-monde-activation`, `prep-monde-genese`, `prep-monde-terrain`, `prep-monde-eau`, `prep-monde-ecarts`, `prep-monde-3dtiles`, B8 HLOD fusion ou simplification.
- PNJ : `bench/nav-generation`, `bench/nav-chemins`, `bench/nav-mise-a-jour`, `bench/evitement`, `bench/foule-120`, `bench/perception`, `bench/pnj-photo`, `bench/pnj-decision`, `bench/pnj-langage`.
- Film : `prep-pistes`, `prep-sequenceur-evaluation`, `bench/film-export`, `bench/film-ferme`.

### P7 (code de jeu)

- `prep-recharge-code`, `prep-liaison-rechargement`, `prep-etat-recharge`, `prep-panne-systeme`, `prep-entrees-intentions`, `prep-camera-collision`, `prep-sauvegarde-fond`, `prep-effets-jeu`, `prep-evenements-jeu`, `prep-rejeu-jeu`, `bench/build-application`.

### P8, P8b, P8c (éditeur, export web, modèles d'IA)

- Éditeur : `prep-editeur-historique`, `prep-editeur-inspecteur-multi`, `prep-editeur-jouer-demarrage`, `prep-editeur-session-commune`, `prep-editeur-booleens`, `prep-extension-wasm`.
- Export web : `prep-web-audio`, `prep-web-transport`.
- Modèles d'IA : banc du moteur d'inférence (candle, llama-cpp en process enfant, mistral.rs, ort, tract, burn), banc du téléchargeur et du stockage adressé par contenu (à écrire au design).

### P9, P9b, P9c, P10, P11

- P9b : `bench/serveurs-simulation`, `bench/cmp-traversee`.
- P9c : `bench/pv-frustum`, `bench/pv-video-ip`, `bench/pv-incrustation`.
- P10 : B-om-2 « 32 bits », B-om-3 « éparse », B-om-4 « pages », B-om-9 « loin de l'origine ».
- P11 : `bench/jumeau-liaisons`.

---

## 7. Incohérences relevées

Sans trancher : ce sont des écarts à régler par le mainteneur ou par l'agent de conduite.

1. **Études sans section propre dans la règle 03.** Le suivi (`recherche-suivi.md`) marque les études multijoueur, débogage, équipe, rendu, brevets de la lumière et modèles d'IA « écrite » (décisions DEC-136, DEC-137, DEC-143 à DEC-149), non « verrouillée ». La règle 03 n'a pour elles aucun identifiant propre (hors `T-NET-1`, `T-DOC-5`, et des lignes T-RND amendées par DEC-149). Les tableaux 2.21, 2.22, 2.23 et 2.25 écrivent donc « hors règle 03 ». Ciel, niveaux de détail (LOD), HLOD et végétation de l'étude de rendu n'ont pas non plus d'identifiant.
2. **Textures du web.** Corrigé le 2026-11-18 : `T-WEB-15` ne vise plus que le chemin 2 pour Basis et renvoie le chemin 1 aux formats de l'outil d'assets de Trillion3D, comme `T-IO-7`.
3. **Date d'expiration du brevet de peau de Disney.** Corrigé le 2026-11-18 : l'étude des matières (§ 2.6) renvoie à la date 2035-03-24 de l'étude des brevets de rendu, et cite US 8,064,726.
4. **Clé de cellule.** Corrigé le 2026-11-18 : `T-MON-1` dit 64 bits par défaut (DEC-217), option `cell-key-128` ; le banc `prep-monde-cle` confirme ou rouvre ce défaut par amendement.
5. **Brevets de l'étude de l'image dans le temps.** Corrigé le 2026-11-18 : le suivi ajoute « brevets à faire relire » (US 10,116,916, US 12,039,694 et US 12,657,655, cités par `T-NON-5`).
6. **Étude des brevets de la lumière.** Pas un écart : écarter ReSTIR en attendant la lecture est le parti prudent ; la lecture reste due avant toute réouverture. Elle recommande « un conseil relise » avant sortie commerciale ; DEC-149 écarte la famille ReSTIR sans attendre ; `T-RND-4` et `T-RND-9` écrivent en conséquence. La lecture complète des revendications de US 11,315,310, US 11,935,177, US 12,423,906 et US 11,948,246 reste demandée par l'étude (BRL § 6).
7. **Bancs sans nom `prep-…`.** Les études de rendu, d'ombres, d'image dans le temps, des matières, de la couche GPU, de l'affichage, du débogage et de l'équipe numérotent leurs bancs (`B1`, `B-om-1`…) au lieu de leur donner un nom `prep-…` ; la section 5 les garde tels quels. Un même numéro (B1, B2…) désigne des bancs différents d'une étude à l'autre.
