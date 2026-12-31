# Terrain et végétation — 1. Objectifs ; 2. Exigences et questions ; 3.1 à 3.4 Existant, propriété, demandes
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

## 1. Objectifs et non-objectifs (détail)

### 1.1 Ce que le système fait

| Rôle | Ce que ce design livre | Section |
|---|---|---|
| stocker relief et matières, découpés en parties chargeables | tuile de hauteur 16 bits à plage propre, carte d'indices 16 bits, un bit de trou par maille ; une tuile par cellule de niveau 0 | §3.13 à §3.17 |
| choisir le niveau par vue, sans fissure | quadtree choisi sur la carte, paquets de 8 × 8 mailles, fondu de sommets lu dans la tuile parente | §3.21 à §3.24 |
| mélanger les matières, donner hauteur, pente, couche, matière physique | programme `terrain_ground` ; requête de sol unique | §3.25, §3.36 |
| relief fin en vrai volume (déplacement de la surface), ombres justes | niveaux sous le niveau 0, déplacement par la carte de hauteur de la matière, critère d'erreur d'écran, même surface pour les ombres | §3.25 bis |
| collision à hauteurs, matière physique, trous | tuiles données à `027` ; `MATERIAL_HOLE` | §3.33 |
| découpage chargé par le monde, lointain | unités de `017` ; la pyramide est le lointain | §3.19, §3.15 |
| sculpter et peindre, couches non destructives, annulation | couches d'édition par tuile, pinceaux sur le processeur, annulation par différences de tuile | §3.29 à §3.31 |
| poser des plantes par millions | registre de 16 octets, règles de placement, tri à étages sur la carte | §3.37 à §3.41 |
| poser des objets quelconques par règles (bâtiments, rochers, accessoires) | sortie « ensemble d'objets » du même graphe, fiches `ObjectPlacement` ; leur naissance est au service de cellules (`R-TV-20`) | §3.39 |
| générer l'herbe autour de la caméra | herbe sans mémoire, semis Philox sur la carte | §3.46 à §3.55 |
| agiter et ombrer la végétation | `wind_at` de `024` ; réponse par espèce ; ombres en bandes | §3.43, §3.44, §3.52 |
| réduire le coût | représentations par erreur d'écran, imposteur, estampe, plafonds, régulateur | §3.41, §3.42, §3.55 |
| modifier le sol en jeu (DEC-299 (3)) | opérations datées, écart rastérisé, collision au pas suivant | §3.32, §3.33 |
| routes et rivières par splines | splines en données, rastérisées par tuile | §3.35 |
| très grands mondes | clé de cellule de 64 bits, hauteurs dans le repère de la cellule | §3.20 |

### 1.2 Ce qu'il ne fait pas, et où c'est traité

| Ce que ce design ne fait pas | Où |
|---|---|
| le champ de vent, la météo, l'humidité du sol, la neige qui tombe et son accumulation au sol (DEC-351) | `024` (`t3dd_weather`, §3.40 à §3.43) ; ce design lit `wind_at` et `wetness_at` |
| l'eau : rivières, lacs, océan, hauteur d'eau | module `water` (domaine réservé, P6) ; ce design donne le lit creusé et la spline marquée « eau » |
| le service de cellules, la sauvegarde par écarts, la projection d'une cellule | `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (P6, à écrire) ; format `t3dd.cell_delta.v1` de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 ; ce design donne ses fonctions pures |
| le corps de collision, le réveil des corps, la flottaison | `027` (`physics.heightfield.set`) |
| la texture virtuelle | `031` (P10) ; ce design est l'un de ses producteurs |
| les pages d'ombre, les cascades, la tranche lointaine, l'ombre de contact | `024`, `025` ; ce design donne la géométrie et l'horizon |
| la lumière indirecte | `022` (P10) et `lumiere-indirecte` (P3) |
| les maillages d'arbres, leurs niveaux, la géométrie dense | `014` (et sa géométrie dense) ; ce design choisit le niveau par sa règle |
| le déplacement des maillages ordinaires (rochers, murs) | `P10-rendu-avance/021-geometrie-a-detail-infini` (ligne « Relief ajouté » du brief de P10) ; le sol a son propre déplacement (§3.25 bis) |
| la naissance des objets posés par règles (entité ou instance), leur sauvegarde | « monde ouvert » (P6, à écrire) ; demande `R-TV-20` |
| la navigation | P6 (`docs/specs/P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules/005-navigation-maillage-tuiles-chemins-et-liens.md`) ; ce design donne hauteurs, trous et matières par cellule |
| les grottes en volumes | T-MON-10, après banc (Transvoxel à relire) ; ici, falaises et grottes sont de la géométrie posée (DEC-342) |
| le module `planete` | T-MON-11 ; rien ici ne l'empêche |

## 2. Exigences reprises des specs

### 2.1 Décisions du mainteneur appliquées à la lettre

| Décision | Ce qu'elle impose | Où ce design la tient |
|---|---|---|
| DEC-298 (2), DEC-330 | 32 bits dans la cellule, 64 bits pour placer les cellules | §3.20 |
| DEC-298 (4) | cinq sortes de versions lointaines, approximation sans rendu | §3.41, §3.42 |
| DEC-299 (1) | un champ de vent commun | §3.43 (lu dans `024`) |
| DEC-299 (2) | herbe générée sur la carte, sans carte stockée | §3.46 |
| DEC-299 (3) | terrain modifiable en jeu | §3.32 |
| DEC-299 (4) | arbres qui suivent le sol retouché dans l'éditeur, avec un réglage pour l'éviter | §3.45 |
| DEC-302 (2) | un seul découpage du monde pour tous les usages | §3.13 (tuile = cellule) |
| DEC-334 | météo dans le ciel de P3 ; formats ouverts BC7, BC5, BC4, ASTC ; textures virtuelles | §3.25, §3.26 |
| DEC-332 | jamais une technique brevetée ; une autre voie, dite | partie 029, §13.2 |
| DEC-342 Q-1 | sol en tuiles de 64 m, maillage déduit sur la carte, falaises et grottes en géométrie posée | §3.13, §3.21 |
| DEC-342 Q-2, Q-3 | carte d'indices de matière et texture virtuelle | §3.17, §3.26 |
| DEC-342 Q-4 | le terrain est une surface comme une autre ; horizon pour l'ombre lointaine | §3.25, §3.27 |
| DEC-342 Q-7 | un seul champ de vent : vecteur, bruit, tourbillons | §3.43 |
| DEC-342 Q-8 | représentant lointain par erreur d'écran | §3.41 |
| DEC-342 Q-10 | un graphe de placement, lourd cuit, léger à l'arrivée | §3.39 |
| DEC-342 Q-11, Q-15 | écarts creux par tuile pour le terrain modifié et sa collision | §3.32, §3.33 |
| DEC-342 Q-12 | le fichier garde la source ; les tuiles cuites sont un cache | §3.18 |
| DEC-342 Q-13 | budget en millisecondes par étage | §3.55, partie 028 |
| DEC-342 Q-14 | splines en données, rastérisées par tuile touchée | §3.35 |
| DEC-342, précision de hauteur | 16 bits avec décalage et échelle par tuile ; copie 32 bits pour la physique | §3.14, §3.33 |
| DEC-342, indice de matière | 16 bits ; second indice et poids en option | §3.17 |
| DEC-342, végétation basse lointaine | estampée dans le terrain | §3.42 |
| DEC-342, arbre sur sol creusé | réglable par l'utilisateur : il suit le sol et tombe ou disparaît au-delà d'un seuil, ou il reste en place | §3.45 |
| DEC-342, arbres lointains au vent | distance d'arrêt d'animation, réglable | §3.43 |
| DEC-342, ombre de l'herbe lointaine | texture d'ombre posée sur le sol au-delà de la portée des brins ; à accorder avec `024` | §3.52, demande `R-TV-4` |
| DEC-345, DEC-346 | un seul historique (celui du monde) ; moteur physique présent sur toutes les plateformes (Jolt partagé, DEC-296) | §3.32 : l'écart est dérivé des opérations, aucun historique de tuile à part ; §3.33 : rien ne suppose une bibliothèque |
| DEC-348 | cinq niveaux de rendu dans toutes les specs (`minimal`, `bas`, `moyen`, `haut`, `sans plafond`) | §3.54, partie 028 |
| DEC-350 (027) | origine des grands mondes par région (plusieurs cellules simulées ensemble) | §3.33 : les hauteurs données à `027` restent dans le repère de leur cellule ; `027` les place dans le repère de sa région (décalage entier de cellules, exact en `f32` à l'échelle d'une région) |
| DEC-351 | sources de paquets dans le tampon de visibilité de `014`, précision portée par le lot `terrain-precision-014` ; cratères = autorité prédite et rejouée ; Philox seul, densité de candidats baissée s'il coûte trop ; cinq niveaux, aucun profil de végétation ; outils de sculpture en module au choix, absents par défaut du jeu livré ; neige au sol dans la météo de `024`, lue à la résolution du terrain | décision 1 de la tête, partie 029 §14 ; §3.32 ; §3.47 ; §3.54 ; §3.5 (`terrain_edit`) ; §3.34 |
| DEC-349 | `024` possède le soleil (direction, éclairement) et la météo ; `026` lit le champ météo ; `014` dessine chaque vue à une taille de rendu et une taille de sortie | §3.43, §3.50 (soleil et vent lus dans `024`) ; §3.21 (l'angle d'un pixel se prend sur la taille de rendu) |

### 2.2 Exigences de la spec (EX-1 à EX-65)

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 parties chargeables, streaming sans blocage | tuile = cellule ; unités de `017` ; installation sous budget (§3.19) |
| EX-2 aucune fissure ni couture, test par combinaison de niveaux | règle de bord (§3.14) ; fondu vers la tuile parente (§3.24) ; `seams_bit_exact_all_level_pairs` |
| EX-3 scène immobile : rien refait | faits du processeur (§3.28, §3.55, §3.44) |
| EX-4 niveaux choisis sur la carte, aucun dessin par instance | §3.21, §3.40, §3.47 |
| EX-5 zéro allocation, tampons sur l'occupation | plafonds et anneaux réservés (§6) |
| EX-6 retouche locale, vue jamais bloquée | §3.30, §3.31 |
| EX-7 retouche annulable, poids et instances compris | annulation par différences de tuile et de cellule (§3.31) |
| EX-8 précision sans marche sur des kilomètres | 16 bits par tuile (§3.14) |
| EX-9 matières sans permutations | un programme, une palette (§3.25) |
| EX-10 hauteur, pente, couche, matière physique lisibles | requête de sol (§3.36) |
| EX-11 collision mise à jour en place | `physics.heightfield.set` au pas de l'opération (§3.33) |
| EX-12 trous dans rendu, collision, navigation | un bit par maille (§3.16) |
| EX-13 millions d'instances, coût borné connu | 16 octets posés, 0 généré (§3.38) |
| EX-14 un vent unique, réglable par zone, sans invalidation hors champ | `wind_at` (zones = régions météo de `024`) ; ombres en bandes (§3.43, §3.44) |
| EX-15 ombre lointaine sans coût par instance ; vent arrêté au loin | imposteur et estampe dans les ombres ; distance d'arrêt (§3.43, §3.44) |
| EX-16 passage sans saut jusqu'au lointain ; feuillage mince gardé | bascule sous le pixel ; imposteur ; poids des parties minces de `014` (§3.41) |
| EX-17 identifiant, aléa et point de mesure uniques | rang dans la cellule + `StableId` ; Philox ; centre de boîte (§3.38, §3.40) |
| EX-18 placement déterministe, voisin reconstruit sans effet | hachage par cellule, priorité tirée (§3.39) |
| EX-19 un seul système de placement | un graphe, un exécuteur (§3.39) |
| EX-20 herbe sans trou à la repousse, sans tick | herbe sans état (§3.47) |
| EX-21 lointain du terrain et des plantes par le même mécanisme | pyramide et cellules sont des unités de `017` sur la même grille (§3.19, §3.41) |
| EX-22 outils d'édition complets | §3.30 ; panneau « Sol » |
| EX-23 commandes et réglages | §9, partie 028 |
| EX-24 réglages par niveau, réduction à l'export | partie 028 ; table « Export web » |
| EX-25 modification en jeu sans contourner collision ni herbe | §3.32, §3.33 ; l'herbe relit la hauteur (§3.47) |
| EX-26 éteint = rien ; document intact | §3.6 |
| EX-27 semis sans mémoire et sans motif | position du monde → Philox (§3.47) ; Spore 2007 comme art antérieur |
| EX-28 tri par brin sur la carte, occlusion | deuxième phase de `014`, marge au bord (§3.47) |
| EX-29 un dessin indirect par niveau | les brins vont dans les groupes de tramage de `014` (§3.48) |
| EX-30 couverture constante | seuil stable, élargissement, dernier brin fractionnaire (§3.48) |
| EX-31 retour à la couleur du sol | teinte de couvert dans la matière du sol (§3.51) ; prouvé (GDC 2021 et 2026) |
| EX-32 contre-jour réel | classe `thin_foliage` vers le soleil (§3.50) |
| EX-33 ombres reçues et projetées | §3.52 |
| EX-34 interaction indépendante de la cadence | champ de contact daté en temps du monde (§3.34) |
| EX-35 plusieurs espèces | poids d'espèces par entrée de palette (§3.47) |
| EX-36 hauteurs ≥ 16 bits lisibles par la carte | tuiles 16 bits à plage propre (§3.14) |
| EX-37 vent de monde partagé, inclinaison par espèce | §3.43, §3.49 |
| EX-38 le brin | Bézier quadratique, longueur gardée, normale ronde (§3.49) |
| EX-39 rien recalculé sans changement | §3.55 |
| EX-40 chemin portable d'abord | chemins de `RenderPolicy` de `014` ; maillage indirect bloqué sur Apple8 (§3.12) |
| EX-41 profils | valeurs par niveau de rendu, sans mécanisme à part (§3.54) |
| EX-42 plafond de brins | `grass.max_blades` par niveau (partie 028) |
| EX-43 régulateur sans lecture bloquante | §3.55 |
| EX-44 un niveau change aussi lumière et ombres | colonnes par niveau (partie 028) |
| EX-45 espèces réglables | `grass.species.*` (§3.49) |
| EX-46 peinture de densité non destructive | couches de densité par espèce, par tuile (§3.47) |
| EX-47 aperçu des niveaux | `grass.debug.view` |
| EX-48 vent visible | `vegetation.debug.view wind` ; sources de `024` |
| EX-49 avant/après | deux vues, couche de réglages par vue (`R-TV-9`) |
| EX-50 panneau de coût | `grass.stats.read` |
| EX-51 témoin du régulateur | événement `grass.regulating` |
| EX-52 avertissement de plafond | événement `grass.cap_reached` |
| EX-53 pousseur d'essai | `terrain.contact.pusher.*` |
| EX-54 simuler un GPU modeste | niveau de rendu forcé (`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`) et `grass.path = reduced` |
| EX-55 image de référence | mode de référence de `014` §3.19 |
| EX-56 composants, pilotable, fidèle | DEC-265 ; même chemin que le jeu |
| EX-57 lois de taille par espèce | §3.49 |
| EX-58 variations réalistes | §3.49 |
| EX-59 carte de hauteur peinte | couche de facteur de hauteur par espèce (§3.47) |
| EX-60 saison et âge | prouvé (SIGGRAPH 2025) ; §3.49 ; éteint par défaut |
| EX-61 taille indépendante de la distance | invariant écrit et essayé (§3.49) |
| EX-62 interface de la taille | histogramme, brin type (§9, « Dans l'éditeur ») |
| EX-63 un seul test de trou | §3.16 |
| EX-64 semis stable par espèce | compteur Philox par espèce, jamais cumulé (§3.47) |
| EX-65 requêtes de sol complètes | §3.36 |

### 2.3 Questions de la spec (Q-1 à Q-18)

| Question | Réponse | Section |
|---|---|---|
| Q-1 représentation, taille de partie | champ de hauteurs en tuiles de 64 m (cellule de niveau 0), maillage déduit sur la carte ; géométrie posée pour falaises et grottes (DEC-342) | §3.13, §3.21 |
| Q-2 stockage et précision | tuiles R16 à plage propre ; copie 32 bits pour la physique active | §3.14, §3.33 |
| Q-3 mélange sans permutations | carte d'indices 16 bits + mélange par hauteur sur quatre échantillons ; texture virtuelle quand `031` existe | §3.17, §3.25, §3.26 |
| Q-4 éclairage global et ombres lointaines | une seule représentation ; horizon cuit pour le lointain | §3.25, §3.27 |
| Q-5 relier les découpages | DEC-302 (2) : tuile = cellule ; cellules de plantes = mêmes cellules ; 64 m de départ | §3.13, §3.38 |
| Q-6 herbe sur la carte | DEC-299 (2) : option (a) | §3.46 |
| Q-7 forme du vent | vecteur + bruit + tourbillons (`024`), réponse par espèce | §3.43 |
| Q-8 lointain des arbres et de l'herbe | erreur d'écran ; imposteur ré-éclairable ; estampe ; herbe → teinte de couvert | §3.41, §3.42, §3.51 |
| Q-9 ombrer le lointain sans invalider | pose de repos par anneau de cellules ; vent nul = rien ; ombre de couvert | §3.44, §3.52 |
| Q-10 placement : quand, quel graphe | un graphe, un exécuteur, appelé à la cuisson (lourd) ou à l'arrivée (léger) | §3.39 |
| Q-11 modification en jeu, collision | opérations datées ; `physics.heightfield.set` | §3.32, §3.33 |
| Q-12 contenu du fichier | source (base, couches, splines, instances posées, règles) ; tuiles cuites = cache ; 4 octets par échantillon | §3.18 |
| Q-13 plafonds par niveau | budget en ms par étage ; plafonds par niveau | §3.55, partie 028 |
| Q-14 splines | données, rastérisées par tuile | §3.35 |
| Q-15 végétation sur sol changé | herbe : rien à recoller ; arbres : hauteur relative au sol dessiné ; sol creusé en jeu : réglable (DEC-342) | §3.45 |
| Q-16 maillage ou graphes de travail en plus du calcul | chemins de `RenderPolicy` ; adoptés au banc seulement | §3.48 |
| Q-17 part écartée par l'occlusion | mesurée par B-herbe-1 (taux de rejet par test) | partie 029 |
| Q-18 plafonds et portées par niveau | partie 028 (valeurs de départ, à fixer par banc) | §3.54 |

### 2.4 Propositions (relevés de Trillion3D, arbres)

Ce design pèse ces propositions (`11-trillion3d.md`).

| Proposition | Réponse |
|---|---|
| Trillion3D EX-1 à EX-6 (parties, niveau par erreur, fissures, différé, construction, coût proportionnel) | retenues sous notre forme (§3.19, §3.21, §3.24) ; erreur par la règle de `014` pour les plantes ; taille d'écran des mailles pour le sol |
| Trillion3D EX-7 (mélange de couches) | notre mécanisme : indices et mélange par hauteur (§3.25) |
| Trillion3D EX-8, EX-9 (collision en place, trous) | §3.33 ; essais D-7 à D-10 |
| Trillion3D EX-10 (matière par couche, requête de surface) | palette et requête de sol, conçues de nouveau (§3.36) |
| Trillion3D EX-11 (sources de chargement) | sources de `017` et du monde |
| Trillion3D EX-12, EX-13 (point de mesure, rien sans copie) | §3.40 ; module éteint = 0 programme |
| Trillion3D EX-14, EX-15 (pièces d'herbe) | dépassé : herbe sans état |
| Trillion3D EX-16 (millions d'instances) | §3.38 |
| Trillion3D EX-17 (groupe de qualité) | nos valeurs par niveau, mesurées |
| Trillion3D EX-18 (déterministe, hachage par cellule) | §3.39 |
| Trillion3D EX-19 (difficultés → essais) | table « Notions tirées de Trillion3D » de la tête |
| Trillion3D EX-20 (peupler par règles) | conçu de nouveau (§3.39) |
| Trillion3D EX-21 à EX-25 (commandes, réglages, module éteint, document, export) | §9, partie 028, §3.6, §3.18, table « Export web » |
| Trillion3D Q-1 à Q-14 | Q-1 : tuile de 64 m, paquets de 8 × 8 ; Q-2 : participe à l'éclairage ; Q-3 : cellules du monde ; Q-4 : herbe sur la carte ; Q-5 : 65 535 matières, mélange par hauteur ; Q-6 : `wind_at` ; Q-7 : imposteurs ; Q-8 : jamais zéro plante ; Q-9 : 32 bits pour la physique ; Q-10 : l'export dit ce qu'il perd ; Q-11 : 10⁷ instances dans la scène, dessin borné par l'erreur ; Q-12 : bandes d'ombre ; Q-13 : splines en données ; Q-14 : un seul découpage |
| arbres EX-A1 (feuilles en géométrie opaque) | défaut du moteur ; cartes avec découpe en repli (§3.41) |
| arbres EX-A2 (assemblages à deux couches) | plus tard : la géométrie dense de `014` porte l'instanciation de pièces ; non repris ici |
| arbres EX-A3, EX-A4 (représentations sur la carte, un registre) | §3.40, §3.41, §3.38 |
| arbres EX-A5 (vent hiérarchique) | pivots cuits, trois niveaux (§3.43) |
| arbres EX-A6, EX-A7 (transmission, ombres en couches) | §3.44, §3.50 |
| arbres EX-A8, EX-A9 (table d'espèces, taille réelle, variation) | §3.37 ; tailles sourcées, contrôle d'enveloppe |
| arbres EX-A10, EX-A11, EX-A12 (saisons, buissons, interaction) | §3.43 ; buisson = espèce à tiges ; champ de contact |
| arbres EX-A13 (cinéma) | mode de référence de `014` ; rayons en P10 |
| arbres EX-A14, EX-A15 (profils, interface) | valeurs par niveau ; panneau « Plantes » |
| arbres Q-A1 (lointain) | imposteur au départ ; voxels après banc et conseil |
| arbres Q-A2 (variantes par espèce) | `vegetation.species.max_variants`, banc B-arbres-11 |
| arbres Q-A3 (table d'espèces : Tallo, CC BY 4.0) | admise si la licence est relue (CC BY : DEC-335 l'admet pour les données) ; mention dans le manuel |
| arbres Q-A4 (budget commun) | un budget par module, lu ensemble par le panneau (§3.55) |
| arbres Q-A5 (micro-cartes d'opacité) | P10 |
| arbres Q-A6 (brevets transmission, alpha haché) | aucun alpha haché ; transmission par épaisseur, conseil (partie 029, §13.2) |

## 3. Architecture (début)

### 3.1 Ce qui existe déjà et que ce design réutilise

Règle de DEC-323 : ce qui existe se référence et ne se réécrit pas.

| Ce qui existe | Où (fichier et section) | Ce que ce design en prend |
|---|---|---|
| la clé de cellule `CellKey` (64 bits, 6/20/18/20), sa forme textuelle | `crates/t3dd_ecs/src/identity/cell_key.rs` ; `004-monde-entites-et-composants/010-…` §3.22.1 | la clé d'une tuile et d'une cellule de plantes |
| la taille de cellule `world.cell.base_size_m` (64 m) | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.18 (cité par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1) | la taille d'une tuile ; aucun réglage de taille de tuile en plus |
| l'origine de lot `BatchOrigin::Cell`, la projection pure `project_cell` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.2 ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 | l'entrée de l'autorité d'une cellule (collision des troncs, écarts) |
| le document d'écart `t3dd.cell_delta.v1` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 | les opérations du sol et les plantes retirées y sont des champs |
| les positions `f64` (`WorldPosition`), la réduction relative à la caméra | `crates/t3dd_math/src/world.rs` | aucune autre conversion |
| le générateur unique, Philox 4 × 32-10 | `crates/t3dd_math/src/draw.rs` ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 2 | semis de l'herbe, placement, variations ; jamais un second générateur |
| l'identité stable des objets générés | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 (`StableId` = empreinte de graine, clé, règle, rang) | l'identité d'une plante générée |
| la déclaration des réglages (`#[derive(Settings)]`) et des commandes (`#[command_set]`, `#[command]`) | `crates/t3dd_settings_macros`, `crates/t3dd_command_macros` | tous nos réglages et commandes |
| le pas fixe, l'horloge du monde, le sommeil des pistes | `002-boucle-d-image/` | opérations datées, temps du champ de contact |
| l'historique par document, les entrées par tuiles | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (T-EDI-4, sa part) | annulation des traits |
| les sections d'une vue, `SectionHook`, `ViewResources`, `ViewFacts` | `014-rendu-de-la-scene/004-…` §3.9 ; `007-api-publique.md` | toutes nos passes |
| les deux phases, la pyramide, la liste visible, la réserve grossière | `014` §3.10, §3.11, §3.14 | nos sources y écrivent (demande `R-TV-1`) |
| les groupes de tramage et la politique `RenderPolicy` | `014` §3.13 | herbe et feuilles : groupe opaque à deux faces ; aucun groupe neuf |
| le choix du niveau par erreur projetée et sa marge | `014` §3.12 (`render.lod.error_px`, `render.lod.hysteresis`) | le choix entre maillage et imposteur ; aucun seuil en double |
| la vitesse universelle | `014` §3.15 | positions d'avant de nos sources |
| le mode de référence (accumulation) | `014` §3.19 | l'image de référence de l'herbe (EX-55) |
| le format de paquet (≤ 128 triangles, ≤ 256 sommets) | `014` §3.7 ; `t3dd_geometry` | nos paquets de sol (8 × 8 mailles = 128 triangles, 81 sommets) |
| les noyaux de somme préfixe et de tri | `P3-…/333-carte-graphique-noyaux-somme-prefixe-et-tri/` | compactions par niveau |
| la mesure du temps de la carte par passe | `P2-…/010-carte-graphique/` (capacité `timing`) | budgets et régulateur |
| la table GPU des matières, ses identifiants 32 bits, `ShadingClassDecl`, les programmes de matière | `015` §3.16, §3.20 (brouillon) | palette du sol → identifiants de `015` ; classe `thin_foliage` ; programmes `terrain_ground`, `grass_blade` |
| `wind_at` (Slang et processeur), `wetness_at`, la fenêtre météo, les cellules `gust_vortex` | `024` §3.40, §3.41, §3.43 (brouillon) | le vent des plantes ; le sol mouillé par `015` |
| les vues `Shadow`, `shadow_visibility`, la tranche `far` | `024` §3.4, §3.10 (brouillon) | nos sources dans les vues d'ombre ; l'horizon dans la tranche lointaine |
| `ResidencyClient`, `UnitId`, `LevelWish`, `RuntimeKind` | `017` §4 (brouillon) | tuiles, cellules de plantes, imposteurs |
| les sortes de cuisson, `ActionDesc`, la reproductibilité à l'octet | `018` §3.18, §3.25 (brouillon) | sortes `terrain_tile`, `vegetation_cell`, `impostor` |
| `physics.heightfield.set`, `MATERIAL_HOLE` (0xFFFF), `MATERIAL_ID_BITS` (16) | `027` §9 (brouillon) | collision du sol, trou unique |
| les identités de matière physique sur 16 bits | `027`, DEC-334 | champ de l'entrée de palette |
| la grille et le panneau « Qualité » de l'éditeur (`QUALITY_SECTIONS`) | `crates/t3dd_editor/src/panels.rs` | une section « Sol et plantes » |
| les libellés `ModuleTerrain`, `ModuleFoliage`, `QualityFoliage` | `crates/t3dd_editor/src/labels.rs` | renommés vers le module `vegetation` par le lot `terrain-editeur-plantes`, avec la teinte `Foliage` de `crates/t3dd_editor/src/theme.rs` (partie 029, §14) |

### 3.2 Noms neufs, cherchés dans le dépôt

Chaque nom a été cherché le 2026-12-18 dans `crates/` (fichiers `.rs`, `.toml`, `.slang`) et dans `docs/specs/` hors de
ce dossier, par mot entier. Résultat : **aucun** ne nomme déjà une autre chose. Les seules mentions sont le nom
prévu `t3dd_vegetation` (brief `003-chantier-terrain-vegetation.md` ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 réserve le domaine
`vegetation` au même module) et `t3dd_terrain` (même brief) : ce design les prend tels quels.

| Nom neuf | Rôle | Crate |
|---|---|---|
| `t3dd_terrain`, `t3dd_terrain_render`, `t3dd_vegetation`, `t3dd_vegetation_render`, `t3dd_grass` | crates (couche 4) | — |
| `Terrain`, `TerrainSource`, `TerrainPalette`, `PaletteEntry`, `TerrainLayer`, `TerrainSpline`, `TerrainOp` | composants et données du sol | `t3dd_terrain` |
| `HeightTile`, `TileHeader`, `TilePyramid` | format de tuile | `t3dd_terrain` |
| `GroundQuery`, `GroundSample` | requête de sol | `t3dd_terrain` |
| `ContactPusher`, `ContactField` | champ de contact | `t3dd_terrain`, `t3dd_terrain_render` |
| `GeometrySourceDecl` | demandé à `014` (`R-TV-1`), pas défini ici | `t3dd_renderer` |
| `PlantSpecies`, `SpeciesTable`, `PlantRecord`, `PlacementRule`, `ImpostorAtlas`, `StampMap` | végétation | `t3dd_vegetation`, `t3dd_vegetation_render` |
| `GrassSpecies`, `BladeRecord` | herbe | `t3dd_grass` |
| classe `thin_foliage`, programmes `terrain_ground`, `grass_blade`, `impostor_surface` | déclarés par nos modules dans `015` | nos crates |

`InstanceRecord` existe déjà dans `014` (fiche d'instance de 32 octets) : notre fiche de plante s'appelle donc
`PlantRecord`, pour ne pas confondre. `WeatherQueries::wind_at` existe dans `024` : aucun type de vent n'est défini ici.

### 3.3 Qui possède quoi

Une ligne par chose ; une seule colonne « possède ».

| Chose | Possédée par | Ce que ce design en fait |
|---|---|---|
| tuiles de hauteur, pyramide, trous, carte d'indices, palette du sol | **ce design** (`t3dd_terrain`) | — |
| couches d'édition, pinceaux, splines du sol | **ce design** | — |
| opérations datées du sol et leur rastérisation | **ce design** | — |
| requête de sol (hauteur, pente, matière, trou) | **ce design** | `027` y lit, comme le son, l'animation, les particules |
| champ de contact (pousseurs, flexion, coupe, traces) | **ce design** (`t3dd_terrain`) | herbe et buissons le lisent ; `026` peut le lire |
| registre des plantes, espèces, règles de placement, imposteurs, estampe | **ce design** (`t3dd_vegetation`) | — |
| herbe | **ce design** (`t3dd_grass`) | — |
| réponse des plantes au vent (pivots, raideur, distance d'arrêt) | **ce design** | — |
| le champ de vent (tuiles, rafales, tourbillons) | `024` (`t3dd_weather`, DEC-349) | lu par `wind_at` |
| le soleil (direction, diamètre, éclairement), la date | `024` (DEC-349) | lu par la transmission (§3.50), l'horizon (§3.27), les saisons (§3.43) |
| humidité du sol, flaques, neige qui tombe, **accumulation de neige au sol** | `024` (DEC-351) | `015` évalue la matière mouillée ; nous lisons l'épaisseur de neige par la requête de `024` à la résolution du terrain (`R-TV-19`) |
| traces dans la neige, la boue, le sable | **ce design** (champ de contact, palette « déformable ») | creusent la neige lue, sans état de neige ici |
| corps de collision du sol et des troncs | `027` (`t3dd_physics_bodies`) | nous donnons les tuiles et les capsules |
| tampon de visibilité, liste visible, deux phases, groupes, `surface.slang` | `014` | nos sources y écrivent |
| table des matières, classes, programmes | `015` | nous déclarons une classe et trois programmes |
| visibilité d'ombre, tranche lointaine | `024`, `025` | nos sources dans les vues `Shadow` ; l'horizon lu par `024` |
| résidence, budget de lecture | `017` | nos unités |
| cuisson, magasin, reproductibilité | `018` | nos sortes |
| service de cellules, écarts sauvegardés, migration d'un écart | `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (P6) et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | nos fonctions pures et nos champs |
| niveaux de rendu (noms, choix de l'appareil) | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | une valeur par niveau pour chaque réglage |
| eau et rivières | `water` (P6) | la spline marquée « eau » et le lit creusé |
| navigation | P6 (`docs/specs/P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules/005-navigation-maillage-tuiles-chemins-et-liens.md`) | hauteurs, trous, matières par cellule |
| texture virtuelle | `031` (P10) | le sol est un producteur de pages |

### 3.4 Demandes aux autres designs

Une demande s'écrit ici ; le design concerné la prend par une précision de son texte, avec l'accord de son
propriétaire. Aucune ne change une promesse.

| Demande | Design | Ce qui est demandé | Pourquoi |
|---|---|---|---|
| `R-TV-1` | `014` (validé : précision de son texte par son propriétaire) | **les sources de paquets** : (1) une déclaration `GeometrySourceDecl` (nom, nombre de bits de source, fonctions Slang `source_triangle(entry, tri) -> TrianglePositions` et `source_previous_triangle`, `source_surface_key`) ; (2) trois bits de source pris dans l'entrée de la liste visible (l'indice d'instance garde 29 bits, 5,3 × 10⁸ instances) ; (3) deux points d'accroche nommés de la section `Geometry`, `after_phase1_occluders` et `phase2_candidates`, où une source ajoute ses paquets avant le tri par comptage de chaque phase ; (4) la lecture des tables de maillages (plages de paquets et erreur par niveau) ; (5) la règle du niveau de §3.12 publiée en fonction Slang `lod_pick` | une seule image des surfaces, sans G-buffer à part (décision 1) ; aucun second choix de niveau |
| `R-TV-2` | `014` | trois faits ajoutés à l'interrupteur de vue (§3.17) : `terrain_version`, `vegetation_version`, `foliage_animated` ; l'écriture, par une source, de boîtes dans `SceneChangeLog` | D16 : la vue s'éteint quand le sol, les plantes et le vent sont immobiles |
| `R-TV-3` | `015` | la classe `thin_foliage` (traits : diffus, transmission ; extension : épaisseur, couleur de transmission en racine carrée) et les programmes `terrain_ground`, `grass_blade`, `impostor_surface` par `ShadingClassDecl` et §3.20 ; les entrées de la palette du sol sont des matières de sa table | contre-jour réel (EX-32) sans passe à part |
| `R-TV-4` | `024` | (1) `wind_at` inclut l'effet des cellules `gust_vortex` ; (2) un fait processeur « vent nul dans la fenêtre » ; (3) la date (jour de l'année) lisible par commande et en Slang ; (4) le segment lointain de `shadow_visibility` appelle `terrain_horizon_visibility` (§3.27) au-delà de la dernière tranche ; (5) les vues `Shadow` jouent nos sources avec la position de la caméra principale ; (6) une région d'ombre « figée » par source (pose de repos, §3.44) ; (7) l'ombre de couvert de l'herbe lointaine portée par le sol (§3.52) ; (8) le biais de réception suit le plan du triangle (leçon D-13 de Trillion3D) | DEC-342 ; EX-15 ; DEC-299 (1) |
| `R-TV-5` | `017` | aucun changement : nos unités suivent `ResidencyClient` ; trois sortes d'exécution (`terrain_tile`, `vegetation_cell`, `impostor`) | — |
| `R-TV-6` | `018` | quatre sortes de cuisson (`terrain_tile`, `vegetation_cell`, `impostor`, `grass_layer`) branchées par le contrat par type ; classes de déterminisme « octet pour octet » | D10, DEC-328 Q-8 |
| `R-TV-7` | `027` | (1) un champ de hauteurs cuit par cellule active, en 32 bits, depuis nos tuiles ; (2) `physics.heightfield.set` appelé au pas de l'opération ; (3) une forme statique composée par cellule de plantes (capsules de troncs), refaite par commande datée ; (4) l'abattage : un arbre devient un corps | EX-11, EX-25, DEC-342 |
| `R-TV-8` | spec et design « monde ouvert » (P6, inscrits dans `A-FAIRE` par DEC-360 ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`) ; avec la demande D-7 de la spec `029` du code de jeu (migration paresseuse d'un écart de cellule à son premier chargement) ; repli d'ici là : partie 029, §13.1 | le service de cellules appelle `project_terrain_cell` et `project_vegetation_cell` (fonctions pures) ; l'écart d'une cellule porte nos opérations et nos retraits ; un seul découpage (DEC-302 (2)) | T-MON-5, T-MON-15 |
| `R-TV-9` | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | une couche de réglages par vue (EX-49, avant/après) ; nos réglages ont une valeur par niveau | EX-41, EX-49 |
| `R-TV-10` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `026` | le miroir Slang de `t3dd_math::draw` a un seul propriétaire, la bibliothèque Slang du socle ; `026` (qui le prévoyait dans sa crate, lot `particules-noyaux-simulation`) et ce design le lisent ; essai commun `gpu_draw_matches_cpu_draw` au socle (partie 029, §13.3 bis) | un seul générateur (T-MON-7, DEC-351) |
| `R-TV-11` | `026` | lire `terrain_height_at` et le champ de contact (Slang) si un effet le veut ; rien d'autre | particules posées sur le sol |
| `R-TV-12` | `019` animation | lire le sol par `GroundQuery` en lot, un pas de retard (DEC-339) | pieds sur le sol |
| `R-TV-13` | navigation (P6) | lire hauteurs, trous et matières marchables par `nav_geometry(cell)` | EX-12 |
| `R-TV-14` | `020` audio | lire la matière du sol par `GroundQuery` | pas, roues |
| `R-TV-15` | `water` (P6) | lire les splines marquées « eau » et le lit creusé | rivières |
| `R-TV-16` | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, `009-editeur` | héberger trois panneaux et leurs outils de vue ; l'annulation par différences de tuile de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | DEC-063 |
| `R-TV-17` | `031` (P10) | le sol est un producteur de pages : une fonction de composition par page (indices → couleur, normale, rugosité) | T-RND-8 |
| `R-TV-18` | `022` (P10) | nos sources donnent des triangles aux structures de rayons (terrain oui, herbe non) | Q-4 |
| `R-TV-19` | `024` | l'accumulation de neige au sol dans sa météo dès P3, avec une requête et `snow_at` lisibles à la résolution du terrain (partie 029, §13.3 bis) | DEC-351 |
| `R-TV-20` | spec et design « monde ouvert » (P6, DEC-360), **pas encore écrits** ; renvoi suivi en partie 029, §13.3 bis | le service de cellules fait naître les fiches `ObjectPlacement` de nos règles (§3.39) : entité de scène si `interactive`, sinon instance de `014` sans entité ; il les range dans l'écart de cellule | EX-19 (un seul système de placement) ; T-MON-7 |
| `R-TV-21` | `022` (P10) | recevoir, pour les structures de rayons, les triangles du sol déplacé jusqu'à `terrain.displacement.rt_sub_levels` niveaux sous le niveau 0 (§3.25 bis), par la même fonction de triangles que `R-TV-18` | ombres et reflets par rayons sur le même relief que l'image |
