# Spec — Illumination globale temps réel (Lumen) et ray tracing matériel

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | Renderer, RenderCore, Engine, RHI, MetalRHI, MeshUtilities |
| **Design associé** | `docs/design/illumination-globale.md` |

## 1. Périmètre

Cette spec couvre :

- l'illumination globale diffuse et les réflexions temps réel de Lumen : représentation de la scène (cache de surface, champs de distance par mesh, champ de distance global), rassemblage final, cache de radiance en espace monde, réflexions, translucidité, ciel et émissifs ;
- la variante de Lumen par ray tracing matériel (éclairage des impacts par le cache de surface ou évalué au point d'impact) ;
- l'infrastructure de ray tracing matériel dont elle dépend : structures d'accélération, instances, budgets, maillages de repli de la géométrie virtualisée, état sur Metal ;
- un survol de MegaLights et de l'éclairage stochastique commun, pour l'éclairage direct à très grand nombre de lumières.

Elle laisse à d'autres specs : les ombres virtuelles (`ombres-virtuelles`), la géométrie virtualisée Nanite elle-même (`geometrie-virtualisee`), l'éclairage direct clusterisé (`renderer-shading-et-eclairage`), le graphe de rendu (`render-graph`) et la RHI (`rhi`). Elle renvoie à ces specs quand le comportement de Lumen s'y appuie sans le redéfinir.

## 2. Rôle du système

Lumen fournit un éclairage indirect diffuse et des réflexions spéculaires dynamiques, sans pré-calcul, pour des scènes dont la géométrie, les lumières et le ciel changent. Le système :

- maintient une représentation simplifiée et persistante de la scène (cartes de surface éclairées, champs de distance) interrogeable par rayons ;
- capture les matériaux des surfaces dans un atlas, puis les éclaire en continu (lumière directe, rebonds) par petites fractions à chaque frame ;
- lance, pour chaque pixel, des rayons indirects mutualisés par des sondes en espace écran et par un cache de radiance monde ;
- fournit un éclairage diffuse débruité, une occlusion ambiante et des réflexions rugueuses à brillantes ;
- sert aussi les surfaces translucides (volume de lumière et réflexions) ;
- peut remplacer le lancer de rayons logiciel par du ray tracing matériel, au prix d'une scène d'accélération maintenue à chaque frame ;
- expose des budgets et des vitesses de mise à jour pour arbitrer qualité, retard de l'éclairage et coût.

Le moteur dépend de lui pour l'éclairage ambiant de tout le contenu opaque, pour les réflexions, pour la lumière indirecte dans les volumes (brouillard, translucidité) et, via l'infrastructure de ray tracing, pour d'autres effets (ombres stochastiques, MegaLights).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Lumen | système d'illumination globale et de réflexions temps réel | contient plusieurs sous-systèmes ci-dessous |
| Surface Cache | atlas de cartes de surface (albédo, normale, profondeur, émissif) et de leur éclairage | représentation éclairée de la scène que les rayons lisent |
| Mesh Cards | petit ensemble de plans orientés autour d'un mesh, générés hors ligne | un mesh en porte au plus 32 |
| Mesh Distance Field | champ de distance signée par asset, par mesh | voxels de faible résolution, flux par niveaux de détail |
| Global Distance Field | champ de distance signée de toute la scène, en clipmaps emboîtés autour de la caméra | composé à partir des champs par mesh |
| Software Ray Tracing | lancer de rayons logiciel dans les champs de distance | chemin par défaut quand le matériel n'est pas utilisé |
| Hardware Ray Tracing | lancer de rayons dans des structures d'accélération matérielles | exige le support RHI |
| Hit Lighting | éclairage évalué au point d'impact (matériau complet, ombres tracées) | alternative à la lecture du cache de surface |
| Radiosity | rebonds multiples calculés sur les cartes de surface | alimente l'atlas d'éclairage indirect |
| Screen Probe Gather | rassemblage final par sondes placées sur l'écran | méthode par défaut |
| World Space Radiance Cache | grille de sondes monde en clipmaps, mise à jour par budget | éclairage lointain pour les sondes écran |
| Irradiance Field Gather | variante : sondes monde pré-intégrées, interpolées par pixel | qualité moindre, coût moindre |
| ReSTIR Gather | variante expérimentale par réservoirs | non détaillée |
| Translucency Volume | volume froxel de lumière indirecte pour les surfaces translucides | |
| Far Field | représentation lointaine en ray tracing matériel, au-delà de la scène proche | désactivée par défaut |
| BLAS / TLAS | structure d'accélération de géométrie / de scène | |
| Nanite (repli) | maillage de repli simplifié utilisé pour le ray tracing | mode par défaut ; autres modes : géométrie streamée, clusters |
| MegaLights | éclairage direct stochastique pour très grand nombre de lumières | expérimental, exige le ray tracing matériel |

## 4. Flux de bout en bout

### 4.1 Une frame avec Lumen par défaut (rassemblage par sondes écran, lancer logiciel)

1. **Début de frame, tâches parallèles à la visibilité.** Sur des threads de tâches, le système met à jour la scène Lumen : ajouts et retraits de groupes de primitives et de cartes (paquets de 128), lecture du retour d'usage envoyé par le GPU lors de frames précédentes (jusqu'à 4 lectures en vol, donc plusieurs frames de retard), décision des pages à capturer sous budget. Une autre tâche rassemble les lumières utiles à la surface cache.
2. **Capture des cartes.** Après la préparation de la géométrie virtualisée, les cartes demandées sont rasterisées en projection orthographique dans un atlas de capture temporaire (maillages classiques et géométrie virtualisée), puis recopiées, compressées au passage, dans l'atlas persistant. Les couches sont : profondeur, albédo, normale, émissif. Une carte réallouée à une autre résolution recopie son éclairage précédent.
3. **Éclairage du cache de surface (calcul asynchrone si possible).** Un histogramme de priorité sur toutes les pages choisit quelles tuiles de 8 par 8 texels sont mises à jour cette frame, séparément pour la lumière directe et pour l'indirect. La lumière directe est calculée par tuile (jusqu'à 8 lumières par tuile), avec ombres hors écran tracées dans les champs de distance ou en ray tracing matériel. La Radiosity trace des rayons depuis des sondes posées sur les cartes (une par 4 texels, 4 par 4 rayons), les filtre et les intègre. Un dernier passage combine albédo, émissif, direct et indirect dans l'atlas d'éclairage final, que tous les rayons liront.
4. **Champ de distance global et cache de radiance.** Le champ global est mis à jour de façon partielle (nouvelles zones exposées par le déplacement de caméra, objets modifiés). Le cache de radiance monde marque les sondes réellement utilisées par l'écran, réutilise celles de la frame précédente, et en retrace un nombre borné (100 par frame par défaut) selon leur priorité.
5. **Après la passe de géométrie : sondes en espace écran.** Une sonde est posée par tuile de 16 par 16 pixels (octaèdre de 8 par 8 directions), plus des sondes adaptatives placées là où l'interpolation échoue (jusqu'à 8 par tuile, dans la limite de la moitié du nombre de sondes uniformes). Les directions sont tirées par importance : forme du lobe du matériau et éclairage entrant de la frame précédente.
6. **Lancer hiérarchique.** Chaque rayon essaie d'abord l'écran (parcours hiérarchique de profondeur sur l'image précédente), puis, si activé, les champs de distance par mesh (distance limitée à 180 cm par défaut) et les terrains, puis le champ global jusqu'à la distance maximale (20 000 par défaut), ou, avec le ray tracing matériel, les structures d'accélération. Un impact est éclairé en échantillonnant les cartes du mesh touché dans l'atlas final. Un rayon sans impact lit le ciel ; l'éclairage plus lointain vient du cache de radiance.
7. **Filtrage et intégration.** Les sondes sont filtrées dans l'espace (3 passes), puis intégrées (harmoniques sphériques ou octaèdre pré-intégré) ; les pixels interpolent leurs sondes de façon stochastique, avec poids de profondeur et de normale. Une occlusion courte portée plein-résolution restitue les contacts. Un filtre temporel accumule jusqu'à 10 frames avec rejet par distance et normale, et mode de mise à jour rapide près des objets mobiles.
8. **Réflexions.** Les pixels sous le seuil de rugosité tracé (0,4 par défaut) reçoivent un rayon par pixel (échantillonnage du lobe, avec biais), tracé comme ci-dessus (écran, champs de distance, global ou matériel, option de cache de radiance pour les rayons rugueux, trace linéaire d'écran pour le lointain). Une résolution par reconstruction écran (5 échantillons), un filtre temporel (12 frames) et un filtre bilatéral débruitent. Au-dessus du seuil, la réflexion rugueuse vient des sondes diffuses.
9. **Translucidité.** Un volume froxel (cellules de 32 pixels, jusqu'à 8000 de la caméra) reçoit la lumière indirecte par traces ou via un cache de radiance séparé ; le brouillard volumétrique peut le réutiliser.
10. **Composition.** L'éclairage indirect et l'occlusion sont composés avec la lumière directe. Le champ lointain et l'éclairage du ciel s'ajoutent aux rayons sans impact.

### 4.2 Chemin « rien ne change »

Même sans mouvement : la liste de pages est reparcourue en entier, l'histogramme recalculé, une fraction fixe de l'atlas (1/32 en direct, 1/64 en indirect) est réécrite, les sondes écran sont retracées à chaque frame, la sélection de sondes du cache de radiance est recalculée. Seuls les travaux déclenchés par une modification (captures de cartes, mise à jour du champ global, reconstruction des instances d'accélération) disparaissent. Le coût de fond est donc constant (défaut LUM-F1).

### 4.3 Chemin d'erreur et dégradations

- **Atlas plein** : les nouvelles cartes baissent de résolution ou ne sont pas allouées ; un message à l'écran indique le pourcentage de sursouscription.
- **Données de traçage absentes** (pas de champs de distance générés, pas de support matériel) : message à l'écran, éclairage incorrect.
- **Changement de taille d'atlas, de format d'éclairage ou de pré-exposition mise en cache** : toutes les cartes sont retirées et recapturées.
- **Pipelines de ray tracing matériel non compilés** : un matériau noir opaque remplace les impacts jusqu'à la fin de la compilation en arrière-plan.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | primitives de la scène (groupes, cartes, champs de distance, proxies de ray tracing) | scène, maillages, géométrie virtualisée | à chaque ajout, retrait, déplacement | cartes et champs par mesh produits hors ligne |
| entrée | lumières, ciel, atmosphère | éclairage direct, ciel | chaque frame | rejet des lumières sans contribution indirecte ; changement brutal de couleur (x4 ou /4) accélère la propagation |
| entrée | tampon de géométrie, profondeur, vitesse, image précédente | passe de géométrie | chaque frame | les traces d'écran lisent l'image et la profondeur de la frame précédente |
| entrée | réglages de volume de post-traitement | utilisateur, monde | par frame | distance de scène, distance de trace, qualité, vitesse de mise à jour, rugosité max, rebonds |
| sortie | éclairage diffuse indirect et occlusion par pixel | composition | chaque frame | |
| sortie | réflexions (rugosité faible à moyenne) | composition, translucidité | chaque frame | |
| sortie | éclairage de surface cache pour d'autres systèmes | brouillard, translucidité | chaque frame | |
| sortie | demandes de résidence de pages haute résolution | retour GPU vers CPU | chaque frame, retard de plusieurs frames | |
| sortie | scène d'accélération (TLAS) et SBT | MegaLights, autres effets de ray tracing | chaque frame | |
| entrée | capacités RHI (inline, shaders RT, indirect, async, compaction) | RHI | init | conditionne les chemins |

Contrat attendu des autres systèmes : une scène qui peut ajouter ou retirer des primitives sans hitch, un graphe de rendu qui permet des passes asynchrones sur la file de calcul, des capacités RHI déclarées, et des données hors ligne (cartes, champs de distance).

## 6. Modèle d'exécution

**Threads.**
- La mise à jour de la scène Lumen est une tâche parallèle (paquets de 128 primitives ou cartes), lancée tôt et attendue plus tard par le thread de rendu. La collecte des lumières est une autre tâche.
- Le thread de rendu construit le graphe, lit les retours GPU (verrouillage de tampons de lecture), alloue les pages, remplit le tableau des cartes.
- Le calcul asynchrone sert à l'éclairage de scène, au rassemblage, parfois aux réflexions. Avec le ray tracing matériel, il n'est permis que si la RHI sait lancer des rayons en asynchrone ou si les passes sont inline.
- La construction de la scène d'accélération sur le CPU : collecte parallèle des primitives, groupage d'instances, tâches de liaison de matériaux ; le TLAS lui-même se construit sur le GPU.

**Propriété.**
- La table de pages, l'allocateur, les groupes de primitives vivent côté CPU, propriété du thread de rendu et des tâches de mise à jour qui se terminent avant leur usage.
- Les atlas, les sondes, les historiques sont des ressources GPU persistantes, par vue.

**Ordre dans la frame.** collecte et mise à jour de la scène Lumen, mise à jour du champ global, capture de cartes, éclairage de la surface cache, mise à jour du cache de radiance, passe de géométrie, rassemblage (placement, rayons, traçage, filtrage, intégration, temporel), réflexions, translucidité, composition. La scène d'accélération est prête avant tout passage qui l'utilise ; avec le rassemblage asynchrone, le système attend sa construction avant de lancer le travail.

**Parallélisme.** Les passes d'éclairage de scène et le rassemblage peuvent se recouvrir avec le graphique si la RHI le permet. Les captures de cartes, les lectures de retour GPU et la scène d'accélération introduisent des attentes entre files.

**Limites de vues.** Le nombre de vues pour lesquelles Lumen travaille est borné ; les vues secondaires (reflets planaires, captures de réflexion) ne mettent pas à jour la scène Lumen.

## 7. Mémoire

- **Atlas de surface cache** : 4096 par 4096 texels par défaut (échelonnable, borné à 8192), pages de 128 par 128 ; sous-allocation par tailles puissances de deux (jusqu'à 64 tailles de bacs). Couches : profondeur 16 bits, albédo compressé en blocs, normale compressée, émissif compressé en blocs ; éclairage direct, indirect (en résolution réduite), et final dans un format 11-11-10 bits flottants par défaut. Atlas de capture temporaire séparé, atlas de facteurs de sous-échantillonnage d'ombre.
- **Grandes structures persistantes** : tableau des cartes, des pages, des groupes de primitives (copiés par vue ; une scène par origine de vue, partagée pour les captures cubiques).
- **Allocations par frame** : tampons d'indices de pages, histogramme, tampons de sondes écran (atlas de directions : nombre de sondes fois 64 rayons), atlas de trace, tampons d'index de rayons, masques d'ombre, traces d'ombre ; toutes allouées via le graphe de rendu (ressources transitoires).
- **Cache de radiance** : 4 clipmaps, grille de 48 cubes, sonde de 32 par 32 directions, atlas de 128 par 128 sondes ; un second cache pour la translucidité (grille de 24, sonde de 8). Un dépassement de l'atlas de sondes donne un rendu incorrect (documenté).
- **Champ de distance global** : atlas de pages creux, 4 clipmaps, résolution de 252 par clipmap avec Lumen, plus un cache « surtout statique » séparé (coût mémoire additionnel indiqué par la documentation de la variable).
- **Champs par mesh** : atlas de briques de 8 cubes, profondeur plafonnée, plus indirection ; densité par défaut 0,2 voxel par unité, résolution maximale par asset 256.
- **Ray tracing** : BLAS de chaque géométrie (compactés après construction, taille estimée à la moitié avant compaction), pool de géométries résidentes de 400 Mo, tampon d'instances, tampon de description par vue, tampon de travail de construction (arrondi à un multiple pour éviter les pics), tampons de sommets partagés pour les géométries dynamiques (4 Mo par tas, collectés après 30 cycles), SBT persistante.
- **Indirections** : le chemin chaud d'un impact lit successivement l'index de la carte du mesh, la table de pages (virtuelle vers physique), puis l'atlas final : trois indirections par rayon et par échantillon, plus la grille d'objets du champ global (jusqu'à 4 objets par cellule).
- **Historiques** : un jeu par vue pour le rassemblage, les réflexions, la translucidité et MegaLights.

## 8. Invariants

- **INV-1** : tout ce qui est lu par un rayon vient de l'atlas d'éclairage final, jamais de matériaux évalués en direct, sauf mode d'éclairage à l'impact explicite.
- **INV-2** : une page de surface cache est soit non mappée, soit mappée vers exactement une région physique de l'atlas ; une région est possédée par au plus une page.
- **INV-3** : toute carte conserve toujours en résidence son niveau de résolution le plus bas (pages verrouillées) ; seules les résolutions supérieures sont évictables.
- **INV-4** : la quantité de texels mis à jour par frame (capture, éclairage direct, radiosity, retraçage de sondes) est bornée par un budget, jamais par la quantité de changements.
- **INV-5** : l'éclairage stocké est exprimé avec une pré-exposition fixe indépendante de l'exposition de la frame ; la changer invalide tout.
- **INV-6** : un rayon qui touche l'intérieur d'une surface ne doit pas réinjecter l'éclairage de cette même surface (garde contre la rétroaction) ; un biais de départ évite l'auto-intersection.
- **INV-7** : les mises à jour de scène (ajout, retrait) ne modifient la table de pages que par des opérations dont les effets GPU sont ordonnés avant leur lecture.
- **INV-8** : les structures d'accélération référencées par une scène restent valides tant que la scène l'est (références gardées).
- **INV-9** : les sondes de cache de radiance utilisées par l'écran sont marquées avant le calcul ; une sonde non marquée pendant plusieurs frames est libérée (8 par défaut).

## 9. Cas limites et pièges

- **CL-1 Fuites de lumière.** Murs fins, planchers, objets dont les cartes ne couvrent pas la surface. Lumen réduit les fuites avec : surface des champs de distance gonflée, pondération par plan des sondes de radiosity, test d'occlusion de sondes, décalage des points d'impact. Aucune garantie : les biais sont nombreux et se compensent.
- **CL-2 Objets fins et feuillage.** Les feuillages (deux faces, couvertures partielles) utilisent des champs gonflés, des pas augmentés, une transparence stochastique par pas et un décalage de cartes plus fort ; l'éclairage est moins fiable.
- **CL-3 Miroirs et rugosité nulle.** Le suivi de rebonds de réflexion multiples n'existe qu'avec le ray tracing matériel et l'éclairage à l'impact ; sinon un seul rebond, et les impacts voient la surface cache (basse résolution, lente à se mettre à jour). Un retour d'usage force alors la haute résolution et un rythme de mise à jour 4 fois supérieur sur les pages vues en réflexion.
- **CL-4 Grandes scènes ouvertes.** La géométrie interrogeable est bornée par la distance de vue de la scène (20 000 par défaut) et par les 4 clipmaps ; au-delà, seul le champ lointain (ray tracing matériel, désactivé) ou le ciel existent. Les cartes ont une résolution plafonnée (512) et une densité maximale par unité.
- **CL-5 Atlas sursouscrit.** Les pages basse résolution gardent leur place, les pages haute résolution sont évincées par ancienneté ; message à l'écran.
- **CL-6 Cartes de mesh limitées.** Au plus 32 cartes par mesh ; transformations non orthogonales non supportées ; un mesh trop petit (moins de 10 unités) est exclu ; deux faces majoritaires tombe sur une projection en boîte simplifiée.
- **CL-7 Translucide.** Les matériaux translucides ne sont pas dans la surface cache de base : la lumière qui les traverse vient du volume froxel ; les réflexions sur translucide passent par le cache de radiance ou, en matériel, par un traçage dédié (réfraction possible avec éclairage à l'impact).
- **CL-8 Lumières par tuile.** L'éclairage direct de la surface cache retient 8 lumières par tuile (les plus fortes) ; les autres sont perdues pour la tuile (valeurs de 4 à 32 permises).
- **CL-9 Retard de l'éclairage.** Une lumière qui change se propage sur la surface cache en au moins 32 frames pour la fraction à basse priorité, puis s'accumule encore dans le rassemblage (10 frames) et les réflexions (12 frames) ; les mouvements brusques de caméra poussent hors de ce budget (mode de caméra rapide : cartes plus petites, deux fois plus de captures par frame).
- **CL-10 Hits sur l'image précédente.** Les traces d'écran lisent l'image précédente ; un objet qui bouge vite ou apparaît laisse de la traînée ou des erreurs d'occlusion pendant une frame ou plus ; un rejet par profondeur historique atténue.
- **CL-11 Géométries qui ne concordent pas.** Le maillage de repli de la géométrie virtualisée, le champ de distance et les cartes sont trois approximations différentes de la surface ; les biais (départ de rayon, normale, recul à la reprise d'un trace d'écran, distance de saut des faces arrière) compensent mais produisent des fuites ou des auto-ombres selon l'échelle.
- **CL-12 Hors vue.** Les pages proches du frustum sont mises à jour 2 fois plus vite ; derrière la caméra, les cartes vieillissent selon la distance. Un retournement rapide montre un éclairage retardé.
- **CL-13 Changement de pré-exposition, de format ou de taille d'atlas.** Reconstruction totale de la scène Lumen, avec hitch.
- **CL-14 Variante MegaLights.** Pas de lumières directionnelles par défaut ; la fonctionnalité exige le ray tracing matériel (le lancer logiciel n'y est qu'une option désactivée par défaut) ; une lumière peut choisir les ombres virtuelles à la place, avec un coût par lumière significatif.

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Mise à jour de la scène Lumen (ajouts, retraits, requêtes de pages) | thread + travail CPU | chaque frame, même scène immobile pour le parcours de requêtes | nombre de primitives et de cartes ; paquets de 128 |
| Parcours de toutes les pages pour l'histogramme de priorité (deux fois : liste puis sélection) | travail inutile | chaque frame | nombre de pages |
| Éclairage direct de fraction fixe de l'atlas (1/32) | travail inutile quand statique | chaque frame | taille d'atlas, nombre de lumières par tuile |
| Radiosity (1/64 de l'atlas, probes tous les 4 texels, 16 rayons) | travail inutile quand statique | chaque frame | taille d'atlas |
| Capture de cartes (jusqu'à 300 pages par frame, 12,5 % réservés au rafraîchissement des matériaux) | GPU de rasterisation + compression | à l'apparition de géométrie, aux changements de matériau, à l'invalidation | nombre de cartes visibles, résolution |
| Compilation du shader de capture de cartes (durée de l'ordre d'une dizaine de secondes d'après la lecture `[à vérifier par mesure]`) | compilation | à la création des matériaux | permutations de matériaux |
| Mise à jour du champ global (partielle) | GPU | déplacement de la caméra, objets mobiles | taille des clipmaps, nombre d'objets modifiés |
| Rassemblage : 64 rayons par sonde, une sonde par 256 pixels, plus adaptatives | GPU | chaque frame | résolution d'écran (nombre de sondes) |
| Traçage global : pas adaptatifs dans le champ, lecture d'un maximum de 4 objets par cellule | GPU (divergence) | chaque frame | étapes, densité d'objets (mesh SDF très coûteux si recouvrements) |
| Mise à jour du cache de radiance (100 sondes par frame, 1024 rayons chacune au plein) | GPU | chaque frame | priorité, dégradation par sous-échantillonnage |
| Réflexions : un rayon par pixel sous le seuil + résolution + deux filtres | GPU | chaque frame | résolution, proportion de pixels brillants, rebonds |
| Lecture de retour GPU (pages demandées, opérations de scène) | attente / latence | chaque frame | quatre lectures en vol |
| Construction de la scène d'accélération (collecte des instances, upload, tampon d'instances GPU, TLAS) | CPU + GPU | chaque frame quand le ray tracing est actif | nombre d'instances (la documentation de la variable signale un surcoût notable au-delà de 100 000) |
| Mise à jour des BLAS dynamiques (peau, déformation) | GPU | chaque frame par géométrie dynamique visible | nombre de triangles dynamiques ; budget désactivé par défaut |
| Compilation et liaison des pipelines de ray tracing et de la SBT (parallèle, persistante) | compilation + thread | à l'apparition de matériaux ; mise à jour différentielle | nombre de segments de géométrie, de matériaux |
| Éclairage à l'impact en matériel | GPU lourd | si activé | tout le matériau évalué à chaque impact |
| Compaction des BLAS | GPU + lecture de retour | après construction statique | nombre de géométries |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `LUM-F1` | Coût de fond constant sur scène immobile | l'éclairage de surface (direct 1/32, indirect 1/64 de l'atlas) choisit toujours des pages à mettre à jour par âge ; aucune détection d'absence de changement ni de convergence | GPU consommé indéfiniment sans changement visible ; limite le gain d'une scène statique | D16 | haute |
| `LUM-F2` | Rassemblage recalculé de zéro à chaque frame | les sondes écran retracent 64 rayons chacune et les historiques lissent seulement le bruit ; le cache de radiance retrace jusqu'à son budget par priorité d'âge | coût proportionnel à la résolution, même caméra et scène fixes ; éditeur et captures coûtent la même chose qu'en jeu | D16 | haute |
| `LUM-F3` | Gestion de la surface cache pilotée par le CPU | tâches CPU par primitive et carte, lecture de retour GPU avec latence de plusieurs frames, allocation de pages côté CPU ; la variante pilotée par le GPU existe mais est marquée travail en cours et désactivée | coût CPU croissant avec la scène ; popping des résolutions ; une lecture manquée retarde la haute résolution | D7 | haute |
| `LUM-F4` | Permutations de capture de cartes et de ray tracing | chaque matériau produit des variantes pour la capture de cartes (opaque et translucide) et, en matériel, des variantes d'impact ; la compilation dure plusieurs secondes d'après la lecture `[à vérifier par mesure]` ; les pipelines sont créés en arrière-plan avec un matériau noir de remplacement | saccades à la création de matériaux ou pops d'éclairage noir ; temps de cuisson et de démarrage | D6 | haute |
| `LUM-F5` | Trois ou quatre représentations qui doivent concorder | cartes de mesh, champs de distance (par mesh et global), maillage de repli de la géométrie virtualisée, scène d'accélération ; désaccords compensés par des dizaines de biais réglables | fuites, auto-ombres, réglages par scène ; surface de tests énorme | hors liste | haute |
| `LUM-F6` | Reconstruction totale sur changement de configuration d'atlas | changer taille, compression, format d'éclairage ou pré-exposition mise en cache retire toutes les cartes de mesh | hitch de plusieurs frames, perte de l'éclairage accumulé | D16 | moyenne |
| `LUM-F7` | Scène de ray tracing reconstruite à chaque frame | la scène d'accélération est à durée de vie d'une frame (la RHI ne prévoit pas le multi-frame) ; instances transitoires, tampon d'instances, TLAS reconstruits ; coût signalé au-delà de 100 000 instances | coût de fond du ray tracing proportionnel au nombre d'instances même scène immobile | D16, D7 | haute |
| `LUM-F8` | Budgets d'accélération désactivés par défaut | construction des BLAS et mise à jour dynamique sans limite par frame tant que le budget vaut moins ou égal à zéro | pics de GPU à l'arrivée de beaucoup de géométrie ou d'animation ; pas de garantie de temps de frame | D16 | moyenne |
| `LUM-F9` | Contraintes Metal : peu de capacités RT | le backend Metal ne déclare ni construction asynchrone des structures, ni table de liaison persistante, ni construction indirecte de la structure de haut niveau (capacité distincte des données d'instances indirectes, qui sont déclarées au niveau de shader récent et utilisées par Metal), ni opérations de cluster ; le ray tracing passe par un convertisseur de shaders. Constat de lecture : aucune de ces capacités n'est posée par le backend Metal ; pour la construction indirecte de la structure de haut niveau, aucun backend lu ne la pose [à vérifier ailleurs que sur Metal] | le ray tracing matériel y est plus coûteux qu'ailleurs ; l'asynchrone de Lumen ne s'applique qu'en inline | hors liste | moyenne |
| `LUM-F10` | Débordements non gérés | l'atlas de sondes de radiance déborde en rendu incorrect (documenté dans la variable) ; l'atlas de cartes sursouscrit dégrade sans recours | artefacts visibles sans recouvrement automatique | hors liste | moyenne |
| `LUM-F11` | Dépendance à la reconfiguration complète du rendu | activer ou désactiver le ray tracing matériel, le champ lointain, les captures recrée l'état de rendu de tous les composants | hitch massif ; empêche un basculement à chaud fluide | D16 | moyenne |
| `LUM-F12` | Monde ouvert limité | clipmaps du champ global et cartes bornés par une distance de scène ; plusieurs échelles sans lien ; chemin lointain réservé au ray tracing matériel | éclairage absent au loin ; pas de partition du monde | D12 | moyenne |
| `LUM-F13` | Éclairage direct de la surface cache recalculé séparément | l'éclairage de scène lance ses propres traces d'ombre (champs de distance ou matériel) au lieu de réutiliser les ombres de l'éclairage direct de la vue ; sélection limitée à 8 lumières par tuile | double coût d'ombres, divergences entre ombre directe et ombre vue dans le GI | hors liste | moyenne |
| `LUM-F14` | Retard d'éclairage non borné de façon lisible | plusieurs étages d'accumulation temporelle indépendants (surface cache, radiosity, rassemblage, réflexions), chacun avec ses fenêtres | durée de propagation d'un changement difficile à prédire ; fantômes sur objets mobiles | hors liste | moyenne |
| `LUM-F15` | Surface de réglage énorme | plusieurs centaines de variables, plusieurs lues seulement au démarrage ou provoquant une reconfiguration ; états dispersés entre console, projet, volume de post-traitement | pilotage difficile, comportements non reproductibles d'un projet à l'autre | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Lecture de l'image précédente pour les impacts d'écran.** Pratique à bas coût mais source de traînées et de rétroactions ; contrainte historique d'un rendu qui ne dispose pas encore de l'éclairage de la frame courante.
- **Éclairage mis en cache avec pré-exposition fixe.** Garde le format flottant court (11-11-10 bits) dans sa plage ; avertissement à l'écran quand l'exposition sort de la plage ; contrainte de format plutôt que choix de qualité.
- **Mode de ray tracing de la géométrie virtualisée par maillage de repli.** Génération d'un maillage différent de ce qui est rasterisé, source de désaccords (CL-11) ; contrainte historique, car le ray tracing exige des triangles et que la géométrie virtualisée n'en expose pas.
- **Biais multiples et variables de réglage par fonctionnalité.** Résultat d'un empilement de représentations (LUM-F5) ; à éviter en réduisant le nombre de représentations.
- **Activation par plusieurs niveaux de configuration** (projet, volume, console, périphérique) dont certains exigent un redémarrage ou une recréation globale (LUM-F11, LUM-F15).
- **Pipeline expérimental activé par drapeau** (rassemblage par réservoirs, éclairage stochastique de la surface cache, pilotage GPU de la scène) : plusieurs chemins parallèles non maintenus au même niveau.
- **Mélange de trois chemins de lancer** (logiciel par mesh, logiciel global, matériel) avec des résultats légèrement différents : un moteur neuf n'a pas à porter les trois.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Priorisation par histogramme** des mises à jour d'éclairage : l'effort va aux pages proches de la caméra, récemment vues en réflexion, ou jamais mises à jour. Bon mécanisme de budget.
- **Hiérarchie de lancer** : écran, puis géométrie proche, puis grande échelle, puis cache monde : chaque étage coûte moins par distance parcourue.
- **Sondes mutualisées en espace écran** avec placement adaptatif et importance sampling du lobe du matériau et de l'éclairage entrant de la frame précédente.
- **Cache de radiance monde** pour la lumière lointaine, réutilisé entre frames et entre fonctionnalités, avec priorité d'âge et libération des sondes inutilisées.
- **Surface cache virtuelle** avec résolution basse toujours résidente et haute résolution demandée par retour d'usage : bon compromis mémoire.
- **Partage de cartes entre instances identiques** et fusion de composants proches.
- **Mise à jour partielle et décalée du champ global**, avec cache « surtout statique » séparé des objets mobiles.
- **Flux et résidence par référence des géométries de ray tracing**, avec pool de mémoire, évictions par ancienneté et taille, compaction.
- **SBT persistante avec mises à jour différentielles** et pipelines créés en arrière-plan sans bloquer.
- **Abstraction de capacités RHI** (inline, pipeline complet, asynchrone, indirect) qui permet un repli propre.
- **Éclairage stochastique avec débruitage temporel et spatial guidé par visibilité** (MegaLights) : coût quasi indépendant du nombre de lumières.
- **Outils de visualisation et messages à l'écran** (atlas plein, données absentes, pré-exposition hors plage).

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** : une scène immobile, caméra fixe, ne doit consommer qu'un coût de fond quasi nul : les mises à jour d'éclairage de surface, de sondes monde et de rassemblage doivent pouvoir s'arrêter quand tout a convergé (D16).
- **EX-2** : tout travail de gestion de la scène de rendu pour Lumen (cartes, pages, requêtes) doit croître avec ce qui change, non avec la taille de la scène ; le parcours complet par frame est interdit sur le chemin chaud (D7, D16).
- **EX-3** : la quantité de travail d'illumination par frame est bornée par un budget explicite, avec priorité et dégradation prévisible, mesurable en temps GPU.
- **EX-4** : l'éclairage mis en cache doit survivre à un changement d'exposition, de résolution ou de qualité sans reconstruction totale.
- **EX-5** : le chemin de capture et d'éclairage ne doit introduire aucune permutation de shader qui ne soit pas précompilée au chargement ; aucune compilation en jeu, aucun matériau de remplacement visible (D6).
- **EX-6** : toute représentation de la scène (cartes, champs de distance, géométrie de ray tracing) doit dériver d'une même source pour réduire les désaccords, ou exposer leur écart de façon mesurable.
- **EX-7** : le système doit offrir un chemin lancer-de-rayons logiciel qui fonctionne sans ray tracing matériel, afin de couvrir la machine de référence et les plateformes sans support.
- **EX-8** : le ray tracing matériel doit fonctionner avec les capacités réellement disponibles de la RHI (inline seul, pas d'asynchrone, pas de construction indirecte) et déclarer ses repli.
- **EX-9** : la scène d'accélération doit se mettre à jour en différentiel (instances ajoutées, retirées, déplacées) sans reconstruire ce qui n'a pas changé, avec budget par frame sur les constructions et les mises à jour dynamiques.
- **EX-10** : les retours GPU vers CPU (demandes de pages, opérations) ne doivent jamais bloquer le thread de rendu ni le GPU ; leur latence doit être bornée et visible dans les métriques.
- **EX-11** : les structures de grande taille (atlas, caches) doivent signaler et gérer leur débordement sans rendu incorrect.
- **EX-12** : tous les réglages de qualité, de budget, de distance et de représentation doivent être lisibles et modifiables à chaud, sans recréation globale de l'état de rendu.
- **EX-13** : le système doit exposer ses états (pages, atlas, sondes, scène d'accélération, budgets, retards) comme données lisibles par un outil, sans interface graphique.
- **EX-14** : l'éclairage direct dans la surface cache doit pouvoir réutiliser les ombres de l'éclairage direct de la vue.
- **EX-15** : la mise à jour doit distinguer lumière statique et dynamique, et propager un changement de lumière globale en un nombre borné de frames avec un indicateur de progression.

### Questions

- **Q-1** : quelle représentation unique de la surface pour les rayons (cartes éclairées, champ de distance, triangles) ? Faut-il en garder plusieurs, et comment gérer leurs désaccords ?
- **Q-2** : la surface cache doit-elle rester un atlas de cartes ou une structure sans paramétrage (par exemple volumique) ? Quel coût en mémoire, en mise à jour, en précision ?
- **Q-3** : le chemin logiciel étant exigé (EX-7), quelle place donner au ray tracing matériel et à sa scène d'accélération sur la machine de référence, sachant que dans Unreal il n'existe qu'au niveau de shader le plus récent (M2 et macOS 15) ? Quel écart de qualité et de coût attend-on entre les deux chemins, et sur quelles configurations est-il actif ?
- **Q-4** : comment définir la convergence qui autorise l'arrêt des mises à jour (EX-1) et comment la détecter avec un coût de lecture nul ?
- **Q-5** : comment partager les ombres entre éclairage direct de la vue et éclairage de scène (EX-14) ?
- **Q-6** : que faire du retard de l'éclairage : le borner, l'afficher, le masquer ? Quel compromis entre bruit et latence ?
- **Q-7** : quelle partition pour les grands mondes (D12) : clipmaps relatifs à la caméra, cartes par cellule, ciel lointain ?
- **Q-8** : quelle part de l'éclairage stochastique (MegaLights) pour l'éclairage direct dans le moteur : prérequis du ray tracing matériel acceptable ?
- **Q-9** : comment traiter la géométrie virtualisée dans le ray tracing : maillage de repli, géométrie streamée ou rien ? Quel est le coût sur Metal sans opérations de cluster ?
- **Q-10** : quels budgets (temps GPU, mémoire, CPU) par fonctionnalité et comment les arbitrer entre elles quand la frame dépasse son temps ?
- **Q-11** : comment partager la scène d'accélération avec d'autres usages (ombres, occlusion, audio, physique) sans duplication ?
- **Q-12** : le format de stockage d'éclairage et son échelle d'exposition (EX-4) : lequel, avec quelle plage ?

## 15. Limites de cette spec

- **Lu en détail** : gestion de la scène et de la surface cache, éclairage de surface (priorité, direct, radiosity), rassemblage par sondes écran (placement, rayons, filtrage, temporel), cache de radiance, réflexions (paramètres et flux), volume de translucidité (paramètres), champ de distance global, génération hors ligne des cartes, scène de ray tracing, résidence et flux des géométries de ray tracing, modes de ray tracing de la géométrie virtualisée, capacités RHI et état Metal.
- **Survol seulement** : MegaLights et éclairage stochastique commun (entêtes, paramètres, commentaires d'échantillonnage). Les approches stochastiques « récentes » (réservoirs) ne sont décrites qu'en surface. `[à vérifier]` pour le détail de l'échantillonnage de lumières, des facteurs de pondération et du guidage par visibilité. **Décisif pour le design** : le rééchantillonnage par réservoirs, l'éclairage stochastique à nombreuses lumières et le débruitage des réflexions n'ont été lus qu'en survol, alors que le brief de P10 fait reposer la technique T-RND-9 dessus ; ces trois points doivent être lus à fond avant que le design P10 les prenne pour acquis.
- **Non relu en détail** : débruitage des réflexions (shaders), variante champ d'irradiance, variante réservoirs, effets de ray tracing hors Lumen (ombres, ciel, occlusion, décalques, translucidité), cas des cheveux et du terrain. `[à vérifier]` pour le détail exact du débruitage de réflexion.
- **Lumière indirecte sans Lumen** : le survol de ce qu'Unreal offre quand Lumen est éteint (lumière du ciel, capture temps réel du ciel, occlusion et reflets à l'écran, valeurs par défaut) est en section 4.12 de `ombres-ciel-et-image`. Il est peu profond : cartes de lumière, volumes d'irradiance cuits, captures de reflets et plans de réflexion n'ont pas été lus.
- **Metal** : sur Mac, le ray tracing est activé quand trois conditions sont réunies : le device Metal annonce la capacité de ray tracing (sans filtre par famille de GPU sur Mac ; la restriction aux familles récentes ne vaut que pour iOS), le niveau de shader maximal retenu au démarrage déclare le ray tracing, et l'option de désactivation en ligne de commande est absente. Le deuxième terme est décisif. Au niveau de shader ancien (SM5), les données de plateforme déclarent Lumen mais ni ray tracing, ni inline, ni géométrie virtualisée, ni opérations d'onde ; il n'y a donc pas de ray tracing, quelle que soit la capacité du device. Le niveau le plus récent (SM6) déclare ray tracing complet, inline, instances indirectes, géométrie virtualisée et atomiques 64 bits ; il n'est retenu que s'il est demandé (réglage de projet ou ligne de commande), sous macOS 15 au minimum et avec un GPU de la génération du M2 (famille Apple 8) ou plus récente. Conséquences dans Unreal : un M1 n'a pas de ray tracing (le démarrage retombe au niveau ancien, avec un message d'avertissement) ; sous macOS 14 ou moins, aucun Mac n'en a ; et ray tracing, géométrie virtualisée et ombres virtuelles partagent la même condition d'activation (niveau SM6, donc M2 et macOS 15). Le source lu ne dit rien d'une accélération matérielle dédiée du M2 pour les rayons : seul l'appel de capacité du device est lu [à vérifier]. Au niveau ancien, Lumen tourne aussi, mais en imposant un format d'éclairage plus large en mémoire. `[à vérifier]` : le coût réel de la construction sans asynchrone ni table persistante.
- **Chiffres** : toutes les valeurs numériques citées sont des valeurs par défaut lues dans le source, pas des mesures.
- **Dépend d'autres specs** : ombres virtuelles (réutilisation des ombres, EX-14), géométrie virtualisée (repli, flux, capture des cartes), renderer et éclairage direct (MegaLights, lumières), graphe de rendu (passes asynchrones, ressources transitoires), RHI (capacités de ray tracing, indirect, asynchrone), shaders et pipelines (permutations, compilation), pilotage et automatisation (surface de commande).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les actions sont décrites par ce qu'elles font ; les canaux sont ceux de UE.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou désactiver l'illumination globale, les réflexions, le rassemblage par sondes | réglage | console, volume de post-traitement, paramètres de projet | oui | l'activation « projet » est lue au démarrage |
| Choisir la méthode de rassemblage (sondes écran, champ d'irradiance, réservoirs) | réglage | console, scalabilité | oui | |
| Choisir lancer logiciel ou matériel, éclairage des impacts par cache ou à l'impact | réglage | console, volume | oui | bascule recrée l'état de rendu |
| Régler distances (scène, trace, champ lointain), qualité, vitesse de mise à jour | réglage | volume de post-traitement, console | oui | par volume ; pas de commande unique |
| Régler budgets de capture, d'éclairage direct, de radiosity, de sondes de cache | réglage | console | oui | |
| Régler taille d'atlas, compression, format d'éclairage | réglage | console | oui | déclenche la reconstruction de toutes les cartes |
| Geler la surface cache ou la frame de mise à jour | action | console | oui | usage de débogage |
| Réinitialiser la surface cache, la reconstruire périodiquement, tout recapturer chaque frame | action | console | oui | |
| Invalider la surface cache d'une primitive | action | code seulement (API de primitive) | non | pas de commande console |
| Forcer une mise à jour complète des pages, du cache de radiance, du champ global | action | console | oui | |
| Visualiser la scène Lumen, les cartes, les sondes, les traces, les tuiles, les pages, la radiosity | lecture | console, modes de visualisation (éditeur) | partiel | plusieurs modes viennent de la fenêtre d'éditeur |
| Statistiques d'éclairage de scène, de cache de radiance, de champ global (impression GPU) | lecture | console (impression à l'écran) | partiel | sortie dessinée à l'écran, pas de format machine |
| Avertissements à l'écran (atlas plein, données absentes) | événement | affichage à l'écran | non | pas de signal lisible par machine |
| Compteurs et profils de passes (GPU, mémoire) | lecture | outil de profilage, statistiques console | partiel | |
| Activer le ray tracing à l'exécution ; réglages de culling, d'instances, de matériaux | réglage | console, paramètres de projet | oui | l'activation « à la demande » doit être permise au démarrage |
| Réglages de budgets de construction de BLAS, de pool de géométries, de compaction | réglage | console | oui | |
| Statistiques de la scène d'accélération, de la SBT, de la géométrie (débogage ray tracing) | lecture | console, mode de visualisation de débogage | partiel | |
| Choix du mode de ray tracing de la géométrie virtualisée (repli, streamé, clusters) | réglage | console, réglages de maillage | oui | |
| Génération des cartes et des champs de distance des maillages | action | éditeur, cuisson, paramètres de projet | partiel | exige l'éditeur ou la cuisson ; reconstruction asynchrone |
| Choix de MegaLights par projet, par volume, par lumière | réglage | console, volume, composant de lumière | oui | par lumière nécessite le composant |
| Réglages de MegaLights (échantillons, filtrage, méthode d'ombre) | réglage | console | oui | |
| Réinitialiser les historiques temporels (Lumen, MegaLights) | action | console | oui | débogage |
| Fixer l'indice d'état de frame pour reproduire du bruit | réglage | console | oui | |

Trous à ne pas reproduire : l'invalidation par primitive n'existe que dans le code ; les avertissements et les statistiques ne s'affichent qu'à l'écran, sans sortie structurée ; la génération des cartes et des champs de distance dépend de l'éditeur ou de la cuisson ; certains modes de visualisation passent par la fenêtre d'éditeur.
