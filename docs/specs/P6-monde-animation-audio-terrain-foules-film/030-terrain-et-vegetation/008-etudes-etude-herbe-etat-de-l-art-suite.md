# Étude de recherche : l'herbe en temps réel et en cinéma — partie 1/3, suite
Index : [etude-herbe.md](007-etudes-etude-herbe.md) · début de la partie : [01-etat-de-l-art.md](009-etudes-etude-herbe-etat-de-l-art.md)

## 2. L'état de l'art, technique par technique (suite)

### 2.12 Anti-crénelage et upscalers : le piège principal de l'herbe

- Le feuillage est le cas le plus difficile : « géométrie sous-pixel dure à reconstruire de façon stable » (**rapporté**, vue d'ensemble tierce). Le TSR de l'app de référence a une détection de géométrie fine **éteinte par défaut**, qui ne s'allume d'elle-même que si le feuillage de la géométrie virtualisée de l'app de référence est activé dans le projet ; elle classe la géométrie fine en trois cas (ligne de bord, trou de cluster = feuillage à couverture partielle, autre) et relâche plus ou moins le rejet de l'historique (poids de relâchement maximal 0,037, contraste minimal de ligne gardée 0,30, 16 échantillons d'historique) ; anticrénelage spatial là où l'historique est rejeté (**source** : lecture du source local de l'app de référence, **revérifiée** le 2026-12-15 ; les valeurs « 0,6 » et « 200 » rapportées d'abord par l'audit n'existent pas sous ces noms : **non retenues**).
- Comparatifs tiers 2025–2026 : FSR 2/3 « sautille » sur le feuillage, DLSS fait mieux mais « bruit en mouvement » ; DLSS 4.5 et FSR 4 améliorent nettement les désocclusions et le feuillage (TechSpot, wccftech, **rapporté**, jeux et résolutions variés). Le fil de développeurs NVIDIA sur le « bourdonnement » du feuillage pointe deux causes : le biais de mip et des vecteurs de mouvement insuffisants (**source** : fil du forum NVIDIA ; guide de programmation de DLSS non lu en détail).
- **Piège propre au vent** : un brin animé exige son **état de vent de l'image précédente** pour des vecteurs de mouvement exacts (**source** : lecture du source de l'app de référence, pour SpeedTree). Pour nous, le vent étant analytique, recalculer la position à t−dt coûte quelques instructions (**inférence**).
- **Verdict** : (a) vecteurs de mouvement exacts par brin, (b) tirages stables par brin, (c) pas de bruit par pixel (donc pas de normale tirée au hasard par pixel), (d) un masque « géométrie fine » transmis à l'upscaler là où l'API le permet (**non vérifié** pour chaque API), (e) un mode « cinéma » qui accumule beaucoup d'images au lieu de s'appuyer sur un upscaler.

### 2.13 Éclairage global et lancer de rayons sur la végétation

- l'app de référence, l'éclairage global de l'app de référence : le modèle « Two Sided Foliage » n'a **pas été géré correctement** par l'éclairage global de l'app de référence en 2022 (réponse de l'app de référence), avec beaucoup de sur-occlusion en lancer de rayons logiciel ; des utilisateurs de 5.7 signalent encore de l'herbe très sombre du côté non éclairé (**rapporté** : forums d'de l'app de référence, anecdotes). Réglages de l'éclairage global de l'app de référence sur le feuillage : force d'occlusion du feuillage de 0,7 en haute qualité (**source** : lecture du source).
- NVIDIA, RTX Mega Geometry et système de feuillage (GDC 2026, billet de blog du **2026-03-10**, **source**) : des « structures d'accélération partitionnées » mettent à jour de grandes parties de la scène à chaque image ; objectif : traces de chemins sur « des millions d'éléments de feuillage animés ». CD PROJEKT RED (The Witcher 4) est partenaire. Chiffres de presse (démo à environ **80 images par seconde en 4K avec DLSS Quality sur une RTX 5090**, près de 60 sur une RTX 4070 ; **rapporté** : TweakTown, wccftech) : une démonstration, pas un banc indépendant. Le billet de NVIDIA ne cite **ni herbe ni chiffre d'images par seconde** (**source**).
- Microsoft, « CLAS et PTLAS » en aperçu (**2026-10-28**, **source**, page ouverte) : petits maillages de 256 triangles et 256 sommets au plus regroupés en BLAS de clusters ; TLAS partitionnée ; démo de forêt de plus de **60 millions de plantes** sur 25 km², « entièrement tracée » (aucun matériel ni temps indiqué) ; GPU : toutes les RTX, Radeon RX 9000, Intel Arc B ; SDK d'agilité 1.722.0 en aperçu, modèle de shaders 6.10 en aperçu ; **statut : aperçu**.
- NVIDIA, **linear swept spheres** (RTX 50, blog NVIDIA, **source** : page de recherche) : primitive matérielle pour les courbes (cheveux, poils), avec repli « DOTS » (bandes de triangles tournées vers la caméra) pour les GPU plus anciens. Pas testé sur de l'herbe (**non vérifié**).
- **Verdict** (**inférence**) : en temps réel, l'éclairage indirect de l'herbe vient de la **terre dessous** (sondes, cache de rayonnement) et d'un terme de transmission, pas d'un lancer de rayons par brin ; **le mode cinéma** peut tracer des rayons sur des brins explicites (courbes ou bandes), avec les structures par clusters là où elles existent (aperçu) ; rien de cela n'est le chemin de base.

### 2.14 Herbe lointaine

- Retour à la couleur du sol au-delà de la portée (**rapporté** : Ghost of Tsushima ; **source** : Unity-Grass) : portée de fait infinie pour presque rien.
- Quads croisés et billboards avec alpha-test au loin : Unity (herbe en texture) conseille les billboards pour les champs denses mais « bizarres si clairsemés » (**source** : doc 6.3) ; la démo étudiée a une variante billboard (**source** : audit).
- Voxels ou imposteurs volumiques : réservés aux arbres (la géométrie virtualisée de l'app de référence, 2.7).
- **Gaussian splatting** : aucun travail temps réel sur l'herbe trouvé ; la végétation y est un point faible reconnu (« zone d'arbustes et d'herbe mal optimisée », article TVCG ; LeafFit, arXiv 2602.11577, juge les gaussiennes brutes trop lourdes pour le temps réel) (**source** : résultats de recherche, résumés). **Écarté** (**inférence**).
- **Verdict** : trois bandes : brins géométriques ; touffes ou petits brins élargis (couverture constante) ; sol coloré avec micro-variation procédurale (**inférence**). Aucun billboard à alpha-test sur nos cibles à tuiles (voir 2.15).

### 2.15 Alpha-test, GPU à tuiles et visibility buffer

- Apple : les GPU Apple sont à rendu différé par tuiles ; Apple recommande de trier opaque, puis alpha-test, puis profondeur retardée ; la session classe le feuillage alpha-testé parmi les « fragments à retour » (discard ou profondeur écrite par le fragment) et conseille de dessiner d'abord l'opaque, puis ces fragments, puis le translucide (**source** : WWDC 2020 session 10632, transcription lue le 2026-12-15). L'affirmation d'une première passe, « sur A11 et suivants le `discard` n'est plus une pénalité », n'a **pas été retrouvée** dans la transcription : **non retenue**. Chez PowerVR, au contraire : « ne pas utiliser discard » (**source** : guide Imagination). Apple ne donne rien de précis sur l'herbe (**non vérifié** pour le foliage).
- Horizon Forbidden West (Guerrilla, GDC, année non lue) : un **« deferred texturing » en tuiles** (tampon de visibilité puis analyse et ombrage en compute) créé pour accélérer le feuillage et la géométrie à alpha-test ; s'exécute sur les files de calcul de PS4/PS5, en recouvrement du G-buffer et des ombres ; **aucun chiffre en ms** (**source** : article de Guerrilla).
- **Verdict** (**inférence**) : de **vrais brins géométriques opaques**, sans `discard` ni profondeur écrite dans le fragment, plus un tampon de visibilité quand le moteur en a un. Les cartes alpha-testées (cartes croisées) sont un repli bas de gamme.

### 2.16 Cinéma, hors temps réel

- Disney (Zootopia, SIGGRAPH 2016) : végétation procédurale dirigée par l'artiste ; Pixar (SIGGRAPH 2014, Kuruc, Tsang, Nettleship) : canopées dirigeables et ombrage de grandes forêts (**source** : résumés d'archives SIGGRAPH ; textes complets non lus).
- Houdini 22 : « Scatter Instances » crée les instances **au moment du rendu** (procédural Hydra) ; la densité peut venir d'une texture ; les instances USD par `PointInstancer` (**source** : documentation SideFX, NVIDIA Learn OpenUSD). C'est la **même idée** que notre semis sans mémoire : la scène ne stocke pas les brins, le rendu les fabrique (**inférence**).
- l'app de référence : le « Movie Render Graph » est prêt pour la production (**source** : annonce de 5.8, forums de l'app de référence).
- **Ce qui vient du cinéma au temps réel pour un mode cinéma** (**inférence**) : pas de LOD visible (ou LOD continu seul), ombres complètes, lumière indirecte tracée, flou de mouvement vrai (la position d'un brin est une **fonction analytique du temps**, donc évaluable à plusieurs instants dans l'obturateur pour presque rien), accumulation de plusieurs dizaines d'images, export du semis en instances USD.

### 2.17 Les chiffres publiés et ce qu'ils ne prouvent pas

| Chiffre | Source | Ce qu'il prouve | Ce qu'il ne prouve pas |
|---|---|---|---|
| ≈ 83 000 brins pour ≈ 2,5 ms | blog tiers résumant Ghost of Tsushima (**rapporté** ; **non confirmé** à la troisième passe : la conférence n'est pas lisible) ; matériel non indiqué par l'auteur | un ordre de grandeur de coût par brin d'un jeu livré sur consoles de 2020 | un coût sur un GPU de 2026 ; ce que mesure « 2,5 ms » (tri, dessin, ombre ?) |
| 250 µs pour placer plus de 100 000 objets | Guerrilla GDC 2017 (**source**) | le placement GPU est négligeable | le coût de dessin |
| 0,1 ms pour 100 000 os de vent | doc de le feuillage de la géométrie virtualisée de l'app de référence (**source**) | le vent par os est très peu cher | l'herbe (elle vise les arbres) |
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

### 2.19 Où l'app de référence est faible (à dépasser) et ce qu'il fait bien (le minimum)

Il fait bien : fondu de distance continu, hystérésis de création, quota par image, densité comme probabilité de rejet (le poids de la couche est le seuil de rejet, donc des bords naturels, **à reprendre dans l'idée** : c'est aussi ce que fait notre hachage), caches d'ombre séparés statique/dynamique, invalidation GPU par instance, détection de géométrie fine du TSR (**source** : lecture du source local de l'app de référence, revérifiée).

Il est faible : (a) placement **par le processeur** avec ≈ 3 images de retard et 65 536 instances par composant (spec TVG-F2, F3) ; (b) PCG GPU **sans collision, sans lancer de rayons, sans HLOD**, en bêta (doc) ; (c) **pas de champ de vent global ni d'interaction natifs** (lecture du source) ; (d) feuillage animé qui **invalide les ombres** chaque image sauf réglages (spec CL-6 ; forums) ; (e) l'éclairage global de l'app de référence et le feuillage mince : sur-occlusion et côté non éclairé trop sombre (forums, **rapporté**) ; (f) tout le feuillage de la géométrie virtualisée de l'app de référence est **coupé par défaut** et **expérimental** (doc, lecture du source) ; (g) voxels : normales tirées au hasard par pixel, bruit pour le TAA (doc) ; (h) le niveau de qualité « cinématique » de l'herbe vaut la **même densité** que le niveau le plus haut (lecture du source, 2.20) : aucun gain de qualité en cinéma côté herbe.

### 2.20 Seconde passe (2026-12-15) : publications de 2023 à 2026 et vérifications

**Ce que la recherche a trouvé.** Les publications sur **l'herbe seule** restent rares : rien de nouveau n'a été trouvé à I3D, EGSR ou JCGT en 2023 à 2026 sur des brins d'herbe (**non vérifié** : recherche par moteur de recherche, pas par lecture des programmes). Le mouvement est ailleurs : **végétation animée et lancer de rayons**, et **génération sur GPU par graphes de travail**.

| Travail | Ce qu'il apporte | Chiffres publiés (source, matériel) | Pour nous |
|---|---|---|---|
| HPG 2026, AMD, « Ray Tracing Massive Amounts of Animated Geometry » (3e prix Straßer) | la géométrie dense est enfermée dans des **cages tétraédriques déformables** : les cages bougent, le maillage fin et son BVH restent **statiques** | **585 millions** de triangles animés uniques, **60 images/s en 1080p sur une Radeon RX 9070 XT**, mémoire de BVH de 80 Go à environ 1,7 Go, mise à jour du BVH de plus de 300 ms à environ 3,3 ms (**source**, troisième passe : page GPUOpen et référence de l'article, PACMCGIT 9(4), article 49, juillet 2026, DOI 10.1145/3820014 ; les chiffres « 25 000 plantes » et « 2,8 milliards » ont été retrouvés le 2026-12-18 dans une page de presse spécialisée (Jon Peddie Research, 2026-10-20 : environ 500 millions de triangles animés après choix des niveaux) ; l'écart avec les 585 millions de la page d'AMD n'est **pas expliqué** : **non vérifié** ; démo d'AMD, non indépendante ; bibliothèque en préparation, aucun jeu ne l'emploie) | pour le mode cinéma : des **touffes** modélisées en maillage fixe et déformées par une cage de vent évitent de reconstruire un BVH de brins à chaque image (**pari**) |
| Van Antwerpen, Gautron, Biddulph, Kubisch, Schmid, Stich (NVIDIA), « Real-time Path Tracing of Massive Dynamic Foliage » (PACMCGIT 9(4), article 51, publié le 2026-06-29, DOI 10.1145/3820021 ; date corrigée le 2026-12-18, page de l'éditeur ouverte) | structure d'accélération **partitionnée**, **LOD par clusters** automatique, **opacity micromaps** à la place des détails fins (brindilles, aiguilles) ; animation unique par plante | « des dizaines de millions de plantes » (**source** : résumé ouvert) ; 25 km², 60 millions de plantes, **60 images/s sur une RTX 4090** à 2560×1440 reconstruit en 4K par DLSS, partitions de 1 024 instances au plus (**rapporté** : Jon Peddie) | complète 2.13 : même famille que la démo « forêt tracée » de NVIDIA et l'aperçu CLAS/PTLAS de Microsoft |
| HPG 2025, Kuth et coll., « Real-Time GPU Tree Generation » (AMD, Coburg) | génération et dessin d'arbres par **graphes de travail avec nœuds de maillage** à chaque image | ≈ 35 Go de géométrie équivalente à partir de ≈ 52 Ko de données ; 3,13 ms pour générer et dessiner les arbres de la scène vers le G-buffer sur **Radeon RX 7900 XTX** (**rapporté** : presse et résumé ; texte du papier non lu) | confirme que la génération sans mémoire tient en quelques ms, **sur du matériel AMD seulement** (graphes de travail) |
| GDC 2024, Remedy, « Large Scale GPU-Based Skinning for Vegetation in Alan Wake 2 » | squelettes complets sur toute la végétation visible, **en calcul**, intégrés au lancer de rayons | « presque **300 000 os** traités par image » dans une scène (**source** : blog Remedy) ; diapositives REAC 2024 non lues (fichier trop gros pour l'outil) | Remedy a livré le vent par os **avant** l'app de référence (2023) ; vise les arbres et buissons, pas l'herbe |
| GDC 2024, Studio Wildcard, « GPU-Based Foliage Interaction for ARK: Survival Ascended » | forces (joueurs, créatures, armes, effets) **injectées dans plusieurs textures volumétriques**, calcul dédié, allocation dynamique ; végétation la géométrie virtualisée de l'app de référence | « des millions d'assets la géométrie virtualisée de l'app de référence » ; aucun chiffre de temps (**source** : résumé GDC Vault) | confirme l'interaction en **champ volumétrique** (pas seulement une texture 2D) : à ajouter aux options de 2.11 |
| The Witcher 4, démonstration technique, State of de l'app de référence | feuillage de la géométrie virtualisée de l'app de référence, lancer de rayons, **60 images/s sur PS5 de base** (but affirmé par CD PROJEKT RED) | aucun chiffre de temps de feuillage (**rapporté** : presse) | la barre de l'app de référence pour les arbres sur console |
| Applied Sciences 14(2), 2024, « CWD-Sim » (Choi, Sung) | vent sur l'herbe par fluide de Navier-Stokes ; brins **groupés** sous une même force ; déformation par équation quadratique | « 900 % de brins de plus » que le travail comparé (revendication de l'article, chiffres absolus non lus ; **rapporté** : résumé) | idée utile : appliquer **une force par groupe de brins** (déjà notre vent échantillonné à la racine par touffe) |
| EGSR 2025, impostors « reshadables » (RiLoD) et LOD de brins de cheveux (jusqu'à 13× plus rapide) | impostors re-éclairables pour objets lointains ; remplacement de grappes de brins par des brins épais | (**rapporté** : résumés) ; pas des travaux sur l'herbe | pistes pour la bande lointaine (touffes re-éclairables), à ne pas bâtir dessus |
| Godotfest 2025, « Plants, Polygons and Pixels » | LOD et impostors pour la végétation de monde ouvert | aucun chiffre (**source** : page de la conférence) | rien de neuf |
| SIGGRAPH « Advances in Real-Time Rendering » 2024 et 2025 | — | **aucune** conférence sur l'herbe ou la végétation visible dans les listes partielles lues (**non vérifié** : listes incomplètes) | — |
| Unity 6.6, détails du terrain | mêmes modes ; lots de 1 023 ; tampons de constantes persistants | rien sur un tri GPU des détails (**source** : doc 6.6 ouverte) | confirme que Unity reste en deçà (2.1) |
| ICLR 2026, DiffWind | vent invisible estimé à partir de vidéos, objets en gaussiennes + points matériels | pas de rendu temps réel d'herbe (**source** : résumé arXiv ouvert) | écarté (voir 2.14) |

**Ce que cela change** (**inférence**) : (1) le chemin « génération par graphes de travail » est confirmé comme **rapide mais propre à un fabricant** : il reste un repli de banc ; (2) pour le mode cinéma, trois techniques de lancer de rayons sur végétation animée existent maintenant dans la littérature (BVH partitionné, LOD par clusters + micromaps d'opacité, cages tétraédriques) ; aucune n'est testée sur de l'herbe : banc B-herbe-10 ; (3) l'interaction peut être un **champ volumétrique** et pas seulement une texture 2D ; (4) le vent par os n'est pas une nouveauté de l'app de référence : Remedy l'a livré en 2023.

**Vérifications de la lecture du source de l'app de référence** (source local, relu le 2026-12-15 ; les valeurs et formules, jamais le code, sont reportées) :

| Point de l'audit | Résultat |
|---|---|
| Réglages d'herbe de paysage (1,3 ; 1,4 ; 30 images ; 5 s ; 65 536 ; 4 tâches ; 1 création par image) | **confirmés** |
| Candidats `⌈√(aire × densité)⌉²` ; densité exprimée par carré de 1 000 × 1 000 unités ; règle de garde (poids dans les bornes et ≥ tirage uniforme, hors boîtes d'exclusion) ; sous-sections de 1 à 16 | **confirmés** |
| Niveaux de qualité d'herbe : « 0, 0,4, 0,8, 1,0 » | **corrigé** : **cinq** niveaux : 0 ; 0,4 ; 0,8 ; 1,0 ; et le niveau « cinématique » vaut aussi **1,0** : l'app de référence n'ajoute **aucune densité** en cinéma, ce que nos profils font |
| Fondu de distance de l'instance | **confirmé** (`1 − saturate(...)`) |
| Réglages le feuillage de la géométrie virtualisée de l'app de référence, assemblages, voxels : 0 par défaut | **confirmé**, en lecture seule ; un réglage de **courbes** la géométrie virtualisée de l'app de référence existe aussi (non lu) |
| Voxels : 0,75 × sommets ; taille × 0,75 ; 0,5 px par voxel ; brique de 64 bits ; budget de 256 × 1 024 morceaux | **confirmés** (+ arrondi à une puissance de √2, ajouté) |
| Transmission : enveloppe 0,5 ; lobe a² = 0,36 ; couleur en racine carrée ; opacité 0,99 ; sous-surface (puissance 12, 3 → 0,1) | **confirmés** (la formule est appliquée à une normale échantillonnée dans le chemin lu) |
| Ombres : coupure du vent (1), biais 3, puissance de 2, 100 images, test HZB (1) | **confirmés** |
| TSR : détection de géométrie fine | **corrigé** : éteinte par défaut, activée seulement avec le feuillage de la géométrie virtualisée de l'app de référence ; « 0,6 » et « 200 » **non retrouvés** ; 0,037 et 16 confirmés |
| Types de texture virtuelle : 6 | **corrigé** : 8 |
| Vent : source ponctuelle `1 − (d/R)²` | **confirmé** (appliqué à la vitesse et aux rafales) |
| Réglage l'éclairage global de l'app de référence « force d'occlusion du feuillage 0,7 » ; « modèles dépréciés en 5.7 » | **non revérifiés** |

