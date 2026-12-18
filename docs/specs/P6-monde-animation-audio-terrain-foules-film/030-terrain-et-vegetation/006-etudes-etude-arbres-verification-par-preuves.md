# Étude de recherche : les arbres et les buissons en temps réel et en cinéma — partie 4/4 : vérification par preuves
Index : [etude-arbres.md](002-etudes-etude-arbres.md)

Date : 2026-12-15. Agent : recherche (DEC-140, DEC-313). Demande du mainteneur : « vérifier les specs avec des preuves sur internet des meilleures techniques, optimisées et performantes, avec le meilleur rendu ». Cette partie reprend chaque technique retenue et chaque chiffre des parties 1 à 3, cherche la preuve, et dit si la technique est confirmée, complétée, remplacée ou corrigée. Les parties 1 à 3 sont mises à jour en conséquence ; en cas de désaccord, **cette partie fait foi**.

## 12. Méthode et lectures

Marques, comme avant : **source** (page ou papier ouvert le 2026-12-15, avec sa date), **rapporté** (résumé secondaire), **inférence** (mon raisonnement), **non vérifié**.

**Verdicts** (un seul mot par ligne des tableaux) :
- **PROUVÉ** : une source publiée mesure ou démontre l'affirmation, avec son matériel.
- **APPUYÉ** : des sources concordent, mais personne n'a publié de comparaison directe : « le meilleur » n'est pas démontré, seulement « le mieux soutenu ».
- **COMPLÉTÉ** ou **REMPLACÉ** : une technique publiée, plus récente ou plus fine, change le choix sur un point (dit lequel).
- **CORRIGÉ** : l'ancienne rédaction était fausse ; la correction est dite.
- **NON PROUVÉ** : aucune source trouvée ; la valeur reste une cible ou une hypothèse.

**Lus en entier ou presque (texte extrait, pas seulement le résumé)** :
- Kuth et coll., « Real-Time GPU Tree Generation », HPG 2025 (PDF de 11 pages, **lu en entier hors annexes**).
- Apple, « Metal Feature Set Tables », daté du 2026-10-23 (PDF de 18 pages, tableaux de familles et limites).
- Diapositives de Guerrilla, « GPU-based Procedural Placement », GDC 2017 ; diapositives « 4 Million Acres », GDC 2019 (AMD GPUOpen).
- Savine et coll., « Robust Height–Diameter Allometries for 41 European Tree Species », Eur. J. Forest Res. 145 (2026), version d'auteur.
- Gasch et coll., « Multiresolution Foliage Rendering » (CEUR-WS, volume 2719, date de parution non vérifiée), début ; Gasch et coll., Entropy 20(4), 2018 (page de résumé et tableaux).
- Tallo (Jucker et coll., Global Change Biology 28, 2022), l'app de référence (docs des assemblages et du feuillage), billets de NVIDIA et de Microsoft, texte de la proposition Vulkan.

**Budget** : environ 50 recherches et 30 pages ou PDF ouverts. **Non lus** : les diapositives de Guerrilla sur la végétation (GDC Vault, accès payant), les papiers complets de RiLoD, de Li et coll. (2025), de Conti et coll. (2019), et la thèse de Cal Poly (2026).

## 13. Les techniques retenues, une par une

| # | Technique retenue (où dans l'étude) | Verdict | Preuve (source, date) | Ce que cela change |
|---|---|---|---|---|
| T1 | Feuilles en **géométrie opaque**, sans test alpha (2.1, EX-A1) | **APPUYÉ** | Le feuillage de l'app de référence est en vrais triangles (doc, titrée 5.9, expérimentale). BroadLeaf (Tencent, GDC 2023) rend chaque feuille en triangles : **102 images/s contre 76**, **630 Mo contre 1 146 Mo**, **2,5 ms contre 5,7 ms** pour le feuillage face à la géométrie virtualisée de l'app de référence sur une scène (RTX 3090, DirectX 12, dans la version 5 de l'app de référence) ; chiffres **de l'auteur**, scène unique, interview du 2023-08-29 (80.lv) ; pas de papier, pas de licence. Herbe en géométrie vraie, ≈ 7 triangles par brin (diapositives GDC 2019, jeu de tir à la première personne). | Aucun banc indépendant ne compare géométrie et carte alpha sur le même GPU : **B-arbres-2 reste nécessaire**. Ne pas dire « prouvé meilleur ». |
| T2 | **Assemblages à deux couches**, pièces partagées, valeur par instance de pièce (2.2, EX-A2) | **APPUYÉ** | Disney, « Zootopia » (SIGGRAPH 2016) : instanciation « au niveau de l'arbre » ou « de la feuille » selon le plan, **plus de 7,7 millions d'arbres** dans des plans d'essai, 41 espèces de buissons et plantes, 36 arbres de vedette. L'app de référence : une seule couche, pas d'assemblage dans un assemblage, **chaque assemblage garde sa copie des données de pièces**, pas de donnée par instance dans le graphe de matière (doc, relue). HPG 2025 : **34,8 Go de maillage équivalent depuis 51 Ko** de paramètres. | La limite d'L'app de référence est confirmée mot pour mot. Le gain d'un partage entre assemblages reste une **inférence** (aucun chiffre publié). |
| T3 | **Vent hiérarchique** (tronc, branches, feuilles) par os ou pivots, fréquence décroissante (2.5, EX-A5) | **APPUYÉ** | Habel et coll. (EG 2009) ; Disney emploie **un algorithme de bruit de feuilles d'Habel (2009, présentation SIGGRAPH ; lien exact avec le papier EG non vérifié)** pour le mouvement ambiant de ses arbres (Zootopia, 2016) ; Sucker Punch : plantes « équipées d'articulations qui répondent au vent local », bruit de rafale commun aux arbres, buissons et herbe (blog PlayStation, 2021-01-12) ; l'app de référence : 100 000 os ≈ 0,1 ms, matériel non nommé (doc). HPG 2025 : os **implicites**, un par segment, vent par bruit de Perlin à l'amplitude du rayon et à la fréquence en 1/√longueur ; 16,5 mille os pour un seul arbre (mais l'arbre est **régénéré à chaque image**). | « Os valent mieux que décalage libre » repose sur la raison écrite d'de l'app de référence (bornes de tri) : **aucun banc public**. Notre vent par os reste le bon choix pour l'arbre conservé ; la méthode de HPG ne vaut que pour un arbre régénéré. |
| T4 | **Tri GPU complet**, sans parcours processeur (2.1, EX-A3) | **CORRIGÉ** | Haar et Aaltonen, « GPU-Driven Rendering Pipelines » (SIGGRAPH 2015). Guerrilla : placement de toute la nature sur GPU, **plus de 500 types, plus de 100 000 objets, ≈ 250 µs de charge GPU moyenne** (diapositives GDC 2017, **matériel non indiqué**). Sucker Punch, 2025-10-23 : plus d'un million d'éléments réduits à ≈ 60 000, par enchaînement de calculs « sans processeur » — **mais le billet écrit que le résultat est relu par le processeur pour construire les listes de commandes**. | Yōtei n'est **pas** un exemple de zéro lecture (D13). Notre chaîne (arguments de dessin écrits par le GPU) va plus loin. Les ≈ 250 µs de Guerrilla appuient le peuplement fait **une fois à l'arrivée d'une cellule**. |
| T5 | **Élagage stochastique** des feuilles, agrandissement plafonné (2.3, R2) | **COMPLÉTÉ** | Cook et coll., Pixar 2007 : on retire des feuilles au hasard et on agrandit les autres (exemple cité par un résumé de recherche : feuilles 10 fois plus grandes ; papier non relu). Gasch et coll. (Entropy, 2018) : un **ordre de retrait calculé hors ligne** par importance visuelle donne, sur un chêne, une erreur de **3,7 / 4,5 / 5,3 %** (50 / 25 / 10 % de feuilles gardées) contre **19,8 / 25,3 / 32,3 %** pour l'élagage au hasard, mais en ≈ 4 000 à 4 900 s contre 80 à 86 s ; mesure **faite avec leur propre métrique**, petit jeu de modèles. Suite en temps réel (CEUR-WS 2719) : ajout et retrait de feuilles selon cet ordre, avec des **courbes d'images par seconde** (matériel non lu). BroadLeaf : **hiérarchie de feuilles fusionnées niveau par niveau** (« forêt de niveaux de détail »), choisie par feuille sur GPU (mesh shaders). | Rang par **hachage** = défaut rapide et sans stockage. Pour chaque **modèle de base** (6 à 12 par espèce), un **rang précalculé** (importance) devient une option : à départager par B-arbres-5. Ni l'un ni l'autre n'est publié avec du **vent** : BroadLeaf est statique (aveu de l'auteur) ; **non prouvé** avec animation. |
| T6 | **Voxels** pour le lointain (2.3, R3) | **NON PROUVÉ** (meilleur) | Seule source : la doc de l'app de référence (briques 4×4×4, au plus 128 par grappe, expérimental, « généralement mieux que les triangles », sans chiffre). BroadLeaf dit que la géométrie virtualisée de l'app de référence **manquait des feuilles lointaines** — mais en 2023, donc **avant** le feuillage voxel d'de l'app de référence : ne le contredit pas. | Aucune preuve que les voxels battent une forêt de niveaux de feuilles (T5) ou des grappes simplifiées. **B-arbres-4 doit inclure la forêt de niveaux de feuilles.** |
| T7 | **Imposteur** seulement en repli (2.3, chemin C) | **APPUYÉ** | Toujours utilisé en production : diapositives GDC 2019 : 8 directions, un quad tourné vers la caméra avec compensation de perspective, **deux directions voisines mélangées**, profondeur cuite pour les ombres, 2 triangles par arbre. Nouveauté académique : **RiLoD** (Wu, Zeng, Zhu, Wang ; EGSR 2025, Computer Graphics Forum 44(4), DOI 10.1111/cgf.70183) : imposteur **rééclairable** avec niveaux de détail et remplissage des trous ; **chiffres non lus**, animation du vent **non traitée dans le résumé**. | Le repli peut viser RiLoD (éclairage dynamique) au lieu de l'octaédrique ancien ; **à mesurer** (nouvelle ligne de B-arbres-4). |
| T8 | **Gaussiennes** écartées pour le dessin de base (2.3) | **APPUYÉ** | DynamicTree (arXiv 2510.22213, 2025-10-25) : anime des arbres reconstruits en les liant à un maillage déformé ; **aucun chiffre d'images par seconde** dans la page, code et licence **non confirmés**. « Wind on Trees » (arXiv 2609.17810, 2026-09-15) : les modèles 4D appris **ne retrouvent pas** la physique du vent (amortissement « pas du tout retrouvé »). | Reste une **piste d'import** (capturer un arbre réel). |
| T9 | **Fondu stochastique** de niveaux de détail ; alpha haché sur le repli (2.4) | **APPUYÉ** | Wyman et McGuire, I3D 2017 ; suite IEEE TVCG 2019. Demande de brevet US 2018/0158233 (n° 15/806144, déposée 2017-11-07) : **demandeur NVIDIA**, inventeurs Wyman et McGuire, priorité 2016-12-05 ; brevet délivré 10417813 (titulaire du titre délivré **non vérifié**). | Brevet **confirmé comme NVIDIA** (seul le titulaire du titre délivré reste à lire). À confier au conseil. |
| T10 | **Transmission par feuille**, ombre de transmission (2.6, EX-A6) | **CORRIGÉ** | Habel, Kusternig, Wimmer (EGSR 2007). Le brevet US 7 589 723 « Real-time rendering of partially translucent objects » est de **Microsoft** (inventeurs Wang, Yang, Guo, Shum ; dépôt 2005-07-25, délivré 2009-09-15) : **autre méthode** (cartes de paramètres mesurées), **sans lien établi avec Habel** ; Google Patents le donne « expiré » (statut **supposé**, pas une conclusion juridique). | La ligne de la partie 1 qui liait ce brevet au papier d'Habel était **fausse**. Brevet à lire par le conseil, pas un obstacle établi. |
| T11 | **Ombres en couches**, pose de repos figée, invalidation quantifiée (2.7, EX-A7) | **APPUYÉ** (en partie **NON PROUVÉ**) | L'app de référence : les ombres virtuelles demandent de couper l'animation au loin (doc). Unity (2018) : coupures à ≈ 15 m et ≈ 25 m. HPG 2025 : **fusion des passes** (générer une fois pour l'image et l'ombre : 3,13 ms → 4,72 ms avec ombres), nœuds d'ombre à niveau de détail plus bas, sans pixel shader. | Rien ne mesure « pose de repos figée » ni « quantifiée en puissances de 2 » : **inférence**, B-arbres-7. |
| T12 | **Génération procédurale** GPU (2.9, chemin A') | **PROUVÉ** (le coût) / **CORRIGÉ** (la portée) | HPG 2025, tout lu : voir 14.1. | HPG **régénère chaque image** : contraire à D16. Notre peuplement conservé est la bonne base ; HPG reste l'option A' pour un arbre qui change. |
| T13 | Base **compute + dessin indirect** ; mesh shaders en option (3.3) | **CORRIGÉ** | La phrase « aucun banc publié ne prouve qu'un mesh shader bat compute + indirect pour des arbres » est **fausse** : un mémoire de master (Cal Poly, juin 2026, forêt procédurale dans un cadre NVIDIA) conclut que le **pipeline à meshlets bat les autres** ; le calcul indirect ne bat l'instanciation classique que « dans certains cas » ; **aucun chiffre, aucun GPU dans la page**. BroadLeaf choisit les niveaux avec des mesh shaders ; HPG utilise des nœuds de maillage. Apple : les mesh shaders existent dès Apple7, **accélérés par le matériel depuis Apple9** (Apple, tech talk). | **B reste la base sur Apple8** (le dessin de maillage indirect n'y existe pas). Mais **A passe de « option » à « premier banc sur tout matériel qui le porte »** (B-arbres-13, priorité haute). |
| T14 | **Rayons** pour le cinéma : grappes, TLAS partitionnée, micro-cartes d'opacité (2.12, EX-A13) | **PROUVÉ** (sur D3D12/NVIDIA) | Voir 14.2. | Pas de TLAS partitionnée trouvée dans Metal : **NON PROUVÉ** pour Apple. |
| T15 | **Table d'espèces** et contrôle de taille (2.15, 3.6, EX-A8) | **REMPLACÉ** | Voir 15 : Tallo remplace les pages d'encyclopédie ; le « deux écarts-types de Jucker » est mal employé. | Corrections nécessaires de 3.6 et de `grove.size.sigma_limit`. |
| T16 | **Saisons** : couleur, chute graduelle, neige (2.11, EX-A10) | **APPUYÉ** | HPG 2025 : jaune → rouge → brun, **décalage saisonnier par feuille** pour que les feuilles tombent progressivement, fleurs et fruits (fraction des fleurs devient fruits), neige par pliage des tiges. SpeedTree : saison globale 0 à 1 sans chute. | Notre « chute par retrait de pièces » est cohérent avec HPG. Les **trois pigments** restent « résumé de recherche » : non prouvés ici. |
| T17 | **Peuplement statistique** : âge, compétition, agrégation (3.6) | **APPUYÉ** | Makowski et coll., « Synthetic Silviculture », ACM TOG / SIGGRAPH 2019 : compétition entre plantes dans un rayon, taux de croissance par type, **jusqu'à 90 000 plantes**, démonstration à ≈ 500 000 modèles (arbustes, conifères, feuillus) ; **texte intégral non lu**. Savine et coll. (2026) : avec la compétition, **l'arbre est plus haut pour un diamètre donné** (confirme le sens de notre « compétition »). Guerrilla : « écotopes » qui fixent espèces, répartition, couleur (GDC 2017). | Soutient l'approche ; les valeurs par défaut restent des cibles. |
| T18 | **Interaction**, abattage, rupture (2.10) | **APPUYÉ** | Disney (2016) : nuages de points pour souffler des feuilles, branches pilotées par courbes ; Li et coll. (SIGGRAPH 2025, résumé). Aucun chiffre temps réel. | Inchangé : hors première version. |
| T19 | **Même famille** pour arbres et buissons (3.4, EX-A11) | **APPUYÉ** | HPG 2025 : « 1 200 **arbres et buissons** de 20 types » avec le même générateur (haies par splines) ; Makowski 2019 : arbuste, conifère, feuillu dans un même écosystème ; Disney : 41 espèces de buissons et plantes. | Les **dimensions** des buissons restent non prouvées (voir 15.3). |

## 14. Les chiffres, un par un : mesure publiée ou cible

### 14.1 Le papier HPG 2025, lu en entier

**Source** (HPG 2025, DOI 10.2312/hpg.20251168, licence **CC BY 4.0** pour le papier ; auteurs : Coburg University of Applied Sciences et AMD) :
- **Scène** : un parc de 6,6 hectares, **1 200 arbres et buissons de 20 types** (17 avec splines personnalisées) ; **RX 7900 XTX, pilote 24.30.31.03, 1920×1080** ; DirectX 12, graphes de travail avec nœuds de maillage.
- **Temps médians** sur un parcours caméra : **3,13 ms** pour générer les arbres uniques et les écrire dans le G-buffer ; **4,72 ms** avec la carte d'ombre ; **7,74 ms** pour l'image entière (herbe, effets, occlusion ambiante, reflets, lissage temporel). Cible de 8,3 ms tenue par un niveau de détail automatique.
- **Mémoire** : 34,8 Gio de maillage équivalent contre **51 Kio** de paramètres (704 octets par type d'arbre) ; **1,5 Gio de mémoire de travail** pour le graphe, valeur qui « varie fortement » selon l'architecture et le pilote. Un arbre complet : 3,6 millions de triangles de près, **8,7 mille** de loin.
- **Limites écrites** : pas de gestion automatique des intersections arbre-arbre (élagage par maillages posés à la main) ; l'astuce de regroupement des groupes de maillage « peut ne pas s'appliquer à d'autres architectures ou pilotes » ; matériel testé : un seul. Le communiqué de presse annonçant « RDNA 3 et plus, NVIDIA série 30 et plus » est **rapporté**, non lu dans le papier.
- **Code** : aucun dépôt de code trouvé ; **licence non vérifiée** (on ne reprend aucun code).

**Ce que cela prouve et ne prouve pas** (**inférence**) : la génération GPU tient en quelques ms pour ≈ 180 arbres à l'hectare, **mais chaque image la repaie** (aucune notion de scène immobile à coût nul). C'est le contraire de D16. Notre étage « peuplement une fois, tri, dessin » garde la propriété ; la génération « à chaque image » n'est utile que pour des arbres qui changent (croissance, saisons animées).

### 14.2 Matériel et rayons

| Fait | Verdict | Preuve (date) |
|---|---|---|
| Mesh shaders dès Apple7 ; **dessin de maillage indirect et tampons de commandes avec dessins de maillage : Apple9 seulement** | **PROUVÉ** | Apple, Metal Feature Set Tables (2026-10-23) |
| **Atomiques 64 bits** : Apple9 pour l'ensemble ; **Apple8 : minimum et maximum seulement, sur buffers et textures, et seulement sous macOS** | **PROUVÉ** et **COMPLÉTÉ** (« macOS seulement » manquait : un M2 sous iPadOS ne l'a pas) | idem, note 7 |
| Grille de maillage : **au plus 1 024 groupes** en Apple7 et Apple8, 1 048 575 en Apple9 ; 16 Kio de charge utile | **PROUVÉ** (nouveau) | idem, limites |
| Rayons : l'**interface de rayons existe dès Apple6** (calcul et rendu) ; l'**intersecteur accéléré par le matériel est « nouveau » dans la famille Apple9** (A17 Pro, M3) ; lecture du résultat sur la puce, mouvement par composante : Apple9 | **PROUVÉ** | idem ; Apple, tech talk 111375 (date non indiquée sur la page ; il parle de l'iPhone 15 Pro, donc 2023 ou après) |
| **Rayons et fonctions par pointeur dans un pipeline de rendu ne vont pas avec les mesh shaders** | **PROUVÉ** (nouveau) | idem, note 6 |
| Sur M2 Max (Apple8) | **CORRIGÉ** : la phrase « rayons matériels non supposés » devient : **l'interface de rayons marche (en calcul), sans unité matérielle** ; la vitesse n'est **pas mesurée** (**non vérifié**). | idem |
| **TLAS partitionnée, micro-cartes d'opacité, grappes** dans Metal | **NON PROUVÉ** : aucune ligne dans les tableaux d'Apple ; seul le « refit » existe (doc Metal 4). | idem |
| **Vulkan** : `VK_NV_partitioned_acceleration_structure` | **PROUVÉ** (existe, propre à NVIDIA, n° 571) ; **aucune version KHR ou EXT trouvée** | Registre et proposition Vulkan |
| **D3D12** : grappes jusqu'à 256 triangles et 256 sommets, TLAS partitionnée, modèle de shader 6.10 | **PROUVÉ** | Microsoft, 2026-10-28 |
| Échantillon de grappes (AMD RX 9070, **une seule configuration**) : 1,2 → 79 images/s ; construction 788 → 3,11 ms ; tracé 72,6 → 9,27 ms ; mémoire 7 519 → 774 Mio | **PROUVÉ** (nouveau) ; les auteurs **disent de ne pas attendre un tel gain en jeu** | idem |
| Forêt : **plus de 60 millions de plantes sur 25 km²** (échantillon `dx12_forest_ray_tracing`) | **PROUVÉ** ; ni images par seconde ni GPU | idem |
| Feuillage de NVIDIA à TLAS partitionnée | **PROUVÉ** (annonce, « en développement », **aucune date, aucun chiffre**) | NVIDIA, 2026-03-10 |
| **Micro-cartes d'opacité** : passe principale **7,90 → 3,58 ms (−55 %)**, mise à jour SHARC 1,99 → 0,89 ms, rayons de soleil 0,83 → 0,71 ms (−14 %) | **PROUVÉ** avec réserves : RTX 5080, **sortie 4K avec reconstruction à partir de 1080p**, **une scène, un GPU** ; certaines cartes **non cuites** (plafond de 0,5 Mo), cuisson sur processeur de 30 min à plusieurs heures | NVIDIA, 2025-05-15 |
| Micro-cartes : « jusqu'à 31 % » sur Mali G2 (Arm) | **rapporté** (page non rouverte) | Arm |

### 14.3 Chaque chiffre de budget : mesure ou cible

| Chiffre | Nature | Repère publié le plus proche |
|---|---|---|
| 1,25 / 2,25 / 3,8 / 7,7 ms par profil (section 4) ; sommes et pourcentages | **CIBLES** (arithmétique **contrôlée juste** : 0,20 + 0,70 + 0,20 + 0,10 + 0,05 = 1,25 ; etc.) | **Mesures** : HPG 3,13 ms (G-buffer), 4,72 (avec ombres), 7,74 (image entière), 1 200 arbres, RX 7900 XTX, 1080p. BroadLeaf : 2,5 ms de feuillage, RTX 3090 (nombre d'arbres de cette scène **non lu**). Guerrilla : ≈ 250 µs de placement. |
| 94 000 / 24 000 / 5 000 à 10 000 / plafond 30 000 arbres | **CALCUL** sur une densité **d'hypothèse** (300 arbres/ha) : arithmétique juste | **Densités publiées** : ≈ **182 arbres/ha** (HPG : 1 200 / 6,6 ha) ; ≈ **156 arbres/ha** (diapositives GDC 2019 : grille de ≈ 8 m, ≈ 16 000 arbres par km²). **300/ha n'a aucune source** : on le garde comme forêt dense, étiqueté « hypothèse ». |
| 8 à 40 os par arbre ; 6 000 à 1 000 000 feuilles ; 4 niveaux ; 0,15 de gigue | **CIBLES** | HPG : un seul arbre = 1,97 million de triangles de feuilles ; l'app de référence : 850 os (un arbre extrême). Aucune source ne fixe un nombre « bon ». |
| 100 000 os ≈ 0,1 ms ; 4×4×4 voxels, 128 briques ; taille d'animation 0,1 ; 29 Mo / 3,5 Go ; 36 → 2,7 Mo ; 500 000 instances ; 41 M triangles, 12 pièces, 2 160 instances, 850 os ; 65 000 pièces | **PUBLIÉ par l'éditeur** : **tous relus dans la doc de l'app de référence le 2026-12-15** (« 500 000 instances » est écrit « 500k instances de dizaines de variétés » ; « un à dix millions de **polygones** » par arbre) ; matériel non indiqué | aucune mesure indépendante |
| 60 images/s « sur PS5 de base » avec rayons ; « 95 % de l'écran est du feuillage » | **RETIRÉ** : l'annonce 5.7 de l'app de référence dit **« 60 images/s sur matériel de génération actuelle »**, sans plateforme ; la précision PS5 et le « 95 % » ne venaient que d'un article de presse : **non vérifiés** | de l'app de référence, annonce 5.7 (2025-11-12) |
| Ombre coupée à 15 m, végétation à 25 m | **PUBLIÉ** (Unity, 2018) ; **non rouvert** cette fois | — |
| −55 % (micro-cartes) ; « jusqu'à 31 % » | voir 14.2 | — |
| Alpha-to-coverage « meilleur », facteurs 8–15× de surdessin | **écartés** (aucune source) | — |
| Valeurs des profils (portées, distances, `grove.*`) | **CIBLES**, toutes à fixer par banc | Unity 15/25 m ; l'app de référence 0,1 |

**Règle** : aucun chiffre des parties 3 à 5 n'est une mesure de notre moteur ; ceux de la ligne « mesures » ci-dessus sont des mesures **d'autres équipes, sur leur matériel**, et ne se comparent pas entre eux.

## 15. Tailles réelles et buissons

### 15.1 La source de données : Tallo remplace les pages d'encyclopédie

**Source** : Jucker et coll., « Tallo : a global tree allometry and crown architecture database », Global Change Biology 28 (2022) :
- **498 838** arbres géoréférencés, **61 856** sites, **5 163 espèces** (88 % à l'espèce) ; diamètre de tronc de 1 à 770 cm ; hauteur de 1,3 à 115,8 m ; **rayon de couronne** de 0,05 à 24,25 m ; **311 326** arbres ont les trois mesures.
- Licence **CC BY 4.0** (archive Zenodo, DOI 10.5281/zenodo.6637599) : **compatible avec un usage dans une donnée du moteur, avec mention de la source**. Distribué en CSV avec description des champs.
- **Biais écrits** : forêts tropicales (179 175 arbres) et tempérées à feuilles larges (126 517) dominent ; **forêts boréales et de montagne : 37 espèces seulement** ; plantations très gérées et agroforesterie **exclues** ; 508 hauteurs et 490 rayons marqués suspects ; les télémètres laser sous-estiment un peu la hauteur.

**Conséquence** : Q-A3 est tranchée pour la table d'espèces : **Tallo (CC BY 4.0)** pour les rapports hauteur / diamètre / couronne par espèce, **un inventaire national** pour les peuplements d'Europe. Les conifères boréaux ou de plantation sont **mal couverts** : il faut un second jeu.

### 15.2 Remplacer le tableau d'encyclopédie

**Source** : Savine et coll. (2026), inventaire forestier national français : 269 460 hauteurs sur 49 120 placettes ; 41 espèces ; modèle de la forme Chapman-Richards (hauteur = 1,3 + a·(1 − e^(−b·D))^c) avec **densité du peuplement, diamètre quadratique moyen et structure** ; les 28 espèces sur 41 sont sensibles à la structure ; **mesurer 1 à 6 arbres par placette réduit l'erreur de 10 à 70 %**. Les coefficients des dix espèces principales sont publiés dans le papier (tableau 3) ; **licence de réutilisation non vérifiée**.

Hauteurs mesurées **de tous les arbres échantillonnés** (diamètre ≥ 7,5 cm, tous âges, taillis compris), échantillon d'étalonnage, tableau 1 :

| Espèce | Hauteur moyenne (m) | Hauteur maximale (m) |
|---|---|---|
| Hêtre commun | 20,2 | 47,1 |
| Épicéa commun | 21,7 | 48,4 |
| Sapin pectiné | 21,9 | 46,2 |
| Douglas | 23,6 | 49,4 |
| Chêne pédonculé | 18,8 | 43,2 |
| Chêne sessile | 21,0 | 44,0 |
| Pin sylvestre | 14,0 | 41,2 |

**Lecture** (**inférence**) : ce sont des **peuplements réels, jeunes et vieux mélangés** : la moyenne n'est pas la « hauteur adulte ». Elle **corrige** les valeurs d'encyclopédie de la partie 1 (par exemple le chêne « jusqu'à 20 m » de Wikipédia : l'inventaire mesure **43 m** au maximum). Le tableau 2.15 de la partie 1 est **remplacé** par celui-ci (les valeurs d'encyclopédie sont gardées comme repère de records, pas comme loi).

### 15.3 Le « deux écarts-types de Jucker » est mal employé : correction

La partie 2 (3.6, point 2) tirait la dispersion de taille d'un peuplement de l'écart-type logarithmique de **0,35 à 0,45 de Jucker (2017)**. **C'est faux** : ces nombres sont l'**erreur d'un modèle** qui prédit le diamètre à partir de H × CD (RMSE 9,7 cm, puis 8,1 cm), pas la dispersion naturelle des hauteurs d'un peuplement. Employé comme seuil (`grove.size.sigma_limit` = 2), ce chiffre accepterait un diamètre **2,5 fois trop gros ou trop petit** (e^0,9 ≈ 2,46, **inférence** : calcul). Remplacer par :
1. La **plage plausible par espèce** lue **dans Tallo** (par exemple du 5ᵉ au 95ᵉ centile de H, D et CR pour une même espèce), pas un nombre de sigmas global.
2. La **dispersion de hauteur d'un peuplement** : l'écart résiduel du modèle de Savine (**1,2 à 2,4 pour les dix espèces du tableau 3**, unité non relue, vraisemblablement des mètres), plus la structure du peuplement.
3. Le « coefficient de variation de 20 à 40 % » de 2.15 : **NON PROUVÉ** (résumés de recherche) ; **à calculer sur Tallo**, espèce par espèce.

### 15.4 Les buissons : où en est-on

**Ce qu'on a** (**source**) :
- **Conti et coll., Global Ecology and Biogeography 28(7), 2019** : **3 243 arbustes, 118 espèces, 49 sites** ; trois mesures par individu (diamètre basal, hauteur, diamètre de couronne) ; le meilleur modèle les combine (R² = 0,930) ; **la forme de croissance (« bioforme ») améliore l'ajustement** ; ces modèles visent les arbustes à plusieurs tiges, que les modèles d'arbres traitent mal. Données sur Dryad (DOI 10.5061/dryad.282bm46, auteurs Conti, Gorné, Zeballos, Lipoma et coll.) ; **le téléchargement demande une connexion et la page ne dit pas la licence** : **non utilisable tant que la licence n'est pas lue**.
- Un jeu chinois de **822 équations pour 167 espèces d'arbustes** (prépublication ESSD 2021, révision **non acceptée**) : **« usage scientifique non commercial »** : **inutilisable** pour nous.
- Huff et coll. (2017) : 7 espèces d'arbustes de Californie, surface de couronne comme variable (page USDA **non ouverte**, résumé de recherche).

**Ce qu'on n'a pas** : **aucune table de hauteur et de largeur par espèce d'arbuste, sous licence libre.** Les chiffres de « buissons » de la partie 3 (`grove.shrub.stems` = 5, bornes 1 à 20) sont des **cibles sans source**. **NON PROUVÉ.** Voies : (a) lire la licence du jeu de Conti ; (b) filtrer Tallo sur les petits ligneux (hauteur ≥ 1,3 m ; **présence d'arbustes dans Tallo non vérifiée**) ; (c) mesurer nous-mêmes sur un jeu d'espèces libre de droits.

**Comment les autres rendent les buissons** (**source**) : HPG 2025 : même générateur que les arbres ; Disney : 41 espèces ; Guerrilla : classes « arbres », « buissons », « sous-bois » dans les écotopes (diapositives GDC 2017) ; Sucker Punch 2025 : buissons dans les éléments triés. **Aucune de ces sources ne chiffre la taille d'un buisson.**

## 16. Ce que je propose de changer dans l'étude et dans la spec

| Proposition | Pourquoi (preuve) | Où |
|---|---|---|
| **P1** Ajouter l'option « rang de retrait **précalculé** par modèle de base » à l'élagage stochastique, et la « forêt de niveaux de feuilles » (BroadLeaf) comme concurrent de R1–R3 | T5, T6 | 3.2, B-arbres-4 et -5 (ajoutés, 7.3) |
| **P2** Passer le chemin A (mesh shaders) de « option de banc » à **banc prioritaire sur Apple9+, NVIDIA, AMD** ; B reste la base sur Apple8 | T13, 14.2 | 3.3, B-arbres-13 |
| **P3** Remplacer « rayons matériels non supposés » par « interface de rayons en calcul, sans unité matérielle sur Apple8 » | 14.2 | 2.12, 3.3 D |
| **P4** Table d'espèces : **Tallo (CC BY 4.0)** + inventaire ; `grove.size.sigma_limit` remplacé par une **plage par espèce** | 15.1 à 15.3 | 3.6, spec EX-A8, Q-A3 |
| **P5** Retirer le « 95 % de l'écran » et « PS5 » ; garder « 60 images/s sur matériel actuel » de l'app de référence | 14.3 | 2.1, 4 |
| **P6** Corriger : Yōtei **relit** vers le processeur ; le brevet de transmission est **Microsoft** | T4, T10 | 2.1, 2.6, Q-A6 |
| **P7** Ajouter RiLoD au banc des lointains ; noter que HPG **régénère chaque image** | T7, 14.1 | 2.3, 2.9 |
| **P8** Garder la **cible** de 2,25 ms (`game`), mais l'écrire « **non prouvée** : le seul repère mesuré proche est HPG, 4,72 ms pour 1 200 arbres uniques » | 14.3 | 4 |

Aucune de ces propositions ne retire une promesse d'un design validé (DEC-264) : la spec reste intacte, l'agent qui conduit tranche.

## 17. Ce qui reste non prouvé après cette passe

- **RAGE (Rockstar)** : **aucune source technique primaire trouvée** (confirmé : les pages « GTA VI » sont des sites tiers sans lien avec Rockstar ; les résultats « RAGE » sont presque tous le moteur d'un autre studio).
- **Frostbite** : seulement des exposés sur le terrain (2007 à 2012) ; **aucun exposé sur la végétation**. **Snowdrop** : vidéos et sessions de conférence sans détail technique. **Anvil** : seul « GPU-Driven Rendering Pipelines » (2015) est primaire, et il ne parle **pas** d'arbres. **Decima** : le titre de la session de Guerrilla sur la végétation (GDC 2018) est confirmé, **contenu non lu** (accès payant) ; celle de 2017 sur le placement est lue. **Ghost of Tsushima** : le remplacement du feuillage lointain par une image n'est **pas prouvé** (seul un fil tiers non officiel le dit) ; le blog officiel de 2021 **ne mentionne aucun niveau de détail** du feuillage lointain.
- **Vent d'arbre chez Pixar** : **aucune source publique** ; ce que l'on trouve est chez **Disney** (Zootopia, SIGGRAPH 2016 : bruit de feuilles d'Habel, branches pilotées par courbes). Pixar : élagage stochastique 2007 et un papier sur une production récente qui ne traite pas du vent des arbres. **NON PROUVÉ.**
- **TLAS partitionnée, OMM, grappes de rayons dans Metal** ; **vitesse des rayons logiciels sur M2 Max**.
- **Les voxels** comme meilleure représentation lointaine ; **la couche d'ombre figée** ; **l'élagage avec vent** ; **le nombre de variantes** ; **tout chiffre de budget**.
- **Dimensions des buissons** ; **dispersion de hauteur par espèce hors inventaire français** ; **licence de Savine (coefficients), de Conti (données), de RiLoD, de DynamicTree**.
- **L'app de référence** : les notes de version ne mentionnent ni voxels ni assemblages dans les résultats trouvés ; l'état exact en 5.8 reste **non vérifié** ; la doc relue est titrée 5.9. La version Agility SDK 1.722.0-preview de la partie 1 n'a pas été revérifiée.

## 18. Sources de cette partie (ouvertes le 2026-12-15 sauf mention)

**Papiers et exposés**
- Kuth et coll., HPG 2025 : https://diglib.eg.org/handle/10.2312/hpg20251168 ; texte : https://gpuopen.com/download/Real-Time_GPU_Tree_Generation.pdf (2025-06)
- Hu (Tencent), BroadLeaf, GDC 2023 : https://gdcvault.com/play/1028974/BroadLeaf-Real-Time-Cinematic-Rendering ; interview (2023-08-29) : https://80.lv/articles/broadleaf-developing-a-real-time-solution-for-rendering-trees/
- Gasch et coll., Entropy 20(4):213 (2018) : https://pmc.ncbi.nlm.nih.gov/articles/PMC7512728 ; « Multiresolution Foliage Rendering » : https://ceur-ws.org/Vol-2719/paper8.pdf (date de parution non vérifiée)
- Wu, Zeng, Zhu, Wang, RiLoD, EGSR 2025 : https://diglib.eg.org/handle/10.1111/cgf70183
- Diapositives GDC 2019, « 4 Million Acres » : https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd2-4-million-acres-serious-sam-4.pdf
- Diapositives Guerrilla, placement GPU, GDC 2017 : https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf ; session sur la végétation, GDC 2018 : https://www.gdcvault.com/play/1025530
- Haar et Aaltonen, GPU-Driven Rendering Pipelines, SIGGRAPH 2015 : https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf
- Keim, Simmons, Teece, Reisweber, Drakeley, Disney, SIGGRAPH 2016 (DOI 10.1145/2897839.2927469) : https://media.disneyanimation.com/uploads/production/publication_asset/135/asset/vegetation2016_v9.pdf
- Makowski et coll., Synthetic Silviculture, ACM TOG 38(4), SIGGRAPH 2019 : https://research.google/pubs/synthetic-silviculture-multi-scale-modeling-of-plant-ecosystems/
- Li et coll., DynamicTree, arXiv 2510.22213 (2025-10-25) : https://arxiv.org/abs/2510.22213 ; Chen et Lou, arXiv 2609.17810 (2026-09-15) : https://arxiv.org/abs/2609.17810
- Sucker Punch, billet de 2021-01-12 : https://blog.playstation.com/?p=345372 ; Ghost of Yōtei, 2025-10-23 : https://blog.playstation.com/?p=411201 ; vorticles, 2021-07-23 : https://gamedeveloper.com/design/using-vorticles-to-simulate-wind-in-i-ghost-of-tsushima-i-

**Matériel et rayons**
- Apple, Metal Feature Set Tables (2026-10-23) : https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf ; tech talk 111375 : https://developer.apple.com/videos/play/tech-talks/111375/ ; fil développeurs (famille Apple9) : https://developer.apple.com/forums/thread/744941 (2024-01)
- Microsoft, grappes et TLAS partitionnée (2026-10-28) : https://devblogs.microsoft.com/directx/clas-ptlas-preview/ ; proposition Vulkan : https://docs.vulkan.org/features/latest/features/proposals/VK_NV_partitioned_acceleration_structure.html
- NVIDIA, Mega Geometry et feuillage (2026-03-10) : https://developer.nvidia.com/blog/nvidia-rtx-innovations-are-powering-the-next-era-of-game-development ; micro-cartes d'opacité (2025-05-15) : https://developer.nvidia.com/blog/path-tracing-optimizations-in-indiana-jones-opacity-micromaps-and-compaction-of-dynamic-blass
- Mémoire de Cal Poly, 2026-06 : https://digitalcommons.calpoly.edu/theses/3294

**Moteurs**
- L'app de référence, doc du feuillage et des assemblages (titrées 5.9) : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage ; https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-assemblies ; annonce 5.7 (2025-11-12) : https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available

**Tailles réelles**
- Tallo : https://pmc.ncbi.nlm.nih.gov/articles/PMC9542605/ ; Zenodo : https://doi.org/10.5281/zenodo.6637599
- Savine et coll. (2026) : https://doi.org/10.1007/s10342-026-01925-2
- Conti et coll. (2019) : https://doi.org/10.1111/geb.12907 ; données : https://doi.org/10.5061/dryad.282bm46

**Brevets**
- Microsoft, US 7 589 723 : https://patents.google.com/patent/US7589723 ; NVIDIA, US 2018/0158233 : https://patents.justia.com/patent/20180158233
