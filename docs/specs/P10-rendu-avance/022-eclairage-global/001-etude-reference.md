# Spec — Illumination globale temps réel (l'éclairage global de l'app de référence) et ray tracing matériel

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16, complétée le 2026-12-05 |
| **Modules de l'app de référence parcourus** | Renderer, RenderCore, Engine, RHI, MetalRHI, MeshUtilities |
| **Design associé** | `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec couvre :

- l'illumination globale diffuse et les réflexions temps réel de l'éclairage global de l'app de référence : représentation de la scène (cache de surface, champs de distance par mesh, champ de distance global), rassemblage final, cache de radiance en espace monde, réflexions, translucidité, ciel et émissifs ;
- la variante de l'éclairage global de l'app de référence par ray tracing matériel (éclairage des impacts par le cache de surface ou évalué au point d'impact) ;
- l'infrastructure de ray tracing matériel dont elle dépend : structures d'accélération, instances, budgets, maillages de repli de la géométrie virtualisée, état sur Metal ;
- L'éclairage à très grand nombre de lumières de l'app de référence, l'éclairage direct stochastique pour très grand nombre de lumières (4.4), le rassemblage par réservoirs (4.5) et le débruitage des reflets (4.6).

Elle laisse à d'autres specs : les ombres virtuelles (`ombres-virtuelles`), la géométrie virtualisée la géométrie virtualisée de l'app de référence elle-même (`geometrie-virtualisee`), l'éclairage direct clusterisé (`renderer-shading-et-eclairage`), le graphe de rendu (`render-graph`) et la RHI (`rhi`). Elle renvoie à ces specs quand le comportement de l'éclairage global de l'app de référence s'y appuie sans le redéfinir.

## 2. Rôle du système

L'éclairage global de l'app de référence fournit un éclairage indirect diffuse et des réflexions spéculaires dynamiques, sans pré-calcul, pour des scènes dont la géométrie, les lumières et le ciel changent. Le système :

- maintient une représentation simplifiée et persistante de la scène (cartes de surface éclairées, champs de distance) interrogeable par rayons ;
- capture les matériaux des surfaces dans un atlas, puis les éclaire en continu (lumière directe, rebonds) par petites fractions à chaque frame ;
- lance, pour chaque pixel, des rayons indirects mutualisés par des sondes en espace écran et par un cache de radiance monde ;
- fournit un éclairage diffuse débruité, une occlusion ambiante et des réflexions rugueuses à brillantes ;
- sert aussi les surfaces translucides (volume de lumière et réflexions) ;
- peut remplacer le lancer de rayons logiciel par du ray tracing matériel, au prix d'une scène d'accélération maintenue à chaque frame ;
- expose des budgets et des vitesses de mise à jour pour arbitrer qualité, retard de l'éclairage et coût.

Le moteur dépend de lui pour l'éclairage ambiant de tout le contenu opaque, pour les réflexions, pour la lumière indirecte dans les volumes (brouillard, translucidité) et, via l'infrastructure de ray tracing, pour d'autres effets (ombres stochastiques, l'éclairage à très grand nombre de lumières de l'app de référence).

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| L'éclairage global de l'app de référence | système d'illumination globale et de réflexions temps réel | contient plusieurs sous-systèmes ci-dessous |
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
| ReSTIR Gather | variante expérimentale par réservoirs, Direct3D 12 seulement | décrite en 4.5 |
| Translucency Volume | volume froxel de lumière indirecte pour les surfaces translucides | |
| Far Field | représentation lointaine en ray tracing matériel, au-delà de la scène proche | désactivée par défaut |
| BLAS / TLAS | structure d'accélération de géométrie / de scène | |
| La géométrie virtualisée de l'app de référence (repli) | maillage de repli simplifié utilisé pour le ray tracing | mode par défaut ; autres modes : géométrie streamée, clusters |
| L'éclairage à très grand nombre de lumières de l'app de référence | éclairage direct stochastique pour très grand nombre de lumières | expérimental, exige le ray tracing matériel |

## 4. Flux de bout en bout

### 4.1 Une frame avec l'éclairage global de l'app de référence par défaut (rassemblage par sondes écran, lancer logiciel)

1. **Début de frame, tâches parallèles à la visibilité.** Sur des threads de tâches, le système met à jour la scène de l'éclairage global de l'app de référence : ajouts et retraits de groupes de primitives et de cartes (paquets de 128), lecture du retour d'usage envoyé par le GPU lors de frames précédentes (jusqu'à 4 lectures en vol, donc plusieurs frames de retard), décision des pages à capturer sous budget. Une autre tâche rassemble les lumières utiles à la surface cache.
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

### 4.4 Éclairage direct stochastique à nombreuses lumières (l'éclairage à très grand nombre de lumières de l'app de référence)

Lu à fond le 2026-12-05. Ce n'est pas du rééchantillonnage entre pixels : c'est un échantillonnage de lumières par pixel, suivi d'un seul rayon d'ombre par échantillon, puis d'un débruitage. Il remplace l'éclairage direct clusterisé pour les lumières qui s'y inscrivent ; il exige du ray tracing matériel (le lancer logiciel existe mais est éteint par défaut), il est éteint par défaut au niveau du projet, et les lumières directionnelles n'y sont pas admises par défaut.

Chaîne par vue, dans l'ordre :

1. **Classification en tuiles de 8 sur 8 pixels** : chaque tuile reçoit un type selon la complexité de ses matériaux (simple, un seul brin, complexe, spécial) et la présence de lumières rectangulaires, avec ou sans texture. Chaque type a sa propre variante de shader : c'est la source de nombreuses permutations (voir MEG-F5). Les tuiles vides sont ignorées ou seulement effacées.
2. **Sous-échantillonnage** : par défaut un pixel sur quatre (moitié de la résolution dans chaque sens), avec quatre échantillons de lumière par pixel sous-échantillonné ; un, deux ou quatre sont admis. Les profondeurs et normales sous-échantillonnées sont écrites pour la suite.
3. **Génération des échantillons** : un thread par pixel sous-échantillonné parcourt **toutes les lumières de sa cellule de la grille de lumières** (plafonnée à un nombre maximal par cellule), après un écrémage rapide par estimation de puissance (une lumière dont l'énergie estimée au pixel, d'après sa puissance et son atténuation, est sous un seuil est écartée avant tout calcul ; le seuil dérive d'un poids minimal de 0,001 et d'une couleur de base moyenne supposée de 0,18, mais la formule exacte du seuil n'a pas été lue `[à vérifier]`). Pour chaque lumière restante, il évalue l'éclairage réel qu'elle donnerait au pixel (le vrai modèle d'ombrage, sans ombre) ; le **poids cible** est le logarithme en base deux de (luminance éclairée, pré-exposée, plus un), adouci près du seuil : la compression logarithmique évite qu'une lumière très forte mais cachée accapare tous les échantillons. Un parcours en un seul passage sur la liste (échantillonnage par réservoir pondéré en flux, un réservoir par échantillon demandé) choisit les lumières ; la graine vient d'un bruit bleu, stratifiée entre les échantillons d'un même pixel. Le poids final d'un échantillon est la somme des poids divisée par le poids de la lumière choisie, c'est-à-dire l'inverse de sa probabilité. Il n'y a pas de réutilisation entre pixels ni entre images à ce stade.
4. **Guidage par l'historique de visibilité** : à chaque image, des empreintes par tuile de 8 sur 8 pixels retiennent quelles lumières ont été vues (128 bits) ou ont été trouvées cachées (64 bits), chaque lumière marquant deux bits choisis par une fonction de hachage ; l'empreinte est lue à la position reprojetée, avec un décalage aléatoire de quelques pixels qui imite un filtrage bilinéaire. Une lumière qui était cachée à l'image précédente voit son poids multiplié par un facteur (0,1 par défaut, 0,4 quand l'historique manque) : elle reçoit moins de rayons dans les zones où une lumière forte est bloquée par un mur. Garde-fou : une lumière jugée cachée est tout de même considérée visible si son éclairage estimé de l'image précédente passait sous le seuil, pour ne pas confondre « trop faible pour être tirée » et « bloquée ». Un rapport de puissance entre l'image précédente et l'image courante de chaque lumière sert à ce garde-fou.
5. **Lumières directionnelles** (quand elles sont admises) : leur poids est borné par une fraction (0,5) du poids déjà accumulé, avec un plancher, pour qu'elles ne mangent pas tout le budget.
6. **Fusion de rayons** : si deux échantillons consécutifs d'un pixel choisissent la même lumière, un seul rayon est tiré, et le second échantillon est compté comme fusionné dans le premier à la résolution ; sauf pour les lumières de surface en pénombre et la transmission.
7. **Lancer des rayons d'ombre** : les échantillons sont compactés par vague et par groupe (taille de groupe réglable entre 8 et 32) pour la cohérence ; pour une lumière de surface, un point aléatoire de la lumière est tiré par un bruit bleu. Ordre des étages : un lancer HZB en espace écran (pleine résolution par défaut) ; ce qui n'est pas résolu repart en espace monde par le ray tracing matériel, du point où le rayon écran s'est arrêté (un petit recul évite la faille) ; un second lancer pour le champ lointain ; enfin un lancer linéaire en espace écran pour les ombres très lointaines là où aucune représentation monde n'existe. Les rayons ne cherchent qu'un blocage (premier impact accepté, pas de distance d'impact), sauf pour estimer la transmission. Les matériaux à transparence découpée se règlent en trois modes (ignorés par défaut, évalués dans le même passage, ou évalués dans un passage séparé). Option : une lumière peut demander les ombres virtuelles au lieu des rayons, avec un coût par lumière.
8. **Résolution** : pour chaque pixel, les échantillons visibles sont regroupés par lumière ; le poids est plafonné (20, ou 5 si la lumière était guidée comme cachée) pour borner les lucioles ; l'éclairage est calculé avec le vrai modèle d'ombrage, divisé par le nombre d'échantillons, multiplié par la pré-exposition. Il est **démodulé** (divisé par un facteur diffus et spéculaire propre au matériau) pour que le débruitage travaille sur de l'éclairage pur et non sur la texture. En sortie, une **confiance d'ombrage** (somme des inverses de poids) dit à quel point l'estimation est sûre ; elle limite la longueur d'historique permise.
9. **Débruitage** (voir 4.4.1) puis écriture dans la couleur de la scène.

Passes annexes : l'éclairage direct des volumes (brouillard volumétrique, volume de translucidité) suit la même méthode sur une grille de voxels (échantillons par voxel, historique, filtres) ; une variante dédiée à la couche translucide avant ; une variante pour les cheveux (échantillons par pixel propres, sous-pixel) ; un mode de référence qui boucle plusieurs passes complètes avec une séquence de nombres aléatoires plutôt que du bruit bleu, pour produire une image de comparaison ; plusieurs passes peuvent tourner en calcul asynchrone (volume, génération d'échantillons) quand le matériel l'admet.

#### 4.4.1 Débruitage de l'éclairage à très grand nombre de lumières de l'app de référence

Sorties de la résolution : éclairage diffus, éclairage spéculaire, confiance. Le **temporel** reprojette l'historique (filtre bicubique quand l'empreinte de lecture est entièrement valide, sinon moyenne des quatre voisins pondérée par leur validité), corrige la pré-exposition, travaille en luminance et chrominance, borne l'historique par le voisinage courant (moyenne et écart-type), avec un adoucissement : plus l'historique est loin du voisinage, plus sa confiance baisse et plus la fenêtre d'accumulation raccourcit. La longueur d'accumulation maximale est de 12 images, ramenée à 4 au minimum sur un échec d'historique, et plafonnée par la confiance d'ombrage. Les deux premiers moments de la luminance (moyenne et moyenne des carrés) sont conservés par pixel pour estimer la variance sans surcoût. Une quantification stochastique est appliquée avant écriture, car on mélange lentement l'historique à travers un format à faible précision. Le **spatial** n'agit que là où le bruit le justifie : en désocclusion (moins de deux images accumulées), la variance est estimée spatialement sur un voisinage de 5 sur 5 avec le noyau élargi ; sinon il ne filtre que si l'historique est assez long (au moins huit images) ou si l'écart-type spatial de la confiance de l'historique dépasse un seuil. Il ne filtre que si l'écart-type normalisé dépasse 0,2 (désocclusion) ou 0,5 ; le noyau a un rayon de 8 pixels et 4 échantillons, pondérés par la profondeur et la normale. Le commentaire du code précise que l'anticrénelage temporel de l'image nettoie le reste sans flou supplémentaire. Le filtre spatial est la dernière passe à écrire dans la couleur de la scène ; il gère aussi le damier de la diffusion sous la surface.

### 4.5 Rassemblage par rééchantillonnage de réservoirs (variante expérimentale du rassemblage indirect)

Lu à fond le 2026-12-05. C'est le seul endroit du code lu où un vrai rééchantillonnage d'importance entre pixels et entre images existe (la technique publiée sous le nom de rééchantillonnage spatio-temporel de réservoirs pour l'éclairage global). Il remplace le rassemblage par sondes écran 4.1 ; il n'est retenu que si la méthode de rassemblage final est choisie par réglage (valeur dédiée), si le ray tracing matériel est actif **et** si la plateforme le porte : le code ne l'autorise que sous Direct3D 12 au niveau de shader 6, avec la mention explicite « prototype » ; sur Metal, Vulkan et les autres, il n'existe pas.

Un **réservoir** garde un échantillon (direction du rayon, rayonnement renvoyé, distance et normale de l'impact, densité de probabilité d'origine), la somme des poids qui l'ont traversé, le nombre d'échantillons vus et le poids final de l'estimateur. Deux opérations : mise à jour (un nouvel échantillon remplace l'ancien avec la probabilité poids/somme) et fusion (un réservoir voisin est inséré comme un échantillon de poids égal à sa densité cible, son poids final et son nombre d'échantillons).

Chaîne, tout à résolution divisée par deux (réglable) :

1. **Échantillonnage initial** : un rayon par pixel de la grille réduite, direction tirée uniformément sur l'hémisphère par bruit bleu, tracé en ray tracing matériel ; la lumière à l'impact vient du cache de surface ou, en option, d'un éclairage évalué à l'impact. Le ciel s'ajoute en cas d'échappée. L'intensité du rayon est bornée (100 par défaut, pré-exposition comprise) pour couper les lucioles. **La densité cible est la luminance du rayonnement renvoyé** : on réécrit donc le réservoir pour favoriser les directions qui rapportent de la lumière. Le réservoir porte un échantillon de poids cible sur densité d'origine.
2. **Réutilisation temporelle** (activée) : le pixel est reprojeté dans l'historique et neuf candidats sont examinés (le centre et ses huit voisins, ordre décalé par bruit) ; est accepté le premier dont la profondeur (écart relatif 0,01) et la normale (angle 25 degrés) concordent, et le réservoir historique est fusionné avec son nombre d'échantillons plafonné à 20. Le jacobien de changement de domaine est désactivé dans cette passe, avec un commentaire disant qu'il cause des lucioles. Une **validation** optionnelle (éteinte) retrace les rayons d'historique toutes les N images pour détecter un changement de lumière ou de géométrie ; sans elle, le réservoir temporel traîne derrière les changements.
3. **Réutilisation spatiale** (activée) : deux passes de quatre échantillons voisins, sur un rayon de 5 % de l'écran, en spirale d'angle d'or décalée par le bruit et par la passe. Un voisin est écarté si profondeur ou normale ne concordent pas. Le **jacobien** (rapport des angles et des carrés des distances entre le point de réception d'origine et le nouveau) corrige le changement de point de vue ; il est rejeté s'il sort de l'intervalle un dixième à dix. **Visibilité** : si, et seulement si l'échange d'échantillon va réellement avoir lieu (un test de simulation sur la graine), un court rayon en espace écran (20 % de l'écran) vérifie que le point d'impact du voisin est visible depuis le pixel ; cela évite le coût de la vérification pour la grande majorité des candidats.
4. **Intégration et suréchantillonnage** : à pleine résolution, l'éclairage diffus et l'éclairage spéculaire rugueux sont reconstruits à partir des réservoirs voisins de la grille réduite (motif en spirale de 16 échantillons, ou bilinéaire décalé accepté seulement dans le même plan), avec estimation de la variance ; puis un accumulateur temporel (10 images, seuil de distance 0,005) et un **filtre bilatéral** (rayon 0,2 % de la vue, 8 échantillons, flou renforcé là où la variance dépasse 0,5, pondérations de profondeur et de normale). Une **occlusion ambiante à courte portée** en pleine résolution rend les ombres de contact que le filtrage spatial emporte.

Observations : le coût est dominé par le rayon initial (un par pixel réduit) ; le rééchantillonnage est de l'arithmétique par pixel sans lancer, hormis le court test écran ; la mémoire est de cinq textures à résolution réduite par vue, plus l'historique en double. La réutilisation temporelle est le seul mécanisme qui accumule des échantillons au fil du temps ; il y a donc deux étages d'accumulation superposés (réservoirs puis historique d'éclairage), qui ensemble retardent la propagation d'un changement (LUM-F14). Aucune chaîne de rebond n'existe : un seul rebond, ce qui vient ensuite vient du cache de surface éclairé.

### 4.6 Débruitage des réflexions

Lu à fond le 2026-12-05. Les réflexions de la voie par défaut sont tracées à une résolution propre (pleine par défaut, réglable avec damier) pour les surfaces sous un seuil de rugosité ; au-dessus, la lumière vient du cache de radiance. Chaque pixel tracé reçoit **un rayon** dont la direction est un échantillon du **lobe visible** du matériau (distribution de normales visibles de la loi de microfacettes), avec un biais de 0,1 qui resserre les directions vers le centre du lobe ; bruit bleu. Aucun réservoir n'est utilisé : la réutilisation est faite par reconstruction.

1. **Reconstruction spatiale (résolution)** : si les rayons sont plus rares que les pixels, ou si la surface est rugueuse, chaque pixel rassemble les rayons de son voisinage. Cinq échantillons (séquence à faible discrépance, rotation par pixel) sont tirés dans un disque d'un rayon de 8 pixels, mis à l'échelle de la rugosité (pas de reconstruction sur un miroir, noyau minimal sous 0,05) et, pour un matériau anisotrope, étiré et tourné selon les axes projetés. Chaque rayon voisin est **repondéré pour le pixel courant** : on recalcule la direction du pixel vers le point d'impact du voisin (distance d'impact bornée à celle du pixel central, pour ne pas biaiser vers les arrière-plans), puis le poids vaut la distribution de normales évaluée pour cette direction, divisée par la densité de probabilité du rayon d'origine. C'est la même idée que l'importance resampling, sans stockage de réservoir ni jacobien. Le pixel central est toujours pris, avec un poids minimal. Si aucun voisin ne convient, la moyenne des voisins est utilisée. Le calcul se fait dans un espace de débruitage tonemappé (plage 10) pour que les lucioles pèsent peu. Un pixel dont la surface a un autre matériau (autre couche d'un matériau multicouche) n'est pas pris. L'intensité d'un rayon est bornée (40).
2. **Temporel** : deux historiques candidats sont reprojetés : celui de la **surface** (via la vitesse du pixel) et, pour les lobes étroits seulement (le facteur de direction dominante dépasse 0,5), celui du **point reflété** (on reprojette la position du point d'impact comme si le miroir en était l'objet), car sur une surface brillante l'image reflétée suit la direction du rayon, pas le mouvement de la surface. L'historique de surface est rejeté par un test de distance de profondeur de 3 % (seuil modulé par du bruit, élargi sous incidence rasante pour compenser le décalage de sous-pixel de l'anticrénelage temporel), quatre voisins pondérés ; la voie par le reflet n'applique pas ce test (un test de profondeur y existe mais est désactivé, noté « n'a pas réduit les fuites »). L'accumulation va jusqu'à 12 images, **réduite à deux sur un miroir plein écran** (on laisse l'anticrénelage temporel nettoyer), pince de voisinage en luminance et chrominance, moments de luminance conservés pour la variance.
3. **Filtre bilatéral** (final) : quatre échantillons, rayon 8 pixels, poids de profondeur 10 000, plus de filtrage pendant les deux premières images après une désocclusion, avec des seuils d'écart-type relatif.

Réflexions tracées par ray tracing matériel : le lancer matériel est actif par défaut quand disponible ; l'éclairage à l'impact vient par défaut du cache de surface (l'éclairage évalué à l'impact est une option éteinte) ; les matériaux de l'impact sont classés en seaux pour limiter la divergence ; un second lancer de champ lointain est actif.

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
| sortie | scène d'accélération (TLAS) et SBT | L'éclairage à très grand nombre de lumières de l'app de référence, autres effets de ray tracing | chaque frame | |
| entrée | capacités RHI (inline, shaders RT, indirect, async, compaction) | RHI | init | conditionne les chemins |

Contrat attendu des autres systèmes : une scène qui peut ajouter ou retirer des primitives sans hitch, un graphe de rendu qui permet des passes asynchrones sur la file de calcul, des capacités RHI déclarées, et des données hors ligne (cartes, champs de distance).

## 6. Modèle d'exécution

**Threads.**
- La mise à jour de la scène de l'éclairage global de l'app de référence est une tâche parallèle (paquets de 128 primitives ou cartes), lancée tôt et attendue plus tard par le thread de rendu. La collecte des lumières est une autre tâche.
- Le thread de rendu construit le graphe, lit les retours GPU (verrouillage de tampons de lecture), alloue les pages, remplit le tableau des cartes.
- Le calcul asynchrone sert à l'éclairage de scène, au rassemblage, parfois aux réflexions. Avec le ray tracing matériel, il n'est permis que si la RHI sait lancer des rayons en asynchrone ou si les passes sont inline.
- La construction de la scène d'accélération sur le CPU : collecte parallèle des primitives, groupage d'instances, tâches de liaison de matériaux ; le TLAS lui-même se construit sur le GPU.

**Propriété.**
- La table de pages, l'allocateur, les groupes de primitives vivent côté CPU, propriété du thread de rendu et des tâches de mise à jour qui se terminent avant leur usage.
- Les atlas, les sondes, les historiques sont des ressources GPU persistantes, par vue.

**Ordre dans la frame.** collecte et mise à jour de la scène de l'éclairage global de l'app de référence, mise à jour du champ global, capture de cartes, éclairage de la surface cache, mise à jour du cache de radiance, passe de géométrie, rassemblage (placement, rayons, traçage, filtrage, intégration, temporel), réflexions, translucidité, composition. La scène d'accélération est prête avant tout passage qui l'utilise ; avec le rassemblage asynchrone, le système attend sa construction avant de lancer le travail.

**Parallélisme.** Les passes d'éclairage de scène et le rassemblage peuvent se recouvrir avec le graphique si la RHI le permet. Les captures de cartes, les lectures de retour GPU et la scène d'accélération introduisent des attentes entre files.

**Limites de vues.** Le nombre de vues pour lesquelles l'éclairage global de l'app de référence travaille est borné ; les vues secondaires (reflets planaires, captures de réflexion) ne mettent pas à jour la scène de l'éclairage global de l'app de référence.

## 7. Mémoire

- **Atlas de surface cache** : 4096 par 4096 texels par défaut (échelonnable, borné à 8192), pages de 128 par 128 ; sous-allocation par tailles puissances de deux (jusqu'à 64 tailles de bacs). Couches : profondeur 16 bits, albédo compressé en blocs, normale compressée, émissif compressé en blocs ; éclairage direct, indirect (en résolution réduite), et final dans un format 11-11-10 bits flottants par défaut. Atlas de capture temporaire séparé, atlas de facteurs de sous-échantillonnage d'ombre.
- **Grandes structures persistantes** : tableau des cartes, des pages, des groupes de primitives (copiés par vue ; une scène par origine de vue, partagée pour les captures cubiques).
- **Allocations par frame** : tampons d'indices de pages, histogramme, tampons de sondes écran (atlas de directions : nombre de sondes fois 64 rayons), atlas de trace, tampons d'index de rayons, masques d'ombre, traces d'ombre ; toutes allouées via le graphe de rendu (ressources transitoires).
- **Cache de radiance** : 4 clipmaps, grille de 48 cubes, sonde de 32 par 32 directions, atlas de 128 par 128 sondes ; un second cache pour la translucidité (grille de 24, sonde de 8). Un dépassement de l'atlas de sondes donne un rendu incorrect (documenté).
- **Champ de distance global** : atlas de pages creux, 4 clipmaps, résolution de 252 par clipmap avec l'éclairage global de l'app de référence, plus un cache « surtout statique » séparé (coût mémoire additionnel indiqué par la documentation de la variable).
- **Champs par mesh** : atlas de briques de 8 cubes, profondeur plafonnée, plus indirection ; densité par défaut 0,2 voxel par unité, résolution maximale par asset 256.
- **Ray tracing** : BLAS de chaque géométrie (compactés après construction, taille estimée à la moitié avant compaction), pool de géométries résidentes de 400 Mo, tampon d'instances, tampon de description par vue, tampon de travail de construction (arrondi à un multiple pour éviter les pics), tampons de sommets partagés pour les géométries dynamiques (4 Mo par tas, collectés après 30 cycles), SBT persistante.
- **Indirections** : le chemin chaud d'un impact lit successivement l'index de la carte du mesh, la table de pages (virtuelle vers physique), puis l'atlas final : trois indirections par rayon et par échantillon, plus la grille d'objets du champ global (jusqu'à 4 objets par cellule).
- **Historiques** : un jeu par vue pour le rassemblage, les réflexions, la translucidité et l'éclairage à très grand nombre de lumières de l'app de référence.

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

- **CL-1 Fuites de lumière.** Murs fins, planchers, objets dont les cartes ne couvrent pas la surface. L'éclairage global de l'app de référence réduit les fuites avec : surface des champs de distance gonflée, pondération par plan des sondes de radiosity, test d'occlusion de sondes, décalage des points d'impact. Aucune garantie : les biais sont nombreux et se compensent.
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
- **CL-13 Changement de pré-exposition, de format ou de taille d'atlas.** Reconstruction totale de la scène de l'éclairage global de l'app de référence, avec hitch.
- **CL-14 Variante l'éclairage à très grand nombre de lumières de l'app de référence.** Pas de lumières directionnelles par défaut ; la fonctionnalité exige le ray tracing matériel (le lancer logiciel n'y est qu'une option désactivée par défaut) ; une lumière peut choisir les ombres virtuelles à la place, avec un coût par lumière significatif.

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Mise à jour de la scène de l'éclairage global de l'app de référence (ajouts, retraits, requêtes de pages) | thread + travail CPU | chaque frame, même scène immobile pour le parcours de requêtes | nombre de primitives et de cartes ; paquets de 128 |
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
| Éclairage direct stochastique : classification de tuiles, génération d'échantillons (boucle sur toutes les lumières de la cellule), lancer, résolution, deux filtres | GPU | chaque frame, même scène immobile | résolution divisée par quatre par défaut, 4 échantillons par pixel sous-échantillonné ; la boucle de génération est proportionnelle au nombre de lumières de la cellule, non constante : le coût « quasi indépendant du nombre de lumières » ne vaut que pour le lancer, pas pour l'écrémage |
| Rassemblage par réservoirs : un rayon par pixel à demi-résolution, une passe temporelle, deux passes spatiales de quatre voisins, suréchantillonnage de 16 échantillons, filtre temporel puis bilatéral de 8 échantillons, occlusion courte portée | GPU | chaque frame, Direct3D 12 seulement | résolution d'écran (un quart des pixels pour le rayon, tous les pixels pour la suite) |
| Réflexions : un rayon par pixel à pleine résolution par défaut, reconstruction de 5 voisins, deux historiques, filtre bilatéral de 4 échantillons | GPU | chaque frame | résolution, proportion de pixels sous le seuil de rugosité |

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
| `LUM-F9` | Contraintes Metal : peu de capacités RT | le backend Metal ne déclare ni construction asynchrone des structures, ni table de liaison persistante, ni construction indirecte de la structure de haut niveau (capacité distincte des données d'instances indirectes, qui sont déclarées au niveau de shader récent et utilisées par Metal), ni opérations de cluster ; le ray tracing passe par un convertisseur de shaders. Constat de lecture : aucune de ces capacités n'est posée par le backend Metal ; pour la construction indirecte de la structure de haut niveau, aucun backend lu ne la pose [à vérifier ailleurs que sur Metal] | le ray tracing matériel y est plus coûteux qu'ailleurs ; l'asynchrone de l'éclairage global de l'app de référence ne s'applique qu'en inline | hors liste | moyenne |
| `LUM-F10` | Débordements non gérés | l'atlas de sondes de radiance déborde en rendu incorrect (documenté dans la variable) ; l'atlas de cartes sursouscrit dégrade sans recours | artefacts visibles sans recouvrement automatique | hors liste | moyenne |
| `LUM-F11` | Dépendance à la reconfiguration complète du rendu | activer ou désactiver le ray tracing matériel, le champ lointain, les captures recrée l'état de rendu de tous les composants | hitch massif ; empêche un basculement à chaud fluide | D16 | moyenne |
| `LUM-F12` | Monde ouvert limité | clipmaps du champ global et cartes bornés par une distance de scène ; plusieurs échelles sans lien ; chemin lointain réservé au ray tracing matériel | éclairage absent au loin ; pas de partition du monde | D12 | moyenne |
| `LUM-F13` | Éclairage direct de la surface cache recalculé séparément | l'éclairage de scène lance ses propres traces d'ombre (champs de distance ou matériel) au lieu de réutiliser les ombres de l'éclairage direct de la vue ; sélection limitée à 8 lumières par tuile | double coût d'ombres, divergences entre ombre directe et ombre vue dans le GI | hors liste | moyenne |
| `LUM-F14` | Retard d'éclairage non borné de façon lisible | plusieurs étages d'accumulation temporelle indépendants (surface cache, radiosity, rassemblage, réflexions), chacun avec ses fenêtres | durée de propagation d'un changement difficile à prédire ; fantômes sur objets mobiles | hors liste | moyenne |
| `LUM-F15` | Surface de réglage énorme | plusieurs centaines de variables, plusieurs lues seulement au démarrage ou provoquant une reconfiguration ; états dispersés entre console, projet, volume de post-traitement | pilotage difficile, comportements non reproductibles d'un projet à l'autre | hors liste | basse |
| `MEG-F1` | Éclairage direct stochastique : coût de fond constant sur scène immobile | tuiles, échantillons, lancers, filtres tournent à chaque frame ; l'historique ne sert qu'à lisser, jamais à sauter une passe quand ni caméra, ni lumière, ni géométrie ne bougent | coût GPU de la chaîne complète sans changement visible | D16 | haute |
| `MEG-F2` | Une boucle sur toutes les lumières de la cellule par pixel et par image | le poids cible exige d'évaluer l'éclairage réel de chaque lumière candidate pour chaque pixel ; le plafond par cellule coupe sans prévenir au-delà ; seul l'écrémage par estimation de puissance en réduit le coût | coût qui croît avec la densité de lumières superposées ; des lumières disparaissent sans signal quand la cellule déborde | D7, D4 | haute |
| `MEG-F3` | Pas de réutilisation d'échantillons entre pixels ni entre images pour le choix des lumières | chaque pixel retire ses lumières indépendamment, par du bruit bleu ; seul l'historique de visibilité (empreintes par tuile) oriente le tirage | bruit élevé dans les pénombres et pour les lumières lointaines ; le débruitage porte tout le poids de la qualité | hors liste | moyenne |
| `MEG-F4` | Débruitage fortement dépendant de la confiance et de la désocclusion | nombre d'images accumulées, moments, seuils d'écart-type (0,2, 0,5, 0,15), pince de voisinage, quantification stochastique : de nombreux réglages interdépendants ; le commentaire du code compte sur l'anticrénelage temporel pour finir le travail | traînées et lucioles résiduelles ; qualité qui dépend du réglage de l'étage suivant | hors liste | moyenne |
| `MEG-F5` | Permutations par type de tuile et par entrée | tuiles simples, un seul brin, complexes, spéciales, avec lumières rectangulaires, avec lumières rectangulaires texturées, pour la surface, les cheveux, la couche translucide avant, les volumes | explosion de variantes de shaders de calcul | D6 | moyenne |
| `MEG-F6` | Exige du ray tracing matériel ; hors lui, rien | le lancer logiciel est éteint par défaut ; sans scène de ray tracing, pas d'ombre autre que les ombres virtuelles par lumière | inutilisable sur un GPU sans unité de rayons ; coût par lumière pour les ombres virtuelles | hors liste | moyenne |
| `RES-F1` | Rassemblage par réservoirs : prototype limité à une seule plateforme | n'existe que sous Direct3D 12 au niveau de shader 6, marqué prototype ; deux chemins de rassemblage supplémentaires à maintenir | résultat indisponible ailleurs, sans équivalent sur Metal ou Vulkan | hors liste | moyenne |
| `RES-F2` | Rassemblage par réservoirs : jacobien désactivé dans la réutilisation temporelle | commentaire du code : cause des lucioles ; le jacobien n'est corrigé que dans la réutilisation spatiale, borné entre un dixième et dix | biais de l'estimateur (non corrigé du changement de point de vue entre deux images) | hors liste | moyenne |
| `RES-F3` | Rassemblage par réservoirs : réservoir temporel sans validation par défaut | la validation par retrace d'une image sur N est éteinte | l'éclairage d'un réservoir traîne derrière un changement de lumière ou de géométrie ; le nombre d'échantillons plafonné à 20 borne la traîne mais ne la supprime pas | D16 (cadence), hors liste | moyenne |
| `RES-F4` | Rassemblage par réservoirs : un seul rebond tracé, un seul rayon par pixel réduit | la lumière du second rebond vient du cache de surface ; la cible d'importance est la luminance du rayonnement, pas le produit avec le matériau | zones sombres des pièces fermées ; variance haute avec un seul échantillon initial | hors liste | basse |
| `REF-F1` | Réflexions : tuiles de rugosité, plusieurs historiques | chemin par cache de radiance au-dessus d'un seuil de rugosité, deux historiques (surface et point reflété) sous un seuil ; jusqu'à 12 images d'historique (2 sur miroir) | raccord visible à la transition entre les deux chemins (la transition est étalée sur un intervalle de rugosité) ; fantôme possible sur les lobes étroits en mouvement | hors liste | basse |
| `REF-F2` | Réflexions : réutilisation spatiale sans test de visibilité | la reconstruction reprend les rayons voisins sans vérifier que le point d'impact du voisin est vu du pixel ; seule la distance est bornée | fuites de reflets aux bords d'objets ; compensées par un noyau étroit à faible rugosité | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Lecture de l'image précédente pour les impacts d'écran.** Pratique à bas coût mais source de traînées et de rétroactions ; contrainte historique d'un rendu qui ne dispose pas encore de l'éclairage de la frame courante.
- **Éclairage mis en cache avec pré-exposition fixe.** Garde le format flottant court (11-11-10 bits) dans sa plage ; avertissement à l'écran quand l'exposition sort de la plage ; contrainte de format plutôt que choix de qualité.
- **Mode de ray tracing de la géométrie virtualisée par maillage de repli.** Génération d'un maillage différent de ce qui est rasterisé, source de désaccords (CL-11) ; contrainte historique, car le ray tracing exige des triangles et que la géométrie virtualisée n'en expose pas.
- **Biais multiples et variables de réglage par fonctionnalité.** Résultat d'un empilement de représentations (LUM-F5) ; à éviter en réduisant le nombre de représentations.
- **Activation par plusieurs niveaux de configuration** (projet, volume, console, périphérique) dont certains exigent un redémarrage ou une recréation globale (LUM-F11, LUM-F15).
- **Pipeline expérimental activé par drapeau** (rassemblage par réservoirs, éclairage stochastique de la surface cache, pilotage GPU de la scène) : plusieurs chemins parallèles non maintenus au même niveau.
- **Mélange de trois chemins de lancer** (logiciel par mesh, logiciel global, matériel) avec des résultats légèrement différents : un moteur neuf n'a pas à porter les trois.
- **Évaluer le vrai modèle d'ombrage de chaque lumière candidate pour chaque pixel** pour déterminer le poids d'échantillonnage (4.4) : le coût croît avec la densité de lumières superposées ; un moteur neuf cherche une estimation moins chère ou une structure d'arbre de lumières.
- **Laisser le jacobien désactivé dans la réutilisation temporelle** parce qu'il cause des lucioles (4.5) : on corrige le biais ou on le mesure ; on ne le tait pas.
- **Plafonner silencieusement le nombre de lumières par cellule** : des lumières disparaissent sans signal.
- **Désactiver la validation des réservoirs par défaut** : le prix est une traîne lors d'un changement de lumière.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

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
- **Éclairage stochastique avec débruitage temporel et spatial guidé par visibilité** (l'éclairage à très grand nombre de lumières de l'app de référence) : coût quasi indépendant du nombre de lumières.
- **Outils de visualisation et messages à l'écran** (atlas plein, données absentes, pré-exposition hors plage).
- **Poids cible logarithmique et historique de visibilité par empreintes** (4.4) : le logarithme de la luminance empêche une lumière très forte mais cachée de monopoliser les échantillons, et les empreintes par tuile de 8 sur 8 pixels (128 bits visibles, 64 bits cachés, deux bits par lumière) tiennent en mémoire constante quel que soit le nombre de lumières ; le garde-fou « trop faible pour être tirée n'est pas caché » évite les oscillations.
- **Fusion des rayons identiques et compaction des rayons par vague** : un rayon pour deux échantillons identiques, rayons groupés pour la cohérence.
- **Démodulation avant débruitage** : l'éclairage est divisé par le facteur de matériau, et la texture n'est jamais floutée ; avec les moments de luminance pour estimer la variance sans coût supplémentaire.
- **Vérification de visibilité du voisin faite seulement quand l'échange d'échantillon aura lieu** (4.5) : très peu de rayons de validation supplémentaires.
- **Reprojection des reflets par le point reflété** pour les lobes étroits (4.6) : le reflet suit le mouvement de ce qui est reflété, pas celui de la surface.
- **Reconstruction des reflets par repondération au lobe du pixel** (4.6) : on réutilise le rayon d'un voisin en recalculant sa direction depuis le pixel, sans stockage de réservoir.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** : une scène immobile, caméra fixe, ne doit consommer qu'un coût de fond quasi nul : les mises à jour d'éclairage de surface, de sondes monde et de rassemblage doivent pouvoir s'arrêter quand tout a convergé (D16).
- **EX-2** : tout travail de gestion de la scène de rendu pour l'éclairage global de l'app de référence (cartes, pages, requêtes) doit croître avec ce qui change, non avec la taille de la scène ; le parcours complet par frame est interdit sur le chemin chaud (D7, D16).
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
- **EX-16** : pour un éclairage direct à nombreuses lumières, le coût par pixel ne doit pas croître avec la densité de lumières superposées au-delà d'un plafond lisible : le plafond par cellule se signale (compteur, avertissement), et la sélection se fait sur une structure dont le coût est sublinéaire en nombre de lumières (D7, D4).
- **EX-17** : l'éclairage direct stochastique, le rassemblage indirect et les reflets ne doivent coûter aucune passe de lancer, d'échantillonnage ni de filtrage quand rien ne change (caméra, lumières, géométrie, matériaux) ; l'historique convergé est resservi tel quel (D16).
- **EX-18** : un poids cible d'échantillonnage de lumière borné et compressé (par un logarithme ou équivalent), un historique de visibilité de taille constante par tuile, un garde-fou contre la confusion entre « faible » et « caché » ; chaque seuil est un réglage.
- **EX-19** : si un rééchantillonnage de réservoirs est offert, son biais est documenté et mesuré : le jacobien est appliqué dans la réutilisation temporelle ou l'écart au rendu de référence est publié ; la validation périodique des réservoirs est active par défaut avec une cadence réglable ; le nombre d'échantillons plafonné et l'angle et la profondeur de concordance sont des réglages.
- **EX-20** : la réutilisation spatiale vérifie la visibilité du point d'impact du voisin et ne le fait que si l'échange est réellement tiré ; un rejet est compté et visible dans les métriques.
- **EX-21** : le rééchantillonnage ne dépend d'aucune plateforme unique : il existe aussi sous Metal et Vulkan, ou le design dit par quoi il est remplacé et ce que cela coûte en qualité.
- **EX-22** : les reflets étroits reprojettent l'historique par le point reflété et par la surface, et choisissent selon la rugosité ; le miroir plein écran raccourcit son accumulation en s'appuyant sur l'anticrénelage temporel, avec un réglage de la longueur.
- **EX-23** : la reconstruction spatiale des reflets vérifie ou borne la visibilité du point d'impact repris (D7) ; le plafond d'intensité d'un rayon est un réglage.

### Questions

- **Q-1** : quelle représentation unique de la surface pour les rayons (cartes éclairées, champ de distance, triangles) ? Faut-il en garder plusieurs, et comment gérer leurs désaccords ?
- **Q-2** : la surface cache doit-elle rester un atlas de cartes ou une structure sans paramétrage (par exemple volumique) ? Quel coût en mémoire, en mise à jour, en précision ?
- **Q-3** : le chemin logiciel étant exigé (EX-7), quelle place donner au ray tracing matériel et à sa scène d'accélération sur la machine de référence, sachant que dans l'app de référence il n'existe qu'au niveau de shader le plus récent (M2 et macOS 15) ? Quel écart de qualité et de coût attend-on entre les deux chemins, et sur quelles configurations est-il actif ?
- **Q-4** : comment définir la convergence qui autorise l'arrêt des mises à jour (EX-1) et comment la détecter avec un coût de lecture nul ?
- **Q-5** : comment partager les ombres entre éclairage direct de la vue et éclairage de scène (EX-14) ?
- **Q-6** : que faire du retard de l'éclairage : le borner, l'afficher, le masquer ? Quel compromis entre bruit et latence ?
- **Q-7** : quelle partition pour les grands mondes (D12) : clipmaps relatifs à la caméra, cartes par cellule, ciel lointain ?
- **Q-8** : quelle part de l'éclairage stochastique (l'éclairage à très grand nombre de lumières de l'app de référence) pour l'éclairage direct dans le moteur : prérequis du ray tracing matériel acceptable ?
- **Q-9** : comment traiter la géométrie virtualisée dans le ray tracing : maillage de repli, géométrie streamée ou rien ? Quel est le coût sur Metal sans opérations de cluster ?
- **Q-10** : quels budgets (temps GPU, mémoire, CPU) par fonctionnalité et comment les arbitrer entre elles quand la frame dépasse son temps ?
- **Q-11** : comment partager la scène d'accélération avec d'autres usages (ombres, occlusion, audio, physique) sans duplication ?
- **Q-12** : le format de stockage d'éclairage et son échelle d'exposition (EX-4) : lequel, avec quelle plage ?
- **Q-13** : pour l'éclairage direct à nombreuses lumières, faut-il garder le tirage par pixel sur la liste de la cellule (MEG-F2) ou chercher un arbre de lumières ou un échantillonnage importance guidé par la visibilité ? Quel est le gain mesurable, et quel coût en mémoire ?
- **Q-14** : le rééchantillonnage entre pixels et entre images doit-il porter sur les lumières directes (l'app de référence ne le fait pas : l'éclairage à très grand nombre de lumières de l'app de référence tire ses lumières pixel par pixel) ou seulement sur les rayons indirects (comme le rassemblage par réservoirs de l'app de référence, prototype Direct3D 12) ? Que faire pour que les deux cohabitent sans doublon de bruit ni de débruiteur ?
- **Q-15** : comment rendre le rassemblage par réservoirs portable (Metal, Vulkan) puisque l'app de référence ne l'offre que sous Direct3D 12 et marque le code prototype ? Quel plancher de matériel (rayons matériels, inline) faut-il, et par quel chemin le remplacer ailleurs ?
- **Q-16** : un seul débruiteur commun pour l'éclairage direct, l'indirect et les reflets (confiance, moments, désocclusion), ou trois comme dans l'app de référence ? Quel écart de qualité et de coût ?

## 15. Limites de cette spec

- **Lu en détail** : gestion de la scène et de la surface cache, éclairage de surface (priorité, direct, radiosity), rassemblage par sondes écran (placement, rayons, filtrage, temporel), cache de radiance, réflexions (paramètres et flux), volume de translucidité (paramètres), champ de distance global, génération hors ligne des cartes, scène de ray tracing, résidence et flux des géométries de ray tracing, modes de ray tracing de la géométrie virtualisée, capacités RHI et état Metal.
- **Comblé le 2026-12-05** : le rééchantillonnage par réservoirs (4.5), l'éclairage stochastique à nombreuses lumières (4.4) et le débruitage des reflets (4.6) sont lus à fond, dans leurs shaders et leurs réglages. **Constat qui change le cadrage de T-RND-9** : l'app de référence ne fait pas de rééchantillonnage de réservoirs pour l'éclairage direct à nombreuses lumières ; l'éclairage à très grand nombre de lumières de l'app de référence utilise un échantillonnage pondéré en flux sans réutilisation entre pixels ni entre images, puis un débruiteur. Le seul rééchantillonnage de réservoirs du code lu est celui du rassemblage indirect, marqué prototype et limité à Direct3D 12. La combinaison « rééchantillonnage de réservoirs pour les lumières directes » reste donc à concevoir (EX-18, EX-19, Q-14) ; elle n'est pas dans le comportement de l'app de référence.
- **Lu seulement en réglages ou en structure** (`[à vérifier]` pour la suite) : la formule exacte du seuil d'écrémage des lumières avant poids ; le détail des shaders de volume de l'éclairage à très grand nombre de lumières de l'app de référence (fog, translucidité), de la variante cheveux et de la couche translucide avant (réglages seulement) ; les shaders d'accumulation et de filtre bilatéral du rassemblage par réservoirs, lus par structure.
- **Non relu en détail** : variante champ d'irradiance, effets de ray tracing hors de l'éclairage global de l'app de référence (ombres, ciel, occlusion, décalques, translucidité), cas des cheveux et du terrain.
- **Lumière indirecte sans l'éclairage global de l'app de référence** : le survol de ce que l'app de référence offre quand l'éclairage global de l'app de référence est éteint (lumière du ciel, capture temps réel du ciel, occlusion et reflets à l'écran, valeurs par défaut) est en section 4.12 de `ombres-ciel-et-image`. Il est peu profond : cartes de lumière, volumes d'irradiance cuits, captures de reflets et plans de réflexion n'ont pas été lus.
- **Metal** : sur Mac, le ray tracing est activé quand trois conditions sont réunies : le device Metal annonce la capacité de ray tracing (sans filtre par famille de GPU sur Mac ; la restriction aux familles récentes ne vaut que pour iOS), le niveau de shader maximal retenu au démarrage déclare le ray tracing, et l'option de désactivation en ligne de commande est absente. Le deuxième terme est décisif. Au niveau de shader ancien (SM5), les données de plateforme déclarent l'éclairage global de l'app de référence mais ni ray tracing, ni inline, ni géométrie virtualisée, ni opérations d'onde ; il n'y a donc pas de ray tracing, quelle que soit la capacité du device. Le niveau le plus récent (SM6) déclare ray tracing complet, inline, instances indirectes, géométrie virtualisée et atomiques 64 bits ; il n'est retenu que s'il est demandé (réglage de projet ou ligne de commande), sous macOS 15 au minimum et avec un GPU de la génération du M2 (famille Apple 8) ou plus récente. Conséquences dans l'app de référence : un M1 n'a pas de ray tracing (le démarrage retombe au niveau ancien, avec un message d'avertissement) ; sous macOS 14 ou moins, aucun Mac n'en a ; et ray tracing, géométrie virtualisée et ombres virtuelles partagent la même condition d'activation (niveau SM6, donc M2 et macOS 15). Le source lu ne dit rien d'une accélération matérielle dédiée du M2 pour les rayons : seul l'appel de capacité du device est lu [à vérifier]. Au niveau ancien, l'éclairage global de l'app de référence tourne aussi, mais en imposant un format d'éclairage plus large en mémoire. `[à vérifier]` : le coût réel de la construction sans asynchrone ni table persistante.
- **Chiffres** : toutes les valeurs numériques citées sont des valeurs par défaut lues dans le source, pas des mesures.
- **Dépend d'autres specs** : ombres virtuelles (réutilisation des ombres, EX-14), géométrie virtualisée (repli, flux, capture des cartes), renderer et éclairage direct (l'éclairage à très grand nombre de lumières de l'app de référence, lumières), graphe de rendu (passes asynchrones, ressources transitoires), RHI (capacités de ray tracing, indirect, asynchrone), shaders et pipelines (permutations, compilation), pilotage et automatisation (surface de commande).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les actions sont décrites par ce qu'elles font ; les canaux sont ceux de l'app de référence.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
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
| Visualiser la scène de l'éclairage global de l'app de référence, les cartes, les sondes, les traces, les tuiles, les pages, la radiosity | lecture | console, modes de visualisation (éditeur) | partiel | plusieurs modes viennent de la fenêtre d'éditeur |
| Statistiques d'éclairage de scène, de cache de radiance, de champ global (impression GPU) | lecture | console (impression à l'écran) | partiel | sortie dessinée à l'écran, pas de format machine |
| Avertissements à l'écran (atlas plein, données absentes) | événement | affichage à l'écran | non | pas de signal lisible par machine |
| Compteurs et profils de passes (GPU, mémoire) | lecture | outil de profilage, statistiques console | partiel | |
| Activer le ray tracing à l'exécution ; réglages de culling, d'instances, de matériaux | réglage | console, paramètres de projet | oui | l'activation « à la demande » doit être permise au démarrage |
| Réglages de budgets de construction de BLAS, de pool de géométries, de compaction | réglage | console | oui | |
| Statistiques de la scène d'accélération, de la SBT, de la géométrie (débogage ray tracing) | lecture | console, mode de visualisation de débogage | partiel | |
| Choix du mode de ray tracing de la géométrie virtualisée (repli, streamé, clusters) | réglage | console, réglages de maillage | oui | |
| Génération des cartes et des champs de distance des maillages | action | éditeur, cuisson, paramètres de projet | partiel | exige l'éditeur ou la cuisson ; reconstruction asynchrone |
| Choix de l'éclairage à très grand nombre de lumières de l'app de référence par projet, par volume, par lumière | réglage | console, volume, composant de lumière | oui | par lumière nécessite le composant |
| Réglages de l'éclairage à très grand nombre de lumières de l'app de référence (échantillons, filtrage, méthode d'ombre) | réglage | console | oui | |
| Réinitialiser les historiques temporels (l'éclairage global de l'app de référence, l'éclairage à très grand nombre de lumières de l'app de référence) | action | console | oui | débogage |
| Régler le nombre d'échantillons par pixel, le sous-échantillonnage, les poids minimaux et les plafonds de poids de l'éclairage direct stochastique | réglage | console | oui | plusieurs au démarrage seulement |
| Régler le guidage par l'historique de visibilité (poids d'une lumière cachée) | réglage | console | oui | |
| Choisir pour chaque lumière : éclairage stochastique ou classique, rayons ou ombres virtuelles | réglage | composant de lumière, console (défaut projet) | oui | |
| Activer le rassemblage par réservoirs et régler passes, voisins, rayon, plafond d'intensité, validation | réglage | console | oui | Direct3D 12 seulement |
| Régler le filtre temporel et spatial de l'éclairage direct stochastique (images, seuils, rayon) | réglage | console | oui | |
| Régler le biais, les noyaux, les échantillons, la longueur d'accumulation et le filtre bilatéral des reflets | réglage | console | oui | |
| Visualiser la complexité des lumières, les rayons, les tuiles, les lumières par pixel de l'éclairage stochastique | lecture | console, mode de visualisation | partiel | affichage à l'écran, pas de sortie structurée |
| Mode de référence de l'éclairage direct stochastique (plusieurs passes, séquence déterministe) | action | console | oui | image de comparaison |
| Fixer l'indice d'état de frame pour reproduire du bruit | réglage | console | oui | |

Trous à ne pas reproduire : l'invalidation par primitive n'existe que dans le code ; les avertissements et les statistiques ne s'affichent qu'à l'écran, sans sortie structurée ; la génération des cartes et des champs de distance dépend de l'éditeur ou de la cuisson ; certains modes de visualisation passent par la fenêtre d'éditeur.

## 17. Ce que change la version 5.8 (notes de version, lues le 2026-12-19)

Source : notes de version publiques de l'app de référence 5.8,
https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-5-8-release-notes (section
« Rendering », parties sur l'éclairage global, le tracé de rayons et le tracé de chemins). Aucun
chemin de fichier n'est repris ici.

| Changement | Ce que disent les notes | Effet sur cette spec |
|------------|-------------------------|----------------------|
| **cache du monde piloté par la carte** | la mise à jour de la carte de surface pilotée par la carte est **retirée** : son délai de lecture de retour n'a jamais été résolu ; un nouveau **cache du monde**, entièrement piloté par la carte, la remplace comme « approche plus prometteuse » | LUM-F3 change : la gestion pilotée par le processeur reste le chemin livré, mais un cache du monde sans processeur arrive. Le gain de `022` sur LUM-F3 ne tient plus à « nous pilotons par la carte » seul : il tient à l'**absence de toute carte de surface** et de toute lecture de retour (spec `006` §3.11, §3.14). B-eg-2 et `bench/cmp-eclairage-global` comparent aussi au cache du monde quand la version mesurée le porte |
| tri des lumières commun | le tri des lumières par énergie de l'éclairage à lumières nombreuses devient commun ; le cache du monde, l'éclairage aux impacts et le **tracé de chemins de l'éclairage global** s'en servent | même idée que notre arbre de lumières unique de `015`, lu à chaque impact (spec `006` §3.17) ; aucun écart à combler |
| **tracé « inline » seul** | les tracés de la variante minimale passent du lancement par table de shaders au tracé inline ; le tracé de rayons exige désormais le tracé inline (DXR 1.1) ; cela retire environ un tiers du coût processeur des liaisons de shaders de l'éclairage aux impacts | notre bibliothèque ne trace qu'en requête de rayons dans un shader (spec `006` §3.18), aucune table de shaders par matière : ce gain est le nôtre dès le départ. Les autres tracés de la référence gardent la table de shaders |
| tracé dans le champ de distance global retiré pour les ombres | le champ global « n'a pas assez de résolution » pour des ombres justes | confirme le choix d'un champ épars fin près de la caméra (0,1 m) et de l'ombre par les cartes puis par rayons (spec `006` §3.13, §3.17) |
| passes de rayons anciennes dépréciées | occlusion ambiante, translucide et lumière du ciel tracées : à remplacer par les passes de l'éclairage global | aucun effet : `022` n'a pas ces passes à part |
| tracé de chemins | corrections seulement (mémoire, tuiles, réordonnancement honoré à la précompilation) | aucun effet sur `022` ; `375` le lit |

**LUM-F1 face à la 5.8.** Les notes ne disent pas si le cache du monde s'arrête sur une scène
immobile. Le coût de fond constant (LUM-F1) reste donc vrai pour le chemin livré par défaut, et
**non vérifié** pour le cache du monde. B-eg-2 mesure la scène immobile dans les deux moteurs, cache
du monde allumé là où il existe ; le gain « zéro passe, zéro rayon » se publie seulement par cette
mesure.

**LUM-F3 face à la 5.8.** Le défaut « gestion pilotée par le processeur » reste vrai pour le chemin
livré. Il deviendra faux si le cache du monde devient le défaut. La barre à battre devient alors :
aucune carte de surface, aucune lecture de retour, coût processeur nul quand rien ne bouge.
