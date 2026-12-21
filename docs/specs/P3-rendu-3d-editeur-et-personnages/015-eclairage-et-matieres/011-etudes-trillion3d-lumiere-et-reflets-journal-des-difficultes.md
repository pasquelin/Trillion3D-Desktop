# Trillion3D : la lumière, les ombres, l'illumination globale et les reflets — partie 2/3
Index : [trillion3d-lumiere-et-reflets.md](009-etudes-trillion3d-lumiere-et-reflets.md)

## 9. Journal des difficultés

La partie la plus utile : chaque ligne donne le symptôme, la cause trouvée, la correction retenue et, quand elle est connue, ce qui a été essayé puis abandonné. Sources : journal d'orchestration (septembre), messages de commits (octobre et novembre, numéros d'issue), tests GPU nommés, audit de performance. La colonne « Test » donne le test ou le banc que l'étude ou le source nomme pour la difficulté ; « aucun test relevé » veut dire que la lecture n'en a pas trouvé, pas qu'il n'existe pas.

**Couverture par des tests : faible.** Sur 38 difficultés, 30 portent « aucun test relevé » et 8 un test ou un banc (D-1, D-7, D-10, D-14, D-19, D-25, D-26, D-27). La règle T3D-4 demande, pour chaque difficulté qui concerne aussi le natif, un cas de test ou un banc : ces tests sont à définir par les designs (`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`), à partir des symptômes et des causes ci-dessous. Les difficultés propres au navigateur (D-16 et D-17 : perte de device, nombre de buffers de stockage par étage ; le classement des autres est à confirmer par les designs) deviennent des règles de l'export, non des tests du natif. D-7 est ouverte : l'ombre qui change avec la distance n'a pas de cause connue, et son test est un diagnostic, non une preuve.

| # | Symptôme | Cause | Correction retenue | Abandonné ou limite | Test |
|---|---|---|---|---|---|
| D-1 | 1 et 2 pixels d'écart d'une version à l'autre, A/A à 0 | même calcul recompilé parmi cinq liaisons de plus ne contracte pas ses produits au même endroit | deux programmes séparés ; celui de la scène écrite est le texte d'avant au caractère près | un seul programme | comparaison A/A à 0 (citée dans le symptôme) |
| D-2 | aucune ombre visible | biais constant en profondeur normalisée (0,0015) : deux points à 3 m ne diffèrent que de 0,0011 | biais en mètres (2 cm + 8 cm par unité de pente, plafond 50 cm), proche plan `max(5 cm, portée/200)`, décalage d'1,5 texel le long de la normale divisé par le cosinus | | aucun test relevé |
| D-3 | coutures entre faces d'un cube, acné rasante | échantillons en bord de face | décalage normal, bord lu pour un texel hors carte | coutures faibles subsistent sur sol très éclairé | aucun test relevé |
| D-4 | bandes dans les ombres | échantillonnage régulier | stratifié déterministe, puis filtre doux 4×4 sans rayon (3 nov.) | grain visible avec un seul rayon par pixel et débruitage | aucun test relevé |
| D-5 | dents le long d'un soleil rasant, points de bruit | marches de texel étirées par la lumière ; un rayon jitteré + débruitage | filtre doux par défaut ; premier niveau de clipmap à 16 cm (la valeur reprise de la référence, 1,28 m, marchait en escalier sur une pièce millimétrique) | | aucun test relevé |
| D-6 | cascade qui glisse redessinée en entier | pas d'adressage en anneau de l'atlas | budget en millisecondes pour étaler ; remplacé ensuite par les clipmaps virtuels avec cache de pages | | aucun test relevé |
| D-7 | ombre qui change avec la distance de la caméra, arcs de cercle sur un modèle seul | cause inconnue ; aucun réglage ne change rien (constat de l'éditeur) | test de diagnostic `crate-self-shadow.gpu.ts` (tolérance : deux pixels du bord) | **ouvert** | `crate-self-shadow.gpu.ts` (diagnostic, tolérance deux pixels du bord) |
| D-8 | 78 à 87 ms de GPU pour le rebond sur une scène de 10 M triangles | traversée du BVH binaire bornée à 512 nœuds ; cinq traversées par rayon (les lumières rejouées à chaque impact) | BVH à 4 enfants, boîtes quantifiées sur 8 bits arrondies vers l'extérieur ; radiance par triangle mise en cache ; sondes éparses ; un groupe de travail par sonde et un fil par rayon : 78 → 2,3 ms, puis 1,0 ms avec budget en durée | budget de 0,8 ms jamais atteint ; « rebond coupé par défaut » faute de mesure au calme | aucun test relevé |
| D-9 | le proxy d'une scène ne descend pas sous 1,4 M triangles | niveau racine du DAG déjà de 1,4 M | simplification propre au proxy par grille de pas `c` (4 m) : 94 648 triangles, 4,3 Mo | | aucun test relevé |
| D-10 | écart à l'oracle (cible 10 %) : 15,4 %, puis 12,6 %, puis 18,6 % avec les cascades (barre deux fois plus stricte) | harmoniques d'ordre 1, interpolation entre huit sondes espacées de 2 m, cache constant sur 50 cm | ordre 2 (44 flottants par sonde) | sondes plus serrées : pire (16,9 % à 1 m) | oracle d'illumination, barre à 10 % |
| D-11 | convergence lente après déplacement d'une lampe (533 ms à 3 images par balayage) | balayage du cache trop lent | maille de 50 cm : 117 ms ; amortissement plancher 0,2, seuil de résidu 0,05 | 250 ms non tenu sur la pièce (367 ms) : la clôture de série `settledSweeps` 16 fixe un plancher de 267 ms | aucun test relevé |
| D-12 | fuites de lumière à travers les murs | sondes enterrées, interpolation trilinéaire seule | pondération par les six distances moyennes mesurées par sonde, sonde enterrée déclarée inutilisable (critère de distance, jamais le sens d'enroulement des triangles) | | aucun test relevé |
| D-13 | rayon de sonde épuisé qui éclaire ou assombrit | borne de traversée atteinte | règle unique : poids zéro, « jamais une fuite ni un assombrissement » ; pile pleine épuise le rayon | | aucun test relevé |
| D-14 | indirect de l'oracle exactement nul sur une scène de ville (36 864 canaux) | cause non trouvée (rayons d'ombre, portée ou palette d'albédo) | verdict « indéterminé », jamais « conforme » | lot dédié non fait | oracle d'illumination (verdict « indéterminé ») |
| D-15 | l'indirect invisible | lampes génériques trop faibles, sous le quantum de huit bits | scène d'intérieur pour mesurer | | aucun test relevé |
| D-16 | `WEBGPU_LOST` | remplaçant de buffer vide de 64 octets contre 176 depuis les cascades | une seule source de vérité de la taille | | aucun test relevé |
| D-17 | huit buffers de stockage par étage | proxy en trois colonnes | un seul buffer concaténé | | aucun test relevé |
| D-18 | surfaces éclairées sans source | ambiance hémisphérique et soleil en dur dans le nuanceur | suppression ; vue `unlit` ; chaque lumière déclarée | comparaison avant/après impossible (177 971 à 921 599 px d'écart attendus) | aucun test relevé |
| D-19 | arcs de ciel dans le reflet d'un sol dans une sphère miroir | le plus lointain de la pyramide réduit au centre des pixels, alors qu'un pixel est un plan qui descend d'une demi-pente à son bord | le plus lointain tient le coin lointain du plan (`z − (abs(sx) + abs(sy))/2`) | | test `sphere-staircase.gpu.ts` |
| D-20 | miroir sous une voiture montrait le ciel | champ global (voxel de 36 cm) plus épais que l'espace sous la caisse | rayon par les champs des maillages dans 1,8 m et tant que le rayon reste à quatre demi-voxels du champ | | aucun test relevé |
| D-21 | grain sur route mouillée, taches mobiles | cône plancher dans la marche d'écran, tirage à pile ou face entre rayon et champ | marche exacte sans plancher, mélange par rugosité sans bruit, un rayon par texel réfléchissant | | aucun test relevé |
| D-22 | anneau où la rugosité du sol franchit le seuil miroir | deux chemins distincts | un chemin pour tous les lobes : le miroir est la limite à écart nul ; fondu sur une bande de largeur du lobe | | aucun test relevé |
| D-23 | traînée sombre derrière le reflet d'une roue | historique de surface suivant la route, pas la voiture | l'historique dit s'il a reflété du mobile (signe du compteur) ; lecture à la place où l'image du reflet se trouvait | | aucun test relevé |
| D-24 | reflet d'un mur de verre scintillant au repos | tirage différent à chaque tour de bruit (8 tours) | historique « posé » qui gagne des images par tour jusqu'à 96 ; écrêtage proportionnel au bruit propre | tentative abandonnée : loi plus longue au mouvement, car un noyau net garde 32 % de bruit en plus | aucun test relevé |
| D-25 | lumière perdue sous le jitter du suréchantillonneur (le rebond était plus sombre d'environ un demi-code, #1566 ; le sol noir autour d'une ampoule, #1581) | un impact d'écran posé au bord du pixel que le jitter ramenait une image sur deux dans le pixel d'origine | lecture au pixel d'origine, le changement de jitter retiré (`stillPast`) ; tests à 1 % sur 64 images | | tests à 1 % sur 64 images |
| D-26 | traînée en escalier après une voiture, trois roues fantômes, taches derrière le véhicule | impacts de la marche du champ écrits comme immobiles | l'impact prend la vitesse du placement qui l'éclaire ; mise à jour rapide ; mémoire courte ; pré-flou sur la surface du pixel ; historique jeune filtré ; compteur d'occlusion coupé selon le déplacement de l'écrêtage | **tentative annulée** : boîte d'occlusion plancher par l'écart historique (bf60d4930b) : traînées de grain 0,3 s après le passage | banc « fantômes » ; test de traînée non nommé dans l'étude |
| D-27 | scintillement à vue fixe : deux régressions mesurées, 0,513 → 0,597 % et 0,564 → 0,649 % | écrêtages trop agressifs près de mobiles lointains ; un pixel tenu sans fin | maintien 7 images après la mise à jour rapide, jamais pendant ; coupure au pas du mot seulement ; compteur de 127 images au repos | | banc « fantômes » (scintillement de vue fixe, deux régressions mesurées) |
| D-28 | face arrière d'une camionnette noire ou tachetée | une sonde derrière un pas (le nid de la roue) pondère la face, les autres sondes ne pèsent rien | test de chemin à 16 points ; terme « derrière » : 2^-9 ; pixel orphelin estimé par les sondes les plus proches ; chemin refusé 0,27 ms | un chemin par pixel dans l'intégration : trop cher | aucun test relevé |
| D-29 | plus de la moitié des rayons noirs sur une face vue de 67 m | un rayon rasant retrouve sa propre face dans le champ épais | `spMetOwnSurface` | | aucun test relevé |
| D-30 | sol blanc sous un ciel uniforme : 131, 142, 151 selon la hauteur | la correction de parallaxe n'est équilibrée qu'avec des sondes des deux côtés | sondes du côté de la surface lues « dans le plan » : 130 partout | | aucun test relevé |
| D-31 | un mur de rue perd le soleil qui vient de côté | sonde derrière le mur « dans le mur », noire | sondes du bon côté ; rayons d'écran loin ; mur à 0,088 (0,061 avant) contre 0,091 pour une référence externe sans caustiques | | aucun test relevé |
| D-32 | un monde éclairé par du seul émissif ou par le ciel seul ne rebondit rien (le sol à 0,23 sous un panneau d'émission 8, à 72 après) | pas de terme lampe | tout ce qui donne de la lumière arme les sondes | | aucun test relevé |
| D-33 | débordement des demi-flottants | pré-exposition manquante ou trop grande | clip 32 256 par canal ; ciel capturé à 2^-4 ; historique recalé | | aucun test relevé |
| D-34 | arrêt GPU de macOS | un command buffer trop long | coupe de l'image en 4 morceaux au plus | | aucun test relevé |
| D-35 | image fixe jamais calme | historique d'un pixel arrêté à 1/16 d'une image | tirage par pixel et par image du dither d'historique | | aucun test relevé |
| D-36 | coût du suréchantillonnage constant (5,5 à 6,2 ms) | aucune piste sans perte | laissé tel quel (aucun gain) | huit compromis visuels proposés (sondes moins nombreuses, filtre d'ombre 2×2, bloom à demi-taps…), jamais appliqués | aucun test relevé |
| D-37 | changement de résolution dynamique : quelques images de grain | l'historique des sondes est à la taille dessinée | redémarrage assumé ; l'historique du suréchantillonneur reprojette | | aucun test relevé |
| D-38 | boucle d'images bloquée par une capture de ciel | la capture tient le moteur | boucle suspendue pendant la capture | | aucun test relevé |

**Écarts déclarés par rapport à la référence** (donc des choix de Trillion3D, pas un héritage) : `reflectionSmoothBias` 0,1, `reflectionSampleSceneColor` désactivé, distance maximale de tracé des reflets `reflectionMaxTraceDistance` 2 000 m (la référence s'arrête à la portée des sondes écran, 200 m, et une tour hors écran n'est dans aucun reflet), `reflectionScreenFieldlessOnly` activé (un impact d'écran sur une surface que les champs tiennent est d'abord confié au tracé de scène ; la référence prend tout impact), tracé d'écran lointain tiré pour tout rayon, cache de radiance ou non (la référence le coupe pour tous les rayons quand ses reflets lisent le cache), `reflectionRadianceCache` activé (la référence : désactivé ; mesuré par le mainteneur sur son quartier de parité : environ 2 ms de tracé de scène en moins, image identique au bruit près), `reflectionHardwareRayTracing` désactivé (la référence : activé), niveaux `balanced` et `fine` en réflexions `high`, aucun rayon d'ombre par défaut avec filtre doux, premier niveau de clipmap à 16 cm, probabilité minimale d'un rayon de sonde 0,005, cartes éclairées par le soleil via le champ global, ordre de fusion des niveaux de cascade par bruit bleu.

## 10. Mesures

Banc : Dawn sur M2 Max, qualité `fine`, échelle 0,5 fixe sur 4112×2294, 240 images de chauffe, horloge 120 Hz, trois jeux par processus neuf (`docs/AUDIT-PERF.md`, 5 nov. 2026).

| Scène | GPU en mouvement p50 | GPU repos | Triangles | Mémoire GPU |
|---|---|---|---|---|
| un cube sur un sol | 21,07 ms | 14,08 ms | 24 | 2 420 Mio |
| 10 000 objets | 20,32 ms | 16,74 | 2,18 M | 3 457 Mio |
| quartier ouvert | 40,75 ms | 39,61 | 0,48 M | 3 525 Mio |
| rue (éclairage lourd) | 45,61 ms | 44,18 | 0,45 M | 4 139 Mio |
| place (10 M triangles) | 55,27 ms | 54,98 | 1,3 M | 3 456 Mio |

Coûts par passe en mouvement, pour les cinq mêmes scènes dans l'ordre (une, 10 000, quartier, rue, place) : suréchantillonnage 5,47 / 6,02 / 5,65 / 5,83 / 6,15 ms ; matière 1,00 / 0,61 / 2,59 / 6,80 / 7,67 ; sondes écran 2,50 / 2,29 / 4,46 / 4,22 / 5,16 ; réflexions (scène) 0,01 / 0,01 / 3,73 / 2,44 / 5,08 ; bloom 0,81 à 0,82 partout. Sur ces scènes tout est lié au GPU (le GPU pèse 1,5 à 3 fois le CPU moteur).

Autres chiffres : `vsm.denoise` 3,9 ms pour deux itérations (+4,4 ms sur la frame), 2,0 ms pour une (scène « orbit-around-a-clockwork », qualité max). Chiffres de septembre (ancienne époque, machine chargée) : quatre cascades du soleil 1,6 à 3,9 ms en mouvement, rien en scène immobile ; 30 lumières à ombre 4,09 ms GPU contre 1,13 ms sans lampe ; rebond de 80 ms à 1,0 ms (D-8). Le banc « ghost » (13 nov.) publie, par trajet, l'erreur moyenne, p95, pire cas, l'erreur dans le masque de désocclusion et la part de pixels qui scintillent de plus de 3, 10, 25 niveaux sur vue fixe ; chaque valeur est un seuil qui ne fait que baisser (marge 5 % + 0,002). Les valeurs numériques de ces seuils ne sont pas lues.

## 11. Web ou natif

> **Filiation (DEC-071, T3D-10).** La colonne « se transpose tel quel » dit ce qui est vrai de
> Trillion3D, pas ce que Trillion3D Desktop reprend. Chaque ligne dit la classe de son contenu (celles de
> l'en-tête, détaillées en 12.0) : le champ de distance, le cache de surface, les sondes, les ombres par pages,
> les réglages du suréchantillonnage temporel, la courbe filmique et le bloom sont de **classe 1**
> (établis repris de l'app de référence : cette architecture et ces valeurs ne se reprennent pas) ; la grille de lumières
> garde une architecture de classe 1 et des valeurs de classe 2 ; la pré-exposition, les corrections du
> journal (jitter, historiques, fuites) sont de **classe 3**. Ce que la colonne garde, ce sont les limites du
> web (règles de l'export) et les leçons.

| Technique | Dû au web (WebGPU) | Se transpose tel quel | Ce qu'un moteur natif peut faire de mieux |
|---|---|---|---|
| Rayons logiciels (champ global + arbre de triangles) | pas de rayons matériels : la marche est un compute et un arbre parcouru en pile (256 pas par clipmap, 512 boîtes max) | vrai de Trillion3D sur M2 Max : l'API de rayons existe sans accélération dédiée (P10) ; l'architecture (champ global, cache de surface) est de classe 1 et ne se reprend pas | rayons matériels sur la famille Apple qui les accélère [à vérifier] ; le champ reste le repli |
| Raster logiciel en deux phases (profondeur puis identifiants) | pas d'atomiques 64 bits (`atomic-vec2u-min-max` absent) | | une seule passe avec atomiques 64 bits (présents à partir du M2, d'après P10) |
| Buffers : 8 de stockage et 16 textures par étage | limites par défaut du device : buffer unique pour le proxy, dispatch en deux passes pour les cibles larges de la face avant (40 octets de couleur > 32) | | liaisons sans limite pratique (buffers d'arguments) |
| Mémoire : budgets déclarés, pas de lecture de l'occupation ; pool d'ombres limité par la taille de liaison | oui | concept de budget en octets, réservoirs fixes | mémoire unifiée, tas manuels, textures éparses |
| Retours GPU (histogrammes d'exposition, compteurs de pool) en retard de quelques images | mapAsync | principe : décider sur un retour en retard est acceptable pour l'exposition, mauvais pour l'allocation | pas d'attente : lecture mémoire partagée avec fences |
| Compilation de programmes en cours de frame | les pipelines compilent pendant la partie ; 111 programmes en mouvement sur une scène lourde | | tout précompilé à l'installation |
| Coupe d'image en quatre buffers | watchdog macOS | oui : même plateforme | priorités de queue |
| Formats de stockage (`rg11b10ufloat`, `r8unorm`) | extension `texture-formats-tier1` | | formats natifs partout |
| Atlas compressé BC7/BC5/BC6H | non disponible sur WebGPU de base | | ASTC ou BC natifs |
| Capture du ciel en temps réel par tranches de 2 faces | une capture tient tout le moteur | | file de travail asynchrone |
| Mesure de GPU : horloge de 100 µs de Chrome rendait les mesures grossières | oui | | compteurs précis |
| Pré-exposition à valeur unique, recalage des historiques | | classe 3, du mainteneur : une notion (D-33) | |
| Grille de lumières | | architecture : classe 1, ne se reprend pas ; cellules de 64 px et 32 tranches : classe 2, indices permis | structure spatiale adaptée à la mémoire unifiée, à concevoir |
| Ombres par pages, clipmaps du soleil | | classe 1, ne se reprend pas ; premier niveau de clipmap à 16 cm : classe 3 | à concevoir et à mesurer en natif |
| Sondes écran, cache de radiance | | classe 1, ne se reprend pas ; les corrections D-12 à D-32 : classe 3, des leçons | à concevoir et à mesurer en natif |
| Jitter, historiques de reflets et de sondes | | mécanisme : classe 1 pour les passes temporelles et leurs réglages ; corrections D-23 à D-27 : classe 3 | |
| Tonalité (courbe filmique), bloom, exposition par histogramme | | classe 1, ne se reprennent pas | courbes à nous, à régler et à mesurer |

