# Animation — 3.27 Les visages … 3.29 Les contrôleurs appris (partie 5)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

### 3.27 Les visages : un module creux séparé (EX-14, EX-28, EX-48, Q-14, Q-19, DEC-180, DEC-339)

Unreal évalue ses visages par une bibliothèque séparée, sans état partagé, vectorisée par plateforme
(bien, spec §13) ; mais elle lit ses contrôles **par nom** (union par image, ou cache fragile, CL-22),
écrit ses sorties en courbes nommées que la suite recopie dans le tableau dense de tous les morphs
(ANI-F20, ANI-F6), et lance des tâches imbriquées hors budget pour ses réseaux (ANI-F31). Un humain
numérique complet y coûte de l'ordre de 700 à 800 os, 710 formes de mélange et 3 à 6 ms de GPU par
personnage (source secondaire, étude 006 §14.5).

**Module `anim_face`** (`t3dd_animation_face`) : une bibliothèque d'algèbre creuse, **séparée des
solveurs** (DEC-339) ; elle partage avec eux les **cases de courbes** (ses contrôles sont des cases) et
l'enveloppe de budget, pas le code.

**Définition cuite** (`FaceAsset`, partagée par tous les visages qui l'emploient) :

| Partie | Forme | Sens |
|--------|-------|------|
| contrôles | cases de courbes (`CurveLane`), bornées entre 0 et 1 à l'écriture | entrées (clip, jeu, visèmes, capture) |
| correspondance d'entrée | table par morceaux cuite (plage, pente, coupure, somme bornée), en CSR | contrôles d'interface → contrôles bruts |
| correctifs | produits de contrôles (combinaisons FACS), poids et plafond | expressions combinées |
| fonctions radiales | noyaux sur la rotation des os pilotes (cou, mâchoire) | correctifs pilotés par la pose |
| os | matrice creuse `contrôles → deltas d'os` (translation, rotation en angle-axe, échelle), en CSR, par niveau (colonnes et lignes limitées au niveau) | mâchoire, yeux, paupières |
| formes | **factorisation creuse quantifiée** `A ≈ B × C` (§ ci-dessous) | déplacements de sommets |
| cartes animées | matrice creuse `contrôles → poids de cartes` | rides, afflux de sang (paramètres de matière) |
| comportements appris | réseau facultatif (module `anim_learned`, §3.29) | correctifs appris |

**Évaluation** (`anim_face_eval`, famille `anim_pose`, par lots de visages qui partagent une
définition) : **seuls les contrôles non nuls coûtent** : la liste des contrôles actifs (au-dessus de
`anim.face.zero_threshold`, défaut 1/1024) est construite par voie, puis chaque étape est un produit
matrice creuse × vecteur creux. Ordre : correspondance d'entrée, correctifs, fonctions radiales,
réseaux appris (si pris), os, formes (poids seulement ; les déplacements sont sur la carte), cartes.
Sorties : deltas d'os ajoutés à la pose locale du lot ; poids de formes **creux** (liste des non nuls)
publiés avec l'échantillon de pose ; poids de cartes en paramètres de matière. Un visage au repos
(aucun contrôle actif, aucun changement) ne coûte qu'une comparaison.

**Les formes, factorisées à la cuisson** : la matrice des formes `A` (3S × N : S formes, N sommets) est
écrite comme le produit de deux matrices creuses `B` (3S × d) et `C` (d × N), quantifiées (8, 10,66
ou 16 bits par valeur, choix à la cuisson par la métrique d'angle moyen entre arêtes). C'est la méthode
publiée par QMF-Blend (Fedotov, Budge, Kavan, SIGGRAPH Asia 2025, ACM, DOI 10.1145/3757377.3763961) :
jusqu'à 100 fois moins d'octets que des formes creuses, 3,2 à 4,6 fois mieux que la décomposition de
peau compressée, calcul jusqu'à 3 fois plus rapide sur un cœur de processeur Arm et 70 % plus rapide
sur GPU que l'état de l'art ; mesures des auteurs sur un Jetson Orin Nano à 15 W, six visages publics
(5 944 à 23 735 sommets, 253 à 319 formes), `d = 200`. **À l'exécution** : `w × B` (lignes de `B`
pondérées par les poids non nuls, en CSR) donne un vecteur de `d` valeurs, puis `× C` (colonnes, CSC)
donne les déplacements : une passe de calcul sur la carte (§3.32), ou deux produits creux sur le CPU
(serveurs, essais). **Ce que la méthode doit prouver chez nous** (`prep-face-qmf`) : octets et µs par
visage, formes creuses simples contre QMF 8, 10,66 et 16 bits, CPU et GPU ; si elle ne gagne pas au-delà
du bruit, les formes creuses simples restent (DEC-103). Le code d'optimisation des auteurs (licence non
lue, étude 007 §15.2) n'est **pas** pris : l'optimiseur (Adam avec projection de parcimonie, terme de
lissage appliqué à l'**erreur** `L(A − BC)`) est écrit à nous dans le cuiseur. **Aucun poids n'est posé
sur des sommets** : la parcimonie garde les plus grandes valeurs sur toute la matrice, sans renfort par
sommet ni par zone ; les rides se jugent à la métrique d'angle entre arêtes et au nombre de non nuls
global, jamais par une priorité de sommets (voie hors de Lucasfilm US 8,786,610 B1).

**Brevet** : Lucasfilm US 8,786,610 B1 (compression par sommets pondérés) vise la pondération de
sommets avant compression ; la factorisation à pertes uniformes ne pose aucun poids de sommet. Le
conseil relit (étude 007 §15.1).

**Les visèmes, cuits** (DEC-180) : à partir de l'audio et d'une transcription, le cuiseur aligne les
phonèmes (alignement forcé par dictionnaire, sans réseau) et écrit une **piste de contrôles** (cases du
visage) dans le clip de parole. Aucun réseau dans le moteur ni dans le cuiseur avant lecture par le
conseil des brevets Samsung US 12,154,204 B2 et US 12,518,455 B2 (étude 007 §15.1 : un modèle appris
dans l'outil de cuisson est aussi couvert). Rhubarb Lip Sync (MIT) sert de **comparateur** du cuiseur.
La voix vers visage apprise est un module éteint (DEC-180, T-ANI-9), jamais d'un seul fabricant comme
défaut (T-NON-18).

**Correspondance d'import** : les captures sur téléphone (52 scores de type ARKit ou MediaPipe) entrent
par une **table de correspondance** vers nos noms de contrôles, cuite à l'import ; les noms d'Apple et
de Google ne sont pas les nôtres (DEC-060).

**Importeur OpenRigLogic, facultatif** (DEC-339, contre la recommandation « comparateur seulement ») :
un importeur du cuiseur (`t3dd_animation_cook`, option de compilation `import_openriglogic`, éteinte par
défaut) lit les fichiers de définition de visage que publie la bibliothèque OpenRigLogic (licence MIT,
dépôt créé le 2026-06-05) et les **convertit** en `FaceAsset` : contrôles, correctifs, os, formes,
cartes. **La licence MIT est relue avant l'écriture de l'importeur** (DEC-339), son avis est gardé avec
l'outil ; aucun nom ni format de cette bibliothèque n'entre dans le moteur (DEC-060) : le moteur ne lit
que `FaceAsset`. La bibliothèque reste aussi un **comparateur de banc** (`prep-face-qmf` : µs et
mémoire par visage).

**Où calculer** (Q-19) : CPU en lots pour les niveaux 0 et 1 ; pour la foule rapprochée (visages au
niveau 2), la carte évalue les **formes** à partir de poids cuits dans le clip de foule (expressions
jouées comme des pistes de contrôles), sans os correctifs évalués à chaque image (étude 007 §15.2 :
« correctifs de pose cuits en morphs creux »).

**Les yeux** : regard (`look_at` limité), saccades (tirées par `t3dd_math::draw` d'après la graine, à
cadence réglée), convergence, paupières qui suivent le regard : opérations de §3.23, classe B ;
l'interface avec le rendu de l'œil (T-RND-24) est un jeu de cases de courbes publiées.

### 3.28 La recherche de mouvement (EX-29, Q-20, Q-31, DEC-180)

Unreal (greffon éteint par défaut) cherche par personnage à chaque mise à jour, espacement nul par
défaut, par force brute ou arbre kd sur quatre composantes principales avec 200 voisins réévalués ; sa
qualité dépend du réglage approximatif (ANI-F21, CL-23) ; ses interactions sérialisent les personnages
d'un îlot (ANI-F34).

**Module `anim_match`** (`t3dd_animation_match`), sous-module éteint par défaut, pour les héros et les
PNJ proches (DEC-180) ; **jamais la foule**.

**La base cuite** (`MatchDatabase`) : pour chaque échantillon des clips choisis (à la cadence du schéma,
défaut 30 Hz, version miroir facultative), un vecteur de **traits** :

| Traits (schéma par défaut) | Valeurs |
|----------------------------|---------|
| position et vitesse des deux pieds (espace de la racine) | 12 |
| vitesse du bassin | 3 |
| trajectoire future à 0,33, 0,66 et 1,0 s : position au sol (2) et direction (2) | 12 |
| **total** | **27** |

C'est le schéma de Clavet (GDC 2016) et de Holden, repris par Traverse (billet du 2026-09-25) ; il est
**réglable** (traits ajoutables : trajectoire passée, phase de pied annotée, distance à un événement),
déclaré dans l'asset du schéma. **Aucune variété de phases** : la recherche sur canaux de phase locaux
est couverte par Electronic Arts US 12,403,400 B2 et US 11,562,523 B1 (étude 007 §15.1) ; les contacts
annotés ne servent jamais de canal de recherche. **Normalisation par bloc** (moyenne par dimension,
écart type moyen du bloc divisé par son poids), cuite dans les valeurs : aucun poids à l'exécution
(choix de Holden et de Traverse, qui expliquent pourquoi une normalisation par dimension gonfle un trait
qui varie peu). Valeurs en **demi-flottants** (`t3dd_math::half`), rangées en SoA par trait.

**La recherche** : exacte, en SIMD, avec deux niveaux de boîtes englobantes (blocs de 16 puis 64
échantillons) et sortie anticipée dès que le coût dépasse le meilleur ; c'est la forme publiée par
Clavet, Bergamin et Holden (« High Performance Motion Matching », GDC 2020 : 901 s → 41 s sur leur banc
jouet, plus de 20 fois plus rapide que la force brute ; 6 µs de recherche par personnage dans leur
système « Choreograph », conçu pour des lots de personnages, recherche toutes les 0,2 s). Elle est
**exacte** (même gagnant qu'une recherche complète, par construction) : pas d'arbre approximatif dont
la qualité change selon la base (CL-23). **Départage par indice** (le plus petit indice gagne à coût
égal) : le résultat ne dépend ni de la largeur SIMD ni de l'ordre des tâches (choix de Traverse pour sa
recherche sur carte). **La pose en cours est le point de départ** : un candidat ne gagne que s'il est
strictement moins cher, moins le biais `anim.match.continue_bias` ; les candidats à moins de
`anim.match.neighbourhood_s` (défaut 0,333 s) du tick en cours sont ignorés.

**Cadence** : famille `anim_match`, `FamilyCadence::Rate(10 Hz)` par défaut (DEC-180 : 5 à 20 Hz), phase
par graine, plus une recherche immédiate quand la manette change brusquement (seuil
`anim.match.urgent_turn_deg`) ou quand le clip arrive à sa fin cherchable. **Par lots** : une tâche
cherche pour plusieurs personnages contre la même base (la base reste dans le cache) ; un nœud par
famille. **Saut** par inertialisation (§3.16). **Résultat** : lu par `anim_pose` **au pas suivant**
(§3.6).

**Coût et nombre** (Q-20) : autant de personnages que le quota de la famille le permet (DEC-171) ; cible
**≤ 10 µs par recherche et par personnage** sur une base d'une heure à 30 Hz (108 000 échantillons,
27 traits), **à mesurer** par `prep-mm-recherche` (arbre kd, force brute SIMD, boîtes à deux niveaux,
GPU) ; à 10 Hz, cela fait ≤ 0,8 µs de recherche par personnage et par pas à 120 Hz. Mémoire de la base :
108 000 × 27 × 2 octets = 5,8 Mo de traits (calcul), plus les boîtes.

**Version GPU déclarée** (DEC-173) : pour les PNJ du niveau 1, la même recherche existe en Slang (une
cellule de travail par personnage, réduction par vagues puis mémoire partagée, départage par indice :
forme décrite par Traverse, 250 personnages entre 0,18 et 0,36 ms par contexte de commandes, mesure de
débogage sur Apple M4, billet du 2026-09-25) ; son résultat arrive **au pas suivant**, jamais relu dans
l'image ; jamais pour la classe A.

**Classe** : B par défaut. Si un projet fait piloter la classe A par la recherche (rare), le mode
`anim.match.authoritative` force la recherche CPU, les maths déterministes et le départage par indice
(étude 004 §3.12).

**Plusieurs rôles** (Q-31, EX-50) : **après la première version** (DEC-335). La forme est réservée : une
interaction est un **lot à part** qui contient tous ses participants, nourri par messages ; jamais une
barrière entre lots (ANI-F34).

**Données de mouvement** (DEC-178, DEC-339) : bases admises : 100STYLE (CC BY 4.0, Zenodo 2022-05-04),
CMU (inclusion dans un produit vendu permise, revente interdite) et ACCAD (CC BY 3.0, à relire à la
source) ; chacune avec sa mention dans le manuel ; **jamais redistribuées brutes** : le cuiseur les
transforme en clips compressés du produit ; licence relue avant usage. LAFAN1, AMASS, BONES-SEED et les
données d'AI4Animation sont écartées (T-NON-17).

### 3.29 Les contrôleurs appris : l'interface d'inférence par lots dès P6 (DEC-339)

Unreal 5.8 livre un greffon **expérimental** de contrôleurs appris : environ 1 ms de CPU par personnage
et par image au meilleur niveau, 200 µs au plus bas, poids de 15 à 20 Mo partagés (étude 006 §14.5,
lue en traduction automatique : chiffre à prendre avec réserve).

**Ce que P6 livre** (module `anim_learned`, éteint) : **l'interface et son repli processeur** ; les
modèles arrivent avec P8 (DEC-180, DEC-339).

| Pièce | Forme |
|-------|-------|
| `BatchedNetwork` | poids partagés (fichier cuit : en-tête, couches pleines, activations, échelles), exécuté sur un **lot de N personnages** : chaque couche devient un produit matrice × matrice (N colonnes) au lieu de N produits matrice × vecteur |
| chemin CPU | Rust, séries SIMD de `t3dd_math` sur des tuiles de la matrice des poids ; aucune bibliothèque d'inférence dans le jeu |
| chemin GPU | **accordé par `032`** (§13.3 bis de sa partie 017 : module Slang commun `t3dd_matmul.slang`, lot L13 de 032) ; tant que ce lot n'est pas fusionné, le chemin CPU sert seul et le chemin GPU est bloqué et visible ; cible : les trois chemins de produit de matrices de `032-image-temporelle-et-montee-en-resolution` §3.33 (`matrix` par matrices coopératives, `vector`, repli), écrits une fois et partagés (demande, §13.3) ; résultat au pas suivant |
| `LearnedController` | un contrôleur : entrées (traits comme §3.28, trajectoire), sortie (pose locale du lot, ou choix d'échantillon pour l'apprentissage de recherche), niveaux de réseaux par distance, programme de repli déclaré |
| budget | nœuds enfants du nœud de famille `anim_pose` (`ordonnanceur.md` §3.7), comptés dans son budget (EX-48) |
| classe | **toujours B** : un réseau en virgule flottante n'est pas identique entre CPU, GPU et architectures (étude 004 §3.4) |

**Première forme visée** : l'apprentissage de la recherche de mouvement (Holden, Kanoun, Perepichka,
Popa, SIGGRAPH 2020), **à décodeur unique** : 213,53 µs de CPU par pas et 12,40 Mo de poids en réseaux
pleins sur un i9-11900K à un fil (MIG 2023, Kleanthous et Martini, tableau de comparaison) : déjà 4,7
fois moins que le meilleur niveau du greffon d'Unreal, avant tout lot. **Pas de mélange d'experts
épars** : la demande de brevet Tencent US 2026/0260388 A1 couvre un décodeur qui route vers plusieurs
sous-réseaux puis combine (étude 007 §15.1) ; nous gardons un seul décodeur à poids partagés.
**Ce que le lot change** est **à mesurer** (`prep-anim-appris-lot` : µs par personnage à 1, 64 et 1 024
par lot, CPU SIMD et GPU) : aucun chiffre publié ne le mesure pour des contrôleurs de jeu.

**Données** : bases de DEC-178 et DEC-339, clips du projet ; jamais LAFAN1 (CC BY-NC-ND). **Jamais une
dépendance fermée** (MotionBricks : licences contradictoires, GPU d'un seul fabricant, T-NON-18).

### 3.29.1 Essais de cette partie

| Essai | Ce qu'il vérifie |
|-------|------------------|
| `face_at_rest_costs_one_compare` | un visage sans contrôle actif ni changement ne fait aucun produit |
| `face_reads_no_name` | l'évaluation n'appelle aucune fonction de nom |
| `face_sparse_equals_dense_reference` | le produit creux égale un produit dense de référence, à l'arrondi près |
| `qmf_reconstruction_within_cook_error` | la reconstruction des formes reste sous l'erreur choisie à la cuisson |
| `visemes_cooked_without_network` | le cuiseur produit la piste de contrôles sans réseau |
| `openriglogic_import_off_by_default` | sans l'option, le cuiseur n'a pas l'importeur |
| `match_is_exact` | même gagnant que la force brute sur 10⁵ requêtes tirées |
| `match_tie_breaks_by_index` | à coût égal, le plus petit indice gagne, quelle que soit la largeur SIMD |
| `match_result_used_next_step` | le choix d'un pas est lu au pas suivant |
| `match_never_for_crowd` | un personnage au niveau 2 n'est jamais servi |
| `learned_batch_equals_single` | une inférence par lot donne les mêmes sorties qu'une par personnage (à l'arrondi du chemin) |
| `learned_falls_back_when_module_off` | module éteint : programme de repli |
| `nested_work_counts_in_family_budget` | les enfants du nœud comptent dans la durée de la famille |

### 3.29.2 Les formats cuits de cette partie

Tous en tableaux `Pod` alignés sur 16 octets, en-tête versionné, lus sans désérialisation (D13) ; une
version inconnue est refusée au chargement avec son numéro (`anim.format_version_unknown`).

**`FaceAsset`** :

| Champ | Type | Sens |
|-------|------|------|
| `version` | `u16` | `FACE_FORMAT_VERSION` |
| `control_count` | `u16` | nombre de contrôles (cases) |
| `lod_count` | `u8` | niveaux du visage |
| `control_lanes` | `[u16; control_count]` | case de courbe de chaque contrôle, pour le squelette de la définition |
| `input_map` | CSR : `row_starts [u32]`, `cols [u16]`, `segments [Segment]` | correspondance par morceaux (plage, pente, coupure) |
| `correctives` | `[Corrective]` : contrôles multipliés (4 au plus), poids, plafond | combinaisons |
| `rbf` | noyaux : os pilote (`u16`), centres (`Quat`), poids par sortie (CSR) | correctifs par la pose |
| `joints` | par niveau : CSR `controls → (bone u16, channel u8)`, valeurs `f32` ou demi-flottants | deltas d'os |
| `shapes_b` | CSR quantifié : comptes de non nuls par ligne (`u8`), colonnes (`u8`, `d ≤ 255`), valeurs (`Q` bits), `min`, `max`, `Q` | première matrice |
| `shapes_c` | CSC quantifié, même forme | seconde matrice |
| `maps` | CSR `controls → map` | cartes animées |
| `learned` | référence facultative vers un `BatchedNetwork` | comportements appris |

Les comptes « non nuls par ligne en `u8` » et les index de colonnes en `u8` viennent de la forme publiée
par QMF-Blend (`N + 3S + K` octets d'index pour N sommets, S formes et K valeurs non nulles) ; `d` est
donc au plus 255 (invariant de structure, constante nommée `FACE_FACTOR_MAX`).

**`MatchDatabase`** :

| Champ | Type | Sens |
|-------|------|------|
| `version` | `u16` | `MATCH_FORMAT_VERSION` |
| `schema` | référence | schéma de traits (liste de traits, os, instants, poids de bloc) |
| `rate` | `Rate` | cadence d'échantillonnage du schéma |
| `sample_count` | `u32` | nombre d'échantillons |
| `features` | `[u16]` en SoA : trait par trait, échantillons contigus (demi-flottants normalisés) | la matrice des traits |
| `mean`, `scale` | `[f32; dimensions]` | normalisation (pour la requête) |
| `boxes_small`, `boxes_large` | min et max par trait, par bloc de 16 et de 64 | élagage |
| `sample_source` | `[(clip u16, tick u32)]` | d'où vient chaque échantillon |
| `cuttable` | `BitSet` | échantillons où un saut est permis (hors fins de clips, fenêtres interdites) |
| `mirror` | drapeau | la moitié haute de la base est la version miroir |

**`BatchedNetwork`** :

| Champ | Type | Sens |
|-------|------|------|
| `version` | `u16` | `NETWORK_FORMAT_VERSION` |
| `layer_count` | `u16` | nombre de couches |
| `layers` | `[LayerHeader]` : entrées, sorties, activation (`relu`, `elu`, `tanh`, linéaire), décalage des poids | forme |
| `weights` | `f16` ou `i8` avec une échelle `f32` par canal de sortie, alignés sur 16 octets par couche | poids |
| `input_norm`, `output_norm` | moyennes et échelles `f32` | normalisation |
| `levels` | `[(couche de sortie anticipée, distance minimale)]` | réseaux plus petits au loin |

Les poids en entiers de 8 bits avec une échelle par canal sont la forme que `032` §3.34 retient pour son
réseau ; le fichier est différent (couches pleines ici, convolutions là), le chemin de produit sur la
carte est le même (§3.29).

### 3.29.3 Ce que chacun de ces modules coûte quand il n'est pas pris

| Module | Code dans le jeu livré | Systèmes dans le pas | Passes | Réglages et commandes |
|--------|------------------------|----------------------|--------|-----------------------|
| `anim_face` non pris | aucun (crate non liée) | aucun | aucune passe de formes | aucun `anim.face.*` |
| `anim_match` non pris | aucun | aucun | aucune | aucun `anim.match.*` |
| `anim_learned` non pris | aucun | aucun | aucune | aucun `anim.learned.*` |

Pris mais éteints en marche : leurs familles ont un plan nul (une comparaison par pas) ; aucune passe.
Les essais `off_module_declares_nothing` couvrent les trois.

### 3.29.4 Cibles chiffrées de cette partie (toutes à mesurer)

| Mesure | Cible | Chiffre publié qui la fonde | Banc |
|--------|-------|-----------------------------|------|
| µs CPU par visage de héros au repos | ≤ 0,1 µs (une comparaison) | — (conséquence de la forme creuse) | `prep-face-qmf` |
| µs CPU par visage de héros qui parle (30 contrôles actifs) | ≤ 20 µs | QMF-Blend : jusqu'à 3 fois plus rapide que l'état de l'art sur un cœur Arm à 15 W | `prep-face-qmf` |
| octets des formes d'un visage de 300 formes et 20 000 sommets | ≤ 1/3 de la meilleure décomposition | QMF-Blend : 3,2 à 4,6 fois mieux que CSFB | `prep-face-qmf` |
| µs par recherche de mouvement, base d'une heure à 30 Hz | ≤ 10 µs | Choreograph : 6 µs de recherche par personnage (GDC 2020) | `prep-mm-recherche` |
| mémoire de la base d'une heure, 27 traits | ≤ 8 Mo | calcul : 5,8 Mo de traits en demi-flottants | `prep-mm-recherche` |
| µs CPU par personnage, apprentissage de recherche, lot de 64 | ≤ 1/4 du coût sans lot | aucun chiffre publié pour des lots de contrôleurs de jeu | `prep-anim-appris-lot` |

### 3.29.5 Ce qui reste un pari

- La factorisation des formes doit battre des formes creuses simples **sur notre machine et sur une
  carte de bureau** : les chiffres publiés viennent d'un Jetson Orin Nano.
- La recherche exacte à boîtes doit tenir dix microsecondes sur une base de production ; une base de
  plusieurs heures peut demander l'apprentissage de la recherche (P8).
- Le gain du lot d'inférence n'est publié par personne pour des contrôleurs de personnage.
- Les visèmes sans réseau doivent rester crédibles face à un modèle appris ; un test d'écoute et de
  regard en décide, avec la lecture des brevets par le conseil.
- Les bases admises (100STYLE, CMU, ACCAD) suffisent-elles à une locomotion de héros sans capture à
  nous ? DEC-178 l'a voulu ainsi ; le banc de qualité de la recherche (coût moyen du saut, glissement)
  le dira.
