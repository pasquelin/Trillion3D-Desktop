# Étude du rendu : lumière, géométrie, ciel (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-138 point 4, DEC-140), écrite avant P2. Elle réunit
trois rapports : la lumière (indirecte, ombres, occlusion, reflets, HDR), la géométrie
(niveaux de détail, HLOD, géométrie virtualisée, végétation) et le ciel (atmosphère, nuages,
brouillard, météo). Elle dit ce que P1, P2 et P3 doivent prévoir dès maintenant, et elle sert
d'entrée à P3c, P4, P6c et P10.


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-2-l-etat-de-l-art.md](etude-rendu/03-01-2-l-etat-de-l-art.md) | 381 | 2. L'état de l'art … 2.1 La lumière |
| [03-02-p1-2-2-la-geometrie.md](etude-rendu/03-02-p1-2-2-la-geometrie.md) | 351 | 2.2 La géométrie … 2.2.13 Comment la géométrie monte sur une machine plus puissante (DEC-141) |
| [03-02-p2-2-3-le-ciel-l-atmosphere-et-la-meteo.md](etude-rendu/03-02-p2-2-3-le-ciel-l-atmosphere-et-la-meteo.md) | 401 | 2.3 Le ciel, l'atmosphère et la météo … 2.4 Les tables de chemins (DEC-142) |
| [04-01-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-rendu/04-01-3-ce-qui-fera-de-nous-les-meilleurs.md) | 83 | 3. Ce qui fera de nous les meilleurs … 3.3 Techniques à la mode qui ne conviennent pas, et pourquoi |

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt, dont le
  lien ou le titre est donné ;
- **inférence** : mon raisonnement à partir de sources, pour notre moteur ; à confirmer par un
  banc ;
- **non vérifié** : lu dans un résumé, connu de mémoire, page inaccessible, ou introuvable.
  À traiter comme une piste, jamais comme un fait. Un « non vérifié » reste « non vérifié »
  même quand il paraît plausible.

Règle sur les chiffres : **aucun chiffre ci-dessous n'a été mesuré sur notre moteur, ni sur le
M2 Max.** Les chiffres publiés viennent d'autres machines, nommées chaque fois. Les chiffres
du moteur web (Trillion3D) sont ceux de ce moteur, sous WebGPU : ils servent d'indice, pas de
budget. Tout chiffre à nous viendra d'un banc de `bench/`, avec la machine, la commande et le
commit. L'app de référence n'est nommé que pour comparer : rien de son code, de ses noms ni de ses
valeurs n'entre dans une recommandation (DEC-071).

Date de la recherche : 2026-11-18. Ce qui est récent et ce qui est dépassé est dit au fil du
texte.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Les décisions qui cadrent l'étude

| Décision | Ce qu'elle impose à cette étude |
|----------|---------------------------------|
| DEC-069 | Le moteur rend plus d'images par seconde que l'app de référence, pour une image plus belle. Ce que l'app de référence atteint est le minimum. |
| DEC-071 | Rien n'est repris de l'app de référence ni de ce que Trillion3D tient de l'app de référence. Les simplificateurs, les valeurs et les noms sont à nous. |
| DEC-130 | Tout gain lisible compte, il n'y a pas de seuil de 10 %. Les candidats se départagent par un banc, au-delà du bruit. |
| DEC-138 (1) | P3c conçoit une lumière indirecte dynamique **sans rayons matériels** (sondes, passes à l'écran), l'occlusion ambiante et les reflets. C'est le chemin principal de la machine de référence. P10 garde le niveau à rayons et dit ce qu'il remplace. Le précalcul reste une option pour les appareils modestes et le web. |
| DEC-138 (2) | Niveaux de détail classiques et simplificateur à nous, au cook (P4). Niveaux de détail pour ce que la géométrie virtualisée ne prend pas (personnages animés, transparence, feuillage). P10 dit comment la géométrie virtualisée traite feuillage, objets animés et relief ajouté. |
| DEC-138 (3) | Un moteur de ciel (`ciel-et-atmosphere.md`, P3c) qui fait au moins tout ce que fait Trillion3D, en plus puissant et moins cher, avec des options de réalisme poussé, chacune un réglage par niveau de rendu (T-REG-2). Rien n'est recalculé quand le ciel ne change pas (D16). |
| DEC-139 | Terrain, végétation (P6c) et particules (P6b) ont leur chantier. |
| DEC-141 | La machine de référence est un **plancher, jamais un plafond**. Chaque design dit comment son système monte avec la machine. Il y a un niveau sans plafond. Le niveau des rayons (P10) est le chemin principal là où le matériel les accélère. Ce qui ne s'exécute pas ici s'écrit « conçu sans être mesuré ». |

### 1.2 La question

> Pour la lumière, la géométrie et le ciel, quelle combinaison de techniques, sur la machine de
> référence (MacBook Pro M2 Max, Metal), bat de l'app de référence en vitesse et en beauté, laisse la porte
> ouverte aux machines bien plus puissantes, et qu'est-ce que P1, P2 et P3 doivent prévoir
> pour que ce choix ne soit pas fermé par erreur avant d'être mesuré ?

La réponse en une phrase : **un chemin principal sans rayons matériels, qui ne refait rien
quand rien ne change, bâti sur une seule représentation de la scène (des paquets de 128
triangles) ; des mesures sur le M2 Max avant de figer les formats ; et pour chaque système une
règle de montée vers les machines de pointe.**

---

## 2. L'état de l'art
[03-01-2-l-etat-de-l-art.md](etude-rendu/03-01-2-l-etat-de-l-art.md)
### 2.0 Ce que sait faire la machine de référence
[03-01-2-l-etat-de-l-art.md](etude-rendu/03-01-2-l-etat-de-l-art.md)
### 2.1 La lumière
[03-01-2-l-etat-de-l-art.md](etude-rendu/03-01-2-l-etat-de-l-art.md)
### 2.2 La géométrie
[03-02-p1-2-2-la-geometrie.md](etude-rendu/03-02-p1-2-2-la-geometrie.md)
### 2.3 Le ciel, l'atmosphère et la météo
[03-02-p1-2-2-la-geometrie.md](etude-rendu/03-02-p1-2-2-la-geometrie.md)
### 2.4 Les tables de chemins (DEC-142)
[03-02-p1-2-2-la-geometrie.md](etude-rendu/03-02-p1-2-2-la-geometrie.md)
## 3. Ce qui fera de nous les meilleurs
[04-01-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-rendu/04-01-3-ce-qui-fera-de-nous-les-meilleurs.md)
### 3.1 La combinaison d'ensemble
[04-01-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-rendu/04-01-3-ce-qui-fera-de-nous-les-meilleurs.md)
### 3.2 Les dix recommandations les plus importantes, tous sujets confondus
[04-01-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-rendu/04-01-3-ce-qui-fera-de-nous-les-meilleurs.md)
### 3.3 Techniques à la mode qui ne conviennent pas, et pourquoi
[04-01-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-rendu/04-01-3-ce-qui-fera-de-nous-les-meilleurs.md)
## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

Une seule liste, pour P1, P2 et P3. Les designs de P1 existent dans `docs/design/` ; ceux de P2 et
P3 ne sont pas encore écrits. Pour un design déjà validé, la prévision passe par un **amendement**
(section 15 du design) ; pour un design à écrire, par la section « Architecture » (§ 3) ou
« Écarts, risques, questions ouvertes » (§ 13). La section de chaque design est donnée à titre de
point de départ : l'architecte la précise.

### 4.1 P1 (cœur)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Marqueurs de changement** : un compteur de version (ou drapeau « sale ») par objet, par lumière, par matériau, lisible par le GPU, pour que lumière, géométrie et ciel sachent ce qui a changé sans parcourir la scène (EX-2) | `ecs.md` § 3 (composants de transformation, lumière, matériau) | lumière, géométrie |
| **Identité stable** : handles générationnels lisibles par le GPU, **identifiant d'instance et de matériau tenant sur 32 bits** (écriture de visibilité) | `ecs.md` § 3, `scene.md` | lumière, géométrie |
| **Réglages déclarés par niveau de rendu**, avec défauts, appliqués à chaud : famille GI (budgets de rayons, vitesse de mise à jour, seuil de convergence, rugosité limite des reflets), famille géométrie (taille de paquet, seuil d'erreur en pixels, seuil logiciel/matériel, vues d'impostor, durée du fondu, hystérésis), famille `ciel` (§ 2.3.9) | `reglages.md` § 3 | tous |
| **Seuils de changement déclarés** : un module dit « je ne me refais que si cette valeur a bougé de plus que ce seuil » ; sans cela D16 est inapplicable | `reglages.md` § 3 | ciel, lumière |
| **Horloge du monde** distincte du temps réel et du temps de jeu (date, heure, lieu, vitesse), écrite par commande | `frame.md` § 3 (temps), `scene.md` | ciel |
| **État de météo** comme ressource de monde, avec ses réglages et ses commandes | `scene.md` ; `reglages.md` § 3 | ciel |
| **Précision** : soleil et lune en double précision, le reste en simple précision relative à la caméra (monde ouvert) | `core.md` § 3 (maths), `ecs.md` | ciel |
| **Tampons de travail extensibles avec compteur de débordement lisible**, pour ne pas répéter NAN-F6 | `core.md`, `frame.md` § 6 (mémoire) | géométrie |
| **File d'E/S asynchrone avec priorité** et **budget de mémoire GPU lu sur la machine** (le streaming de pages en dépend) | `core.md`, `ordonnanceur.md` § 3 ; P4 `io-et-streaming.md` | géométrie |
| **Commandes** (règle 3) : lire/écrire les budgets, figer et vider les caches, lire l'état de convergence et le nombre de sondes actives, déclencher une mise à jour complète, lire le nombre de paquets visibles, forcer un niveau, afficher les paquets, désactiver chaque élimination, avancer l'horloge, changer la météo | `commandes.md` § 9 | tous |
| **Module à choisir** (DEC-101) : GI, nuages, géométrie virtualisée, météo sont des modules qui, éteints, ne coûtent rien | `workspace.md`, `reglages.md` | tous |

### 4.2 P2 (GPU, graphe de rendu, présentation)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Capacités déclarées à l'initialisation, choix du chemin d'après elles (jamais d'après un nom de machine), chemin forçable par commande et par réglage, fonction bloquée visible avec sa raison (DEC-142)** : rayons en calcul (Apple6), accélération matérielle (Apple9), mesh shaders (Apple7), dessin de mesh indirect (Apple9), atomiques 64 bits (Apple8 macOS), MetalFX débruitant ; **chaque chemin a un repli** ; limites des mesh shaders interrogées sur l'appareil, jamais supposées | `gpu.md` § 3 | tous |
| **Passes de calcul asynchrones** et ressources transitoires dans le graphe : mise à jour des sondes et capture du ciel en parallèle de la passe graphique (le backend Metal de l'app de référence n'avait pas l'asynchrone pour le matériel, LUM-F9 : à tester chez nous) | `render-graph.md` § 3 | lumière, ciel |
| **Ressources persistantes entre images** (historiques, caches, tables du ciel, historiques de nuages et de brouillard avec la matrice de caméra précédente) gérées par le graphe, avec détection d'une taille qui change **sans reconstruction totale** (EX-4) | `render-graph.md` § 3 | tous |
| **Séparation des passes de rayons et de mesh shaders** (note 6 d'Apple) | `render-graph.md` § 3 | géométrie, lumière |
| **Lectures GPU vers CPU sans attente** : file de retours bornée (EX-10) ; lire l'exposition ou le ciel avec quelques images de retard | `gpu.md` § 3 | tous |
| **Formats** : flottant 16 bits, cibles assez larges pour la lumière (Q-8), textures 3D et tableaux de textures (froxels, tables du ciel) avec échantillonnage filtré, **texture 64 bits pour la visibilité** (`RG32Uint` vue en `ulong`) | `gpu.md` § 3 | tous |
| **Espace de couleur étendu sur la couche d'affichage** (format flottant 16 bits, drapeau EDR, lecture de la crête) | `presentation.md` § 3 | lumière |
| **Barrières déclarées par le graphe** (D8), **zéro allocation par frame** (D4), **compilation de shaders hors ligne et par module** sans permutation de matériau pour la GI (C-3) | `render-graph.md`, `shaders-et-pipelines.md` | tous |
| **Compteurs GPU par passe**, pour que chaque coût soit publié | `gpu.md`, `render-graph.md` | tous |

### 4.3 P3 (renderer)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Interface de dessin à deux voies** (mesh shaders avec élimination par object shader, calcul + dessin indirect) avec arguments de dessin écrits dans un tampon, pour que la voie indirecte M3+ (écrite, DEC-142) lise les mêmes arguments | `renderer.md` § 3 | géométrie |
| **Format de meshlet figé tôt** : positions quantifiées par paquet, index 8 bits, bornes (sphère, cône), niveau, erreur propre et erreur du parent **déjà dans l'en-tête** même si le DAG n'existe qu'en P10, identifiants de groupe et de page réservés ; **le même format sert aux rayons** (EX-6) ; pas de maillage de repli différent | `renderer.md` § 3 ; P4 `assets.md` | géométrie, lumière |
| **Visibility buffer 64 bits dès P3** (macOS), pas 32 ; **binning de matériaux** ; table de matériaux et identifiant de matériau par triangle assez haut (battre la limite de 64 par maillage de l'app de référence) | `renderer.md` § 3, `eclairage.md` § 3 | géométrie |
| **Visibility buffer riche** : relire en un accès normale, albédo, rugosité, métal, émission, vitesse, profondeur après la passe de matière (T-RND-3) | `renderer.md`, `eclairage.md` | lumière |
| **Traversée par niveaux** dès la forme des passes (pas de threads persistants) | `renderer.md` § 3 | géométrie |
| **Champ « déformé après coup » et borne de déplacement** sur les paquets déformables, même vides au début | `renderer.md` § 3 | géométrie |
| **Mécanisme de transition de niveau** (fondu tramé réglable) dans le matériau et la passe de dessin, même non utilisé tout de suite ; **pas de MSAA** : lissage temporel et masque de réactivité pour les transitions | `renderer.md`, `upscaling.md` § 3 | géométrie |
| **Tampon de données de débruitage** (albédo, normales, rugosité, profondeur, vecteurs) séparé de la lumière bruitée ; upscaler conçu pour recevoir un débruiteur joint (T-RND-19) | `upscaling.md` § 3 | lumière |
| **Vecteurs de mouvement exacts**, y compris pour les objets déformés (personnages), et vitesse apparente du ciel pour la reconstruction temporelle | `upscaling.md`, `renderer.md` | lumière, ciel |
| **Pré-exposition explicite** : toute lumière écrite est multipliée par une valeur connue du CPU, historiques recalés quand elle change (D-33 du moteur web) ; **à décider : lumière stockée sans exposition (préférable)** | `eclairage.md` § 3 | lumière, ciel |
| **Deux niveaux de jitter** : la GI lit au pixel d'origine, pas au pixel décalé (D-25 du moteur web) | `upscaling.md`, `eclairage.md` | lumière |
| **Éclairage par grappes** qui fournit une liste de lumières lisible aussi par la GI ; **un seul point d'entrée « lumière du ciel »** avec indicateur de version, entrée « ciel » séparée de l'entrée « soleil » pour les sondes | `eclairage.md` § 3 | lumière, ciel |
| **Place du ciel et du brouillard dans la frame** : nuages et brouillard lisent la profondeur (après les opaques), sont composés avant la transparence ; la perspective aérienne s'applique aux opaques en une lecture ; deux tampons d'historique de nuages et de brouillard ; place réservée pour une carte d'ombre légère de nuages et une carte « dessus » (abri sous toit) | `renderer.md` § 3 | ciel |
| **Niveaux de rendu** : la GI comme groupe de réglages à part, une famille `ciel`, un niveau sans plafond, ce qui est réduit à l'export web déclaré | `niveaux-de-rendu.md` § 3 | tous |
| **Surface éclairable** : un identifiant stable de carte ou de région par objet seulement si le cache de surface est retenu | `eclairage.md` | lumière |

---

## 5. Où le reste se range dans le plan, chantier par chantier

| Chantier | Ce que l'étude lui range |
|---|---|
| **P1** | § 4.1. |
| **P2** | § 4.2 ; **les bancs de préparation de § 6** (géométrie sur M2 Max, avant de figer les designs). |
| **P3** | § 4.3. Culling à deux passes avec HZB, visibility buffer, binning, éclairage par grappes, niveaux de rendu, upscaler. Rien de la GI ne s'y écrit. Chaque design tient sa table de chemins (§ 2.4, DEC-142). |
| **P3c** | `lumiere-indirecte.md` (sondes mises à jour dans le temps, convergence et arrêt, interface commune avec le précalcul, AO GTAO, reflets de base, commandes : nombre de sondes actives, état de convergence, budget de rayons, figer, vider, vue de diagnostic) ; `ciel-et-atmosphere.md` (§ 2.3 ; le banc `bench/image-complete` mesure le coût de chaque passe quand rien ne change, d'une heure du jour qui avance, d'un changement de couverture, par niveau) ; `ombres.md` (un seul calcul d'ombre partagé avec la GI, ombres de contact) ; `image-finale.md` (HDR, exposition, tonalité). C-11 sur scènes d'extérieur (ciel clair, crépuscule, couvert, brouillard) comparées à un tracé de chemin de référence. |
| **P3b** | Panneaux météo, horloge et carte du ciel. |
| **P4** | `assets.md` : indexation, cache de sommets, ordre, quantification, codecs, **LOD classiques par simplificateur à nous**, HLOD par cellule à clé de contenu et par simplification, impostors, **mémoire de pointe de construction bornée** (NAN-F11). `io-et-streaming.md` : streaming par pages avec priorité, éviction des pages racines. |
| **P6** | HLOD par cellule (bascule par erreur projetée), état de météo, cycle jour/nuit lié à l'horloge du monde, vent partagé avec la physique et l'audio, zones de météo, pluie et surfaces mouillées dans les matières du monde. |
| **P6b** | Personnages animés en LOD classique (3 à 5 LOD, LOD de morphs, simplification qui protège les zones de déformation) ; particules : pluie et neige éclairées avec ombres. |
| **P6c** | `terrain.md` : jointures sans fissure (bords verrouillés), atmosphère de grande distance, brouillard de vallée, ombre des nuages sur le terrain. `vegetation.md` : pièces instanciées, enveloppes à couverture conservée, impostors, LOD d'herbe par densité, vent par os ou par champ de vent, neige et humidité sur la végétation. |
| **P8b** | Export web : atmosphère, soleil, nuages et brouillard par paramètres nommés (`trillion3d-export-web.md` l.146, EX-11) ; chaque option avancée déclare son repli web ; précalcul de lumière comme fournisseur de sondes cuites. |
| **P10** | Géométrie virtualisée (DAG à bords verrouillés, erreur cumulée en 32 bits, rastérisation logicielle sous un seuil de taille, streaming par pages, traversée par niveaux, objets animés en classique tant que la déformation n'est pas bornée, feuillage et relief ajouté) ; rayons matériels (étage optionnel sur M2 Max, chemin principal sur Apple9 et NVIDIA/AMD, « ce que P10 remplace ») ; ReSTIR (après avis sur les brevets) ; débruitage (MetalFX ou le nôtre) ; chemin tracé de référence hors temps réel (T-RND-18) ; nuages de niveau cinématique et sans plafond, ciel éclairé par rayons, grande échelle. |

---

## 6. Les bancs de préparation à écrire avant de choisir (machine de référence)

Une seule liste. Chaque banc mesure sur le M2 Max, publie la machine, la commande et le commit,
et ne tourne jamais en même temps qu'un autre. Chaque banc dit ce que sa mesure décide. Aucun
chiffre ci-dessous n'est une mesure : ce sont des questions.

| N° | Banc | Ce qu'il mesure | Ce qu'il décide | Pour |
|---|---|---|---|---|
| B1 | **Mesh shaders ou calcul + dessin indirect** | mêmes données, même élimination, temps GPU de chaque voie, pour 1, 10 et 100 millions de triangles ; limites réelles des mesh shaders interrogées sur l'appareil (groupes max, taille de la charge utile, sommets/triangles par groupe) | l'interface à deux voies, quelle voie par défaut | P3 |
| B2 | **Rastérisation logicielle 64 bits** | maximum atomique 64 bits en texture et en tampon, triangles de 1 à 64 pixels, comparé au circuit matériel ; contention sur pixels très recouverts | le seuil logiciel/matériel, la forme du plan B 32 bits | P3, P10 |
| B3 | **Taille de paquet** | 64/64, 64/126, 128/256 avec cône, à 1 et 10 millions de triangles | le format de meshlet figé en P3 | P3, P4 |
| B4 | **Écriture et remise à zéro du visibility buffer 64 bits** | coût de la remise à zéro (maison contre commande générique), de l'écriture en mémoire de tuile contre mémoire principale | le format de visibilité | P3 |
| B5 | **Traversée par niveaux** | un lancement par niveau contre files à compteurs, sans threads persistants | la forme des passes d'élimination | P3, P10 |
| B6 | **Décodage des codecs de meshoptimizer** | vitesse sur processeur (cœurs de performance et d'efficacité) et mémoire du M2 Max, pages de 32 Ko | le format de page, l'emplacement du décodage | P4 |
| B7 | **Ordre des triangles contre recouvrement** | `optimizeOverdraw` et cache de sommets, avec et sans visibility buffer, sur GPU à tuiles | si l'étape de recouvrement vaut sa place au cook | P4 |
| B8 | **HLOD : fusion ou simplification** | une même cellule : nombre de triangles par niveau et ms | le constructeur par défaut | P6 |
| B9 | **Transition de niveau** | fondu tramé contre saut caché par lissage, sur arbres et personnages ; qualité vue et écart à la référence C-11 | le mécanisme de transition | P3, P6c |
| B10 | **Qualité du simplificateur** | notre simplificateur contre `meshopt_simplify` sur murs fins, feuillage, personnages déformés, couture ; erreur à l'écran ; conservation de la couverture des cimes à chaque niveau | s'appuyer sur meshoptimizer ou écrire tout (DEC-071) | P4 |
| B11 | **Candidats de lumière indirecte** | sondes en grille, cascades de radiance en 3D, surfels, cache par hachage : écart à la référence (chemin tracé hors temps réel) et ms à 1440p sur trois scènes (intérieur, extérieur, mixte) | le candidat de P3c (DEC-130 : le plus rapide au-delà du bruit) | P3c |
| B12 | **Structure de scène pour les rayons** | champ de distance global en cascades contre structure d'accélération Metal (rayons de l'API sur unités ordinaires), sur les mêmes trois scènes ; construction, mise à jour différentielle, coût d'un petit nombre de rayons (miroirs, ombres dures, visibilité) | la structure unique (EX-6, question Q-1 de la spec) | P3c, P10 |
| B13 | **AO et reflets** | GTAO à normales courbées (pleine et demi-résolution) et SSR stochastique avec repli, ms à 1440p | la base de P3c | P3c |
| B14 | **MetalFX débruitant** | disponibilité sur M2 Max, coût, entrées exigées, qualité contre notre débruiteur | débruiteur MetalFX ou maison | P3, P10 |
| B15 | **Scène immobile avec GI et ciel actifs** | `scene-immobile-gpu` (C-5) : coût de fond à l'arrêt, temps jusqu'à la convergence, coût d'un événement qui invalide | la preuve du gain D16, le seuil de convergence | P3c |
| B16 | **Ciel** | coût des tables, des nuages (1/16 à 1/2 des pixels, pas de marche, octaves), des froxels (16 px × 64 à 4 px × 128) ; coût quand rien ne change, quand l'heure avance, quand la couverture change ; par niveau de rendu | les valeurs de la grille § 2.3.9 | P3c |
| B17 | **Nuages : réutilisation temporelle** | motif fixe de 16 images contre résolution réduite avec historique rejeté, sur nuages rapides et caméra qui tourne | la méthode de réutilisation | P3c |
| B19 | **Sélection des chemins** | tests de sélection avec profils de capacités simulés (M2, M3, M4, GPU à rayons, GPU sans mesh shader) ; compilation des shaders pour chaque famille ; comparaison pixel à pixel d'un chemin de repli forcé et du chemin principal | le contrat de DEC-142 (aucun chemin absent, tous validés) | P2, P3 |
| B18 | **HDR sur écran** | lecture de la crête (`maximumExtendedDynamicRangeColorComponentValue`), comportement du drapeau et de `preferredDynamicRange`, chaîne flottante de bout en bout sans écrêtage | la chaîne de sortie | P2, P3c |

---

## 7. Ce qui n'est pas vérifié

- **Aucun coût en ms sur Apple Silicon** pour les sondes, cascades, surfels, GTAO, SSR, mesh
  shaders, rastérisation logicielle, décodage de codecs, nuages, tables du ciel, froxels. Tous les
  chiffres cités viennent d'autres machines (GTX 1080 et 1060, RTX 2060, 3050, 3070, 3080 portable,
  4090, GPU intégré Intel, PS4, iPhone 6s, Ryzen 7950X) ou du moteur web.
- **L'absence d'aide matérielle aux rayons sur M2 Max** : déduite du communiqué du M3 et des tables
  de capacités ; aucune page lue ne l'écrit.
- **Disponibilité, coût et entrées du MetalFX débruitant sur M2 Max** ; l'index « WWDC 2026 » non
  rattaché.
- **Détails de ReSTIR DI, brevets de ReSTIR GI/PT, licence de SHaRC/NRC.** Alan Wake 2.
- **Cascades de radiance en 3D** à 1440p/4K. **Cône voxel** et **GI à l'écran** : connaissance
  générale seulement. **Fuites de SDFGI de Godot** : rapportées.
- **Valeurs de crête de l'écran** du MacBook Pro et comportement exact de `preferredDynamicRange`.
- **Limites numériques des mesh shaders sur Apple8** : seulement des témoignages.
- **Billet d'Epic sur Nanite dans Fortnite et documentation de Nanite** : 403 ou résumés ; faits sur
  le feuillage de seconde main. **Diapositives de Karis 2021** : retrouvées en lien, non lues ; le
  seuil de 32 px et le gain « ×3 » viennent d'un résumé secondaire.
- **Micro-maillages déplacés de NVIDIA**, licence exacte de Bevy et de METIS, licence et vitesses
  de Draco, existence d'un décodeur GPU des codecs de meshoptimizer, présence de `meshopt` en
  crate Rust conforme à `deny.toml`.
- **Articles de Garland et Heckbert (quadrique), de Hoppe (maillages progressifs), travaux de
  Wihlidal** : cités de mémoire, non lus.
- **Effet de `optimizeOverdraw` sur GPU à tuiles Apple** ; **comportement des atomiques 64 bits en
  texture sous charge** (Apple dit « permis », pas « rapide »).
- **Metal 4 au-delà du tableau** : descripteurs de pipeline mesh vus par leurs titres seulement.
- **Texte complet de Hillaire 2020** (accès refusé) : tailles de tables d'un résumé tiers ; coûts
  ambigus. **Nubis³, Nubis Evolved, Bauer (RDR2), Frostbite 2016** : de seconde main.
  **Flight Simulator 2024** : aucune source.
- **Licences** : dépôt de Bruneton (probablement BSD), catalogues Hipparcos et Yale, Stellarium
  (GPL de mémoire) ; **Gaia : CC BY-SA 3.0 IGO confirmé**, compatibilité avec la distribution du
  moteur non tranchée.
- **Foudre, arc-en-ciel, halos, neige, flaques** : décrits d'après la pratique ; aucune
  présentation de studio lue. **Conservation de la couverture** : non publiée comme pratique.
  **Garantie de progression** : Apple11 d'après le tableau, comportement réel non testé.
- **Valeurs de la grille de niveaux du ciel** (§ 2.3.9) : points de départ proposés, aucun mesuré.
- **Nuages et atmosphère du moteur web** : code non relu (`trillion3d-lumiere-et-reflets.md` les
  signale « [à vérifier] non lus »).
- **Plusieurs GPU** : non étudié.

---

## Questions pour le mainteneur

Chaque question est posée par questionnaire (DEC-088), avec ma recommandation en premier. Rien
ne les bloque avant P3c, sauf la dernière (autres plateformes) qui touche P3.

1. **Brevets de ReSTIR (ReSTIR GI et PT, et peut-être DI).** NVIDIA a publié ces méthodes ; un
   forum NVIDIA pose la question des brevets, sans réponse lue. Une implémentation par nous
   serait un risque juridique. **Recommandation** : ne rien écrire de ReSTIR avant un avis lu (la
   page de licence des publications, ou un avis juridique), le garder dans le niveau sans plafond
   de P10, et en attendant utiliser les sondes, les surfels ou le cache par hachage, qui n'en
   dépendent pas. Aucune perte en P3c.

2. **Carte de la Voie lactée (Gaia, ESA) sous licence CC BY-SA 3.0 IGO.** Le partage dans les
   mêmes conditions oblige à redistribuer sous cette licence une image livrée avec le moteur ;
   notre liste blanche exclut les licences à réciprocité pour le code, et le cas d'une image est à
   part. **Recommandation** : ne pas livrer la carte de Gaia ; fabriquer notre carte de la Voie
   lactée nous-mêmes à partir de données brutes dont la licence est lue et admise, ou la générer par
   un procédé à nous ; livrer en attendant l'étoilé par catalogue seul. Le moteur règle la source
   par un réglage (le projet peut apporter la sienne).

3. **Catalogues d'étoiles (Hipparcos, Yale).** Conditions de réutilisation non vérifiées.
   **Recommandation** : lire les conditions avant de les inclure ; sinon partir d'un catalogue
   dont la licence est claire, ou d'un petit jeu à nous. Décision sans enjeu avant P3c.

4. **Simplificateur : meshoptimizer en dépendance ou écrit entièrement par nous.** DEC-138 dit
   « simplificateur à nous » ; meshoptimizer est sous licence MIT (admise), mais c'est du code C
   appelé par une liaison Rust, ce qui touche la règle sur `unsafe` (DEC-083, DEC-086) :
   l'`unsafe` de la liaison vivrait dans une dépendance, pas dans nos crates, mais la question
   mérite ta décision. **Recommandation** : écrire le nôtre pour le simplificateur (nos règles
   d'aire, de couverture, de murs fins), utiliser meshoptimizer **comme comparaison dans le banc B10**
   et pour les codecs seulement si une liaison Rust sans `unsafe` à nous est acceptée ; sinon
   chercher d'abord (DEC-083) un équivalent en Rust pur, et à défaut écrire les codecs. À trancher
   après B10.

5. **METIS (partitionnement des paquets).** Licence Apache 2.0 de mémoire, non vérifiée ;
   bibliothèque en C. **Recommandation** : lire la licence, vérifier `deny.toml`, et écrire notre
   partitionneur si une liaison est requise (la même règle que la question 4).

6. **Sortie sur appareils mobiles ou iPad.** L'atomique 64 bits n'y existe pas (Apple8 : macOS
   seulement). Selon DEC-142, le plan B à deux écritures 32 bits est **écrit** et choisi au
   démarrage d'après les capacités ; la question ne porte donc plus sur son absence. **Recommandation** :
   écrire le plan B avec le reste (il sert aussi de repli), le valider par compilation et profils
   simulés, et ne le mesurer que si un appareil qui en a besoin existe.

7. **Faut-il garder une carte de lumière classique (lightmaps) en plus des sondes cuites ?**
   **Recommandation** : non en premier ; sondes cuites seulement (une même interface, deux
   fournisseurs), les cartes de lumière sont à revoir si le web (P8b) les exige.

8. **MetalFX débruitant : accepter une dépendance à un composant fermé d'Apple pour un chemin
   principal ?** **Recommandation** : oui comme **option** à côté de notre débruiteur, jamais comme
   seul chemin ; le chemin sans MetalFX reste complet, pour les autres plateformes.

9. **Niveau sans plafond (DEC-141) : nommer et séparer des cinq niveaux existants.**
   **Recommandation** : un niveau au-delà de `cinematic` dont chaque valeur se lit sur les faits de
   la machine (mémoire, cœurs, rayons matériels) et qui se désactive tout seul sur une machine
   modeste ; ne pas le fixer avant les bancs B11 à B16.

---

## Sources principales

Apple
- Metal feature set tables : https://developer.apple.com/metal/capabilities/ (octobre 2026)
- Communiqué M3, 30 octobre 2023 ; WWDC22 « Transform your geometry with Metal mesh shaders »
  (https://developer.apple.com/videos/play/wwdc2022/10162) ; WWDC25 session 211 « Go further with
  Metal 4 games » ; documentation « Performing your own tone mapping » et « Using color spaces to
  display HDR content » ; forum développeurs (EDR ; mesh shaders : fils 722047 et 724525).
- Metal by Example, mesh shaders et élimination : https://metalbyexample.com/mesh-shaders/

Lumière
- Majercik et al., DDGI (JCGT 2019) ; « DDGI Resampling » (2021) ; NVIDIA RTXGI 2.0 (SHaRC, NRC).
- Ouyang et al., ReSTIR GI (HPG 2021) ; Lin et al., GRIS / ReSTIR PT (SIGGRAPH 2022) ; version
  améliorée (ACM TOG, 2026).
- Halén et al., Surfel GI, EA SEED (SIGGRAPH 2021) ; Sannikov, Radiance Cascades ; Freeman et
  Sannikov, Split Radiance Cascades (arXiv 2505.02041) ; thèses de Chalmers.
- Intel GameTechDev, XeGTAO (MIT) ; Jimenez et al., GTAO (2016).
- AMD GPUOpen, FidelityFX Brixelizer GI (MIT) et présentation GDC 2024.
- Stachowiak et Uludag, Stochastic Screen-Space Reflections (SIGGRAPH 2015).
- NVIDIA et CD Projekt RED, « RT: Overdrive in Cyberpunk 2077 » (GDC 2024).
- Epic, blog technique Fortnite Chapitre 4 ; Wright et al., Lumen (SIGGRAPH 2022) : consulté par
  titre seulement. Godot (SDFGI) ; Unity (Adaptive Probe Volumes).

Géométrie
- meshoptimizer (MIT) : https://github.com/zeux/meshoptimizer ; clusterlod :
  https://github.com/zeux/meshoptimizer/tree/master/demo (fichier `clusterlod`) ; billet :
  https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/
- Bevy virtual geometry : https://jms55.github.io/posts/2024-06-09-virtual-geometry-bevy-0-14 ;
  https://jms55.github.io/posts/2024-11-14-virtual-geometry-bevy-0-15 ;
  https://jms55.github.io/posts/2025-03-27-virtual-geometry-bevy-0-16
- Karis, Stubbe, Wihlidal, SIGGRAPH 2021 :
  https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf
- Burns, Hunt, The Visibility Buffer (JCGT 2013) : https://jcgt.org/published/0002/02/04/paper.pdf ;
  The Forge v1.57 : https://github.com/ConfettiFX/The-Forge/releases/tag/v1.57
- Tellusim : https://tellusim.com/compute-raster/
- NVIDIA RTX Mega Geometry : https://developer.nvidia.com/blog/nvidia-rtx-mega-geometry-now-available-with-new-vulkan-samples
- Epic, Nanite Foliage : https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage ;
  Impostor Baker : https://dev.epicgames.com/documentation/unreal-engine/impostor-baker-plugin-in-unreal-engine ;
  Fortnite : https://www.unrealengine.com/tech-blog/bringing-nanite-to-fortnite-battle-royale-in-chapter-4
- Arm, Mori to Nanite : https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/mori-to-nanite-billions-of-triangles-on-mobile
- Cesium, transitions de LOD tramées : https://cesium.com/blog/2022/10/20/smoother-lod-transitions-in-cesium-for-unreal/

Ciel
- Hillaire 2020 : https://diglib.eg.org/handle/10.1111/cgf14050 ; diapositives
  https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf
- Bruneton 2017 : https://ebruneton.github.io/precomputed_atmospheric_scattering/
- Frostbite 2016 :
  https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf ;
  2015 : https://www.frostbite.com/2015/08/physically-based-unified-volumetric-rendering-in-frostbite/
- Nubis : https://www.guerrilla-games.com/read/the-real-time-volumetric-cloudscapes-of-horizon-zero-dawn ;
  https://www.guerrilla-games.com/read/nubis-evolved ; https://www.guerrilla-games.com/read/nubis-cubed ;
  https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf
- Wrenninge et al., Oz : https://history.siggraph.org/learning/art-directable-multiple-volumetric-scattering-by-wrenninge
- Nuages temps réel : https://arxiv.org/pdf/1609.05344.pdf ; HPG 2023 :
  https://diglib.eg.org/handle/10.2312/hpg20231138
- Last of Us Part II : https://history.siggraph.org/learning/volumetric-effects-of-the-last-of-us-part-two-by-kovalovs
- Tatarchuk, pluie : https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf
- Hosek-Wilkie : https://cgg.mff.cuni.cz/projects/SkylightModelling/HosekWilkie_SkylightModel_SIGGRAPH2012_Preprint.pdf
- Gaia : https://www.cosmos.esa.int/en/web/gaia/milky-way
- Bibliothèques Rust (Meeus) : https://docs.rs/crate/astro/1.0.4 ; https://lib.rs/crates/meealgi
- Réimplémentation tierce de Hillaire : https://www.github.com/AirGuanZ/AtmosphereRenderer

Dépôt
- `docs/specs/000-etudes/suivi/decisions.md` (DEC-069, 071, 130, 138, 139, 140, 141), `docs/specs/P3c/000-chantier/P3c-image-complete.md`,
  `P10-rendu-avance.md`, `P4-assets.md`, `P6c-terrain-vegetation.md`, `docs/regles/08-machine-de-reference.md`,
  `docs/regles/03-techniques-de-pointe.md`, `docs/regles/05-criteres-chiffres.md`,
  `docs/specs/000-etudes/015-renderer-shading-et-eclairage/etudes/trillion3d-lumiere-et-reflets.md`, `trillion3d-geometrie-et-lod.md`,
  `trillion3d-niveaux-de-rendu.md`, `trillion3d-particules.md`, `trillion3d-export-web.md`,
  `docs/specs/000-etudes/022-illumination-globale/etude-reference.md`, `docs/specs/000-etudes/021-geometrie-virtualisee/etude-reference.md`.
