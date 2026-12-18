# etude-rendu — 3. Ce qui fera de nous les meilleurs … 3.3 Techniques à la mode qui ne conviennent pas, et pourquoi
Index : [etude-rendu.md](../etude-rendu.md)

## 3. Ce qui fera de nous les meilleurs

### 3.1 La combinaison d'ensemble

Une seule architecture de rendu, trois idées qui la tiennent :

1. **Rien ne se refait quand rien ne change.** Sondes de lumière qui convergent puis s'arrêtent,
   visibilité de la géométrie gardée quand ni caméra ni scène ne bougent, tables du ciel
   rafraîchies seulement quand le soleil a bougé de plus qu'un seuil, nuages et brouillard à
   historique stable. C'est notre avantage structurel sur l'app de référence : il paie un coût de fond constant
   sur scène immobile (LUM-F1, F2, NAN-F4). **source** (specs) pour ces défauts ; **inférence** pour
   le gain, à prouver par `scene-immobile-gpu` (C-5).
2. **Une seule représentation de la scène, celle qu'on dessine.** Des paquets de 128 triangles
   servent à rastériser, à choisir les niveaux de détail, à lancer des rayons (logiciels ou
   matériels), et à calculer la lumière des sondes. Lumen en tient trois ou quatre qui doivent
   concorder (LUM-F5). **inférence**
3. **Un chemin principal par machine, et la même interface au-dessus.** Sur M2 Max : mesh shaders
   ou calcul + dessin indirect, visibility buffer 64 bits, sondes mises à jour dans le temps,
   passes à l'écran, reflets à repli, ciel par petites tables. Sur machine de pointe : mêmes
   interfaces, avec rayons matériels et niveau sans plafond. Le chemin n'est jamais écrit en dur ;
   il est choisi sur les faits de la machine (DEC-141).

Chaîne retenue, étage par étage (**inférence** ; chaque étage a un banc en § 6) :

| Étage | M2 Max, P3c / P3 / P4 | Machine de pointe, P10 |
|---|---|---|
| Géométrie | meshlets de 128 triangles, deux voies mesurées, élimination à deux passes, visibility buffer 64 bits, binning de matériaux | mêmes paquets, dessin de mesh lancé par le GPU (Apple9), géométrie virtualisée avec rastérisation logicielle |
| Niveaux de détail | LOD classiques (personnages, translucide, feuillage lointain), HLOD par simplification, impostors | idem, plus la géométrie virtualisée pour ce qu'elle gère bien |
| Lumière directe | cartes d'ombre, ombres de contact, éclairage par grappes | ombres virtuelles ; ReSTIR DI si les brevets le permettent |
| Lumière indirecte | sondes à mise à jour dans le temps + hachage ou cascades, GI à l'écran, un seul calcul d'ombre partagé | rayons matériels comme chemin principal, sondes devenues caches de radiance |
| Occlusion | GTAO à normales courbées | occlusion par rayons |
| Reflets | SSR stochastique, repli sur sondes, repli sur environnement | rayons pour les miroirs, débruiteur appris |
| Débruitage | filtre temporel et spatial maison, MetalFX débruitant à évaluer | débruiteur appris (conçu sans être mesuré sur NVIDIA) |
| Ciel | petites tables à la demande, ozone, nuages à carte de météo et historique rejeté, froxels, un seul cadre de volumes | spectral complet, nuages à résolution pleine, rayons |
| Sortie | chaîne flottante linéaire, EDR 16 bits | idem, crête de l'écran lue à l'exécution |

**Ce qui bat ce qui existe, et pourquoi** : (a) l'arrêt par convergence et l'invalidation par
événement, que ni Lumen ni les moteurs à nuages à motif fixe n'ont ; (b) l'unification géométrie
rastérisée et géométrie tracée ; (c) un moteur de ciel qui a des réglages de nuage par niveau (le
moteur web n'en a aucun) et un seul cadre pour air, nuages et brouillard ; (d) les défauts
connus de Nanite (feuillage découpé, squelette, vent) traités par construction : pièces instanciées,
enveloppes à couverture conservée, vent par os, personnages en classique tant que la déformation
n'est pas bornée.

**Ce qui reste un pari, à mesurer avant de figer** :

- le coût réel, sur M2 Max, des mesh shaders, de la rastérisation logicielle 64 bits, des sondes,
  des nuages (aucun chiffre public) ;
- le gagnant des quatre candidats de lumière indirecte (sondes en grille, cascades 3D, surfels,
  hachage) et la structure de scène pour les rayons (champ de distance ou structure d'accélération
  de Metal) ;
- MetalFX débruitant sur M2 Max ;
- l'effet de l'ordre des triangles contre le recouvrement sur GPU à tuiles ;
- la qualité de notre simplificateur sur murs fins, feuillage et personnages ;
- les valeurs de la grille de niveaux du ciel.

### 3.2 Les dix recommandations les plus importantes, tous sujets confondus

| N° | Recommandation | Sujet | Chantier |
|---|---|---|---|
| 1 | **Chemin principal de lumière indirecte sans rayons matériels** : sondes mises à jour dans le temps (cache monde en cascades ou hachage) + passes à l'écran ; les quatre candidats se départagent par banc. | lumière | P3c |
| 2 | **Rien ne se recalcule quand rien ne change** : convergence mesurable, invalidation par événement, éclairage sans exposition, cache sauvegardable, visibilité gardée, tables du ciel à seuil. | tous | P1, P3, P3c |
| 3 | **Une seule représentation de la scène** : mêmes paquets de 128 triangles pour dessiner, choisir les niveaux et lancer les rayons ; format de meshlet figé tôt avec erreur, niveau, groupe et page déjà dans l'en-tête. | géométrie, lumière | P3, P4 |
| 4 | **Deux voies de dessin derrière une même interface** (mesh shaders avec object shader, calcul + dessin indirect) et **visibility buffer 64 bits dès P3** (macOS), traversée par niveaux. | géométrie | P3 |
| 5 | **Au cook** : indexation, cache de sommets, quantification, codecs meshoptimizer ; LOD classiques par un simplificateur à nous (règles d'aire, de couverture, de murs fins) ; **HLOD par simplification**, bascule par erreur projetée. | géométrie | P4, P6 |
| 6 | **Végétation sans les défauts de Nanite** : feuillage proche en pièces instanciées, moyen en enveloppe à couverture conservée, lointain en impostor, vent par os ou champ de vent ; personnages en classique tant que la déformation n'est pas bornée. | géométrie | P6b, P6c, P10 |
| 7 | **Ciel en petites tables rafraîchies à la demande** (famille Hillaire 2020, ozone), spectral aux niveaux hauts, **un seul cadre** air + nuages + brouillard, nuages à carte de météo avec historique rejeté et ombre de Beer, **réglages de nuage par niveau**. | ciel | P3c |
| 8 | **Un état de météo unique, une horloge du monde, un vent unique**, et une capture du ciel asynchrone avec nuages, mise à jour sous seuil, sans jamais bloquer l'image. | ciel | P1, P3c, P6 |
| 9 | **Débruitage, exposition et HDR dès P3** : tampon de données de débruitage séparé, vecteurs de mouvement exacts, pré-exposition explicite (ou lumière sans exposition), chaîne flottante 16 bits en EDR, crête lue à l'exécution ; MetalFX débruitant à évaluer. | lumière | P2, P3 |
| 10 | **Mesurer sur M2 Max avant de figer, et déclarer les capacités** : les bancs de § 6 avant P2/P3 ; chaque chemin déclare ses capacités (rayons, mesh indirect, atomiques 64 bits, MetalFX) et sa règle de montée ; aucun plafond en dur (DEC-141). | tous | P2 |

### 3.3 Techniques à la mode qui ne conviennent pas, et pourquoi

- **Chemin tracé en temps réel** : demande un GPU à matériel de rayons et un débruiteur appris ;
  nous le gardons pour la référence et le niveau sans plafond. **inférence**
- **Cône voxel** : mémoire, fuites, abandonné ailleurs. **non vérifié** (connaissance générale)
- **Cache de radiance neuronal (NRC)** : propriétaire, matériel NVIDIA. **source**
- **Rayons dans le ciel sur M2 Max** : divergence, pas d'unité dédiée. **inférence**
- **Mesh shaders comme voie unique** : mauvaises performances rapportées sur M1, pas de dessin
  décidé par le GPU sur M2. **source** faible

---

