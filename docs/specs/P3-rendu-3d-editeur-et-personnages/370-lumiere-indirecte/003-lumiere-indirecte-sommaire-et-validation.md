# Design — La lumière indirecte sans rayons : sondes, précalcul, occlusion et reflets

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 (décisions DEC-138, DEC-149, DEC-294 (7), DEC-323, DEC-326, DEC-331, DEC-348, DEC-349, DEC-364) |
| **Specs d'entrée** | `001-etude-reference.md` de ce dossier (lecture de l'app de référence, version 5.8) ; `002-etudes-etude-recherche-lumiere-indirecte.md` (état de l'art et brevets, 2026-12-19) ; brief `../000-presentation-du-chantier/` |
| **Crates concernées** | neuve : `t3dd_indirect` (moteur) ; neuve : `t3dd_test_scenes_indirect` (mires de la famille « lumière indirecte ») ; touchée : `t3dd_editor` (panneau) |
| **Designs dont celui-ci dépend** | validés : `012-graphe-de-rendu`, `013-shaders-et-pipelines`, `014-rendu-de-la-scene`, `015-eclairage-et-matieres`, `024-ombres-ciel-et-image`, `032-image-temporelle-et-montee-en-resolution` ; P2 : `gpu`, `mires` ; P1 : socle, réglages, commandes, ECS ; voisins : `369-niveaux-de-rendu`, `019-animation` (os des personnages), `026-particules` (lecteur du volume) |

Sources de ce design, lues le 2026-12-19 : la spec et l'étude de ce dossier en entier ; les parties
de `015` (§3.29, §4 : `AmbientProvider`, `SurfaceNeed`), de `024` (§3.10, §3.30, §3.30 bis, §3.42,
§3.72), de `032` (§3.14, §3.15, §3.10 bis), de `014` (vues, sections, niveaux de détail) ; l'étude de
brevets de `P10/022` (`002`) ; les études de Trillion3D rangées dans `015` (`009` à `012`) ; les
sources internet de l'étude `002`. Rien ici ne vient du source de l'app de référence : les constats
sur elle sont ceux de la spec `001`.

## Parties du document

| Partie | Contenu |
|---|---|
| [004-architecture-contrat-et-frontieres.md](004-architecture-contrat-et-frontieres.md) | 3.1 à 3.11 : vue d'ensemble, existant réutilisé, frontière avec `P10/022`, propriétaires, modules, contrat unique, ordre de l'image, qualité par terme, budget, table des chemins, vues multiples |
| [005-sondes-d-eclairage-et-precalcul.md](005-sondes-d-eclairage-et-precalcul.md) | 3.12 à 3.21 : volumes et cascades, capture, rallumage, codage, fuites, lecture par pixel, objets mobiles, ciel local, « rien ne change », précalcul |
| [006-occlusion-et-reflets.md](006-occlusion-et-reflets.md) | 3.22 à 3.28 : occlusion à l'écran et rebond proche, occlusion des personnages, sondes de reflets, reflets d'écran, chaîne de repli, plans de réflexion, cas limites |
| [007-api-execution-et-memoire.md](007-api-execution-et-memoire.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire |
| [008-commandes-et-reglages.md](008-commandes-et-reglages.md) | 9. Surface de commande ; Réglages ; Constantes |
| [009-stack-tests-et-bancs.md](009-stack-tests-et-bancs.md) | 10. Stack et dépendances ; Frontières non Rust ; 12. Plan de tests et de mesures |
| [010-ecarts-questions-et-lots.md](010-ecarts-questions-et-lots.md) | 13. Écarts, demandes, risques, questions ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Donner à toute surface une lumière indirecte **dynamique**, diffuse et spéculaire,
sans unité de rayons ni champ de distance (DEC-138, DEC-364). Elle suit les lumières, l'heure, le ciel
et la géométrie qui change rarement. Le même code, poussé à la convergence hors ligne, donne le
précalcul (DEC-364). L'occlusion et les reflets d'écran complètent le détail proche. Tout passe par
une seule interface, `AmbientProvider` de `015` (DEC-294 (7)). Rien ne coûte quand rien ne change.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| rayons (matériels ou logiciels), champ de distance de la scène, cache des surfaces, sondes d'écran, cache de lumière par hachage, reflets par rayons, débruitage associé | `P10-rendu-avance/022-eclairage-global` (frontière : §3.3) |
| capture et filtrage du ciel lointain (harmoniques, cube) | `024` §3.30 ; ce design le lit |
| lumière directe, arbre de lumières, matières, image des surfaces | `015` |
| couleur résolue de l'image d'avant, coupures d'historique | `032` §3.14, §3.15 |
| zones de réglages d'image (forme, priorité, fondu) | `024` §3.72 (`ImageZone`) ; ce design y ajoute une famille (demande R-LI-4) |
| valeurs par niveau de rendu | `369-niveaux-de-rendu` |
| pose des personnages | `019-animation` |

**La frontière avec `P10/022` en une phrase.** P3 met à jour ses sondes **sans tracer la scène** :
il capture les surfaces par tramage, puis les rallume par calcul ; P10 ajoute un **traceur** (rayons
et champ de distance), qui remplace la capture comme source et ajoute ce que la capture ne voit pas
(objets mobiles hors de l'écran, reflets hors de l'écran sans sonde), derrière la même interface
(§3.3).

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais
un modèle (DEC-323). Hors rayons et champ de distance, il n'a que de l'indirect cuit, un seul ciel
capturé d'un point, et un éclairage global à l'écran obsolète (`001` §13).

| Ce que le système fait mieux | Constat de la spec | Mesure qui le montrera |
|------------------------------|--------------------|------------------------|
| **indirect dynamique sans rayons** : lumières, heure et ciel changent l'indirect en moins de `indirect.probes.relight_images` images (8 par défaut), sans recuire ; Unreal hors rayons n'a que du cuit | §13 (barre absente), LIN-F9 | B-li-10 (latence du rallumage) ; B-li-1 (écart à la référence tracée) ; **C-11** |
| **aucune passe plein écran de composition** : le terme indirect se lit dans la passe de lumière de `015` ; Unreal relit et réécrit la couleur de scène trois à quatre fois | LIN-F5 | B-li-5 (octets lus et écrits par image) ; **C-10** |
| **aucune saccade de capture** : capture et rallumage sous budget, fondus ; Unreal gèle le fil de rendu à chaque capture | LIN-F1, LIN-F7 | B-li-3 (pire image pendant 100 captures : sous le budget + 0,5 ms) |
| **scène immobile ≈ 0** : aucune passe des sondes, de l'occlusion ni des reflets quand rien ne bouge ; Unreal refait occlusion, reflets et plan à chaque image, et tourne la capture temps réel sans fin | LIN-F2, LIN-F8, §4.3 | B-li-2 ; `still_scene_submits_no_indirect_pass` ; **C-5** |
| **qualité dite et sans plafond caché** : un réglage par terme, la zone ne fait que baisser, la qualité effective s'affiche ; Unreal plafonne au minimum de deux boutons, et son aide ment | LIN-F4 | `effective_quality_is_reported_per_term` |
| **sondes de reflets sans plafond fixe et rallumées** : taille par sonde, atlas octaédrique, ajout sans copie ; une sonde figée pèse 2 à 3 fois moins à même finesse (calcul) ; Unreal : 341 au plus, une seule taille, copie complète à l'ajout, reflets figés | LIN-F7, INV-7 | B-li-7 (mémoire, temps d'ajout) |

**Ce que le design apporte à C-10 et C-11 ensemble** (DEC-069). C-10 : aucune passe de composition,
travail nul au repos, budget par terme ; la cible publiée pour l'ensemble des termes est **au plus 60 %**
du temps de carte des passes équivalentes d'Unreal (occlusion, composition, reflets d'écran, capture
du ciel) sur `bench/cmp-lumiere-indirecte`, à même niveau. C-11 : un indirect qui suit la lumière, là
où Unreal hors rayons n'a que du cuit ou rien ; l'écart à la référence tracée (FLIP, T-RND-28) est
publié par B-li-1. Un gain d'images obtenu avec une image moins juste n'est pas un gain : B-li-1 et
le banc de comparaison se lisent ensemble.

**Face à l'éclairage global logiciel d'Unreal** (Lumen sans rayons matériels, défaut de ses modèles de
projet). C'est la barre réelle de l'image, au-dessus de son mode sans éclairage global. P3 a un
**retard attendu** sur trois points, dit et mesuré :

1. un objet mobile hors de l'écran ne renvoie pas de lumière ;
2. un reflet de ce qui est hors de l'écran n'existe que près d'une sonde de reflets ; ailleurs, le ciel ;
3. le détail fin entre deux sondes vient de la seule occlusion d'écran.

P3 vise mieux sur le coût, sur le repos (zéro passe) et sur le suivi de l'heure. B-li-1 et
`bench/cmp-lumiere-indirecte` publient l'écart FLIP et le temps de carte contre Lumen logiciel. Ce
retard se ferme en `P10/022` (traceur, champ de distance, reflets par rayons).

## 2. Exigences reprises des specs

### `001-etude-reference.md`, §14

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 un seul terme indirect, versionné, quelle que soit la source | §3.6 : `IndirectQuery`, `indirect_light`, `ambient_version` |
| EX-2 aucune capture ne gèle ; coût borné, visible, réglable ; fondu | §3.9, §3.13, §3.24 ; B-li-3 |
| EX-3 ciel immobile sans coût ; recalcul au seuil, en tranches | `024` §3.30 capture au seuil ; ici : rallumage seulement à la version du ciel (§3.19) |
| EX-4 la lumière du ciel suit la zone ; plusieurs zones sans saut | les sondes portent l'occlusion locale du ciel (§3.18) ; volumes locaux et cascades fondus (§3.12) |
| EX-5 l'occlusion ne touche que l'indirect | §3.6 : appliquée dans `indirect_light` seulement ; INV-5 ne tient plus ; essai `occlusion_never_darkens_direct_or_emission` |
| EX-6 ordre de repli dit, confiance par pixel, sans saut | §3.26 |
| EX-7 reflets d'écran sur `previous_resolved`, pré-exposition, rejet aux coupures | §3.25 |
| EX-8 sondes cuites et en direct cohabitent | §3.24 : un mode par sonde, une réserve commune |
| EX-9 aucune borne figée | §9 Réglages ; table des constantes : formats seulement |
| EX-10 coût par terme lisible, budget avec repli ordonné | §3.9 ; `indirect.cost` ; vue de diagnostic |
| EX-11 sans source : zéro dit | §3.6 ; `indirect.status` |
| EX-12 scène immobile ≈ 0 ; termes liés à la caméra déclarés | §3.19, §3.22, §3.25 |
| EX-13 un estimateur et une précision pour les harmoniques du ciel | `024` §3.30 ne garde qu'une capture ; ici une seule intégration (§3.15) |
| EX-14 chemin lu au démarrage, tous écrits, aucun trait supposé | §3.10 |
| EX-15 un seul mécanisme pour les objets mobiles, sans pilote processeur par objet | §3.17 : lecture du volume par pixel |
| EX-16 tout pilotable et réglable | §9 |

| Question | Réponse |
|----------|---------|
| Q-1 indirect dynamique sans rayons | sondes à surfaces capturées par tramage, rallumées par calcul (§3.13, §3.14) ; ZH3 (§3.15) ; mise à jour par budget, priorité à ce que l'image lit ; fuites bornées par moments de distance et sondes déplacées (§3.16), mesurées par B-li-4 |
| Q-2 champ de distance | aucun en P3 (DEC-364) ; celui de `P10/022` (DEC-349) |
| Q-3 reflets d'écran | sur l'image résolue précédente de `032` (DEC-364) ; retard d'une image, compensé par la reprojection du point touché (§3.25) |
| Q-4 sondes cuites et en direct | même réserve, même règle : priorité, puis plus petite en premier, fondu au bord ; une sonde cuite qui reçoit sa capture neuve se fond sur `indirect.reflections.blend_images` (§3.24) |
| Q-5 plans de réflexion | reflets projetés par pixel par défaut, sans seconde scène ; vue miroir de `014` en option, sous budget et seulement quand elle change (§3.27) |
| Q-6 précalcul avant P10 | le même code de sondes poussé à la convergence hors ligne (DEC-364) ; outil `indirect.bake` (§3.20) |
| Q-7 où vit la capture du ciel | le ciel lointain : une capture par scène (`024` §3.31) ; l'occlusion locale du ciel : dans chaque sonde (§3.18) ; deux vues lisent les mêmes volumes ; une vue lointaine a ses cascades (§3.11) |
| Q-8 précision du ciel, soleil fort | sans disque solaire (`024`) ; une intégration unique en flottants 32 bits sur la carte (§3.15) ; B-li-1 compare à la référence tracée |
| Q-9 occlusion à l'écran | une méthode : masque de visibilité ; résolution par niveau ; historique court, coupé aux coupures de `032` (§3.22) |
| Q-10 ombres de capsules | oui, possédées ici : sphères et capsules des personnages, pour l'indirect **et** pour l'ombre directe douce au-delà des cartes d'ombre (§3.23) ; `024` multiplie sa visibilité par elle (demande R-LI-13) |
| Q-11 composition | dans la passe `shade` de `015`, une seule écriture (§3.6) ; aucune copie de la couleur de scène |
| Q-12 deux boutons de qualité | un réglage par terme ; la zone ne fait que baisser ; qualité effective affichée (DEC-364, §3.8) |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Réponse |
|---------|---------|
| DEC-138 (1) : lumière indirecte dynamique sans rayons, occlusion, reflets ; précalcul pour appareils modestes et web | parties 3 à 5 |
| DEC-149 : aucun réservoir | les sondes stockent de la lumière ; aucun choix probabiliste entre candidats gardé (§3.14) |
| DEC-294 (7) : précalcul par la même interface, qui coupe la mise à jour | modes `captured` et `baked` (§3.20) |
| `015` E-R8 : fournir `indirect_light` par `AmbientProvider`, demander l'image des surfaces, porter les reflets d'écran | §3.6, §3.25 ; demandes R-LI-1 et R-LI-2 (§13) |
| `015` : la ligne `t3dd_indirect` de `tools/crates.tsv` écrite par le lot qui crée la crate | lot L1 |
| `024` §3.30 bis : ce que la lumière indirecte reçoit ; R-OCI-13 (brevet US 12,263,404) | §3.2, §3.18 ; aucune carte du dessus |
| `032` EX-13 : `previous_resolved`, seul lecteur | §3.25 ; la mention « (P10) » de `032` devient « P3 puis P10 » (demande R-LI-5) |

## 3. Architecture

### 3.1 à 3.11 Vue d'ensemble, contrat, ordre de l'image, qualité, budget, chemins, vues
[004-architecture-contrat-et-frontieres.md](004-architecture-contrat-et-frontieres.md)

### 3.12 à 3.21 Les sondes d'éclairage et le précalcul
[005-sondes-d-eclairage-et-precalcul.md](005-sondes-d-eclairage-et-precalcul.md)

### 3.22 à 3.28 L'occlusion et les reflets
[006-occlusion-et-reflets.md](006-occlusion-et-reflets.md)

## 4. API publique
[007-api-execution-et-memoire.md](007-api-execution-et-memoire.md)

## 5. Modèle d'exécution
[007-api-execution-et-memoire.md](007-api-execution-et-memoire.md)

## 6. Mémoire
[007-api-execution-et-memoire.md](007-api-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | les composants (`LightProbeVolume`, `ReflectionProbe`, `PlanarReflector`, `BodyOccluders`) sont des données de l'ECS ; les réserves de la carte sont indexées par handles générationnels ; aucun `Rc` ni `Arc` dans le monde | revue du lot L1 ; contrôle du graphe des crates |
| D2 | oui | extraction par les workers de la piste, par blocs ; planification des captures et des rallumages en tâches courtes sans verrou ; aucune liste « sale » globale à verrou (LIN-F1) | `capture_scheduler_takes_no_lock` ; revue (aucun `std::thread`) |
| D3 | oui | la planification de l'image N lit les faits de N−1 ; aucune lecture de la carte attendue (les harmoniques ne remontent jamais au processeur) | `indirect_never_waits_for_a_readback` |
| D4 | oui | zéro allocation dans les nœuds de la piste et le point de service ; réserves de la carte dimensionnées au chargement, agrandies hors de l'image | `indirect_service_allocates_nothing` |
| D5 | non | sans objet : réflexion seulement pour les composants et les réglages, par les macros du socle | — |
| D6 | oui | une recette par passe, axes `Constant` seulement (codage, qualité par niveau) ; toutes les variantes préparées au chargement ; la passe de lumière de `015` ne gagne qu'un axe (fournisseur présent ou non), aucune politique de carte de lumière (LIN-F9) | `every_indirect_variant_is_prepared_at_load` ; C-3 |
| D7 | oui | captures en dessins indirects de `014` par lots de sondes ; tout le reste en calcul lancé par la carte ; aucun dessin par objet | B-li-3 (lancements par image) |
| D8 | oui | toutes les ressources par image sont du graphe ; réserves et historiques déclarés ; barrières et file asynchrone décidées par le graphe | revue ; `indirect_passes_declare_their_reads` |
| D9 | non | sans objet : aucun script | — |
| D10 | oui | aucun recuit pour une lumière ou une heure qui change (mode `captured`) ; précalcul incrémental par brique, rechargé à chaud | `bake_rebuilds_only_changed_bricks` ; B-li-9 |
| D11 | oui | l'outil de précalcul tourne en tâche de fond de l'éditeur ou en processus sans fenêtre ; sa chute n'emporte pas l'éditeur | `bake_crash_leaves_the_editor_alive` |
| D12 | oui | positions des sondes relatives à l'origine des cascades, en `f64` côté processeur ; cascades centrées sur la caméra, recentrées par pas entiers de cellule | `far_from_origin_probes_are_stable` ; mire `mires-indirect-echelle` |
| D13 | oui | données précalculées lues sans désérialisation (rkyv), par brique, en fond, avec la cellule du monde | `baked_bricks_load_without_copy` |
| D14 | oui | une crate, modules derrière des fonctions de compilation ; aucun générique public | carte des crates ; C-1 |
| D15 | oui | budget de temps de carte par terme ; repli ordonné dit ; aucune capture d'un bloc | B-li-3 |
| D16 | oui | rien ne s'enregistre quand ni lumière, ni ciel, ni géométrie, ni caméra ne bougent ; termes d'écran gelés après convergence | `still_scene_submits_no_indirect_pass` ; B-li-2 |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `LIN-F1` capture qui gèle (haute) | captures par tramage en lots, sous budget, fondues ; aucune portée synchrone ; aucune lecture de la carte (§3.13, §3.24) | B-li-3 |
| `LIN-F2` capture temps réel sans test (moyenne) | `024` capture au seuil ; nos sondes rallument seulement à une version changée (§3.19) | B-li-2 |
| `LIN-F3` ciel aveugle à la scène proche, un seul point (haute) | occlusion du ciel et rebond dans chaque sonde (§3.18) ; aucune intensité baissée à la main | B-li-1 (intérieur, vallée) |
| `LIN-F4` deux boutons, minimum caché, aide fausse (haute) | un réglage par terme, zone qui ne fait que baisser, qualité effective dite (§3.8) | `effective_quality_is_reported_per_term` |
| `LIN-F5` composition en passes plein écran (haute) | lecture dans `shade` de `015` (§3.6) | B-li-5 |
| `LIN-F6` reflets d'écran : retard, coupure franche (moyenne) | reprojection du point touché, confiance continue, repli fondu (§3.25, §3.26) | B-li-6 |
| `LIN-F7` sondes de reflets exclusives, une taille, plafond 341 (haute) | réserve en atlas, taille par sonde, modes mêlés, capacité réglable, ajout sans copie (§3.24) | B-li-7 |
| `LIN-F8` plan de réflexion qui rend une scène à chaque image (haute) | reflets projetés par pixel par défaut ; vue miroir seulement quand elle change (§3.27) | B-li-6 ; `still_mirror_renders_nothing` |
| `LIN-F9` précalcul lent, permutations (haute) | un seul code ; aucune carte de lumière ; précalcul sur toute carte graphique, Mac compris (§3.20) | B-li-9 |
| `LIN-F10` trois mécanismes pour les objets mobiles (moyenne) | un seul : le volume lu par pixel (§3.17) | revue |
| `LIN-F11` occlusion du ciel par champ de distance limitée (moyenne) | occlusion du ciel dans les sondes, portée = celle des cascades ; champ de distance à P10 | B-li-1 |
| `LIN-F12` précision incohérente entre captures du ciel (basse) | une seule capture (`024`), une seule intégration (§3.15) | `sky_irradiance_matches_one_estimator` |
| `LIN-F13` valeurs figées (moyenne) | toutes en réglages (§9) | contrôle `hardcoded` |
| `LIN-F14` quatre voies d'occlusion (basse) | deux, qui ne se recouvrent pas : écran (contact) et personnages (hors écran) ; la grande échelle est dans les sondes (§3.22, §3.23) | revue |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.10).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-1` pilotage par la carte | MUST | oui, pour les captures | dessins indirects de `014`, vues de capture en lots (§3.13) | à mesurer (B-li-3) |
| `T-RND-29` rien ne bouge, rien ne coûte | MUST | oui | versions par terme (§3.19) | à mesurer (B-li-2) |
| `T-RND-28` banc de calibration (FLIP, tracé de chemins) | MUST | oui | référence de B-li-1 | à mesurer |
| `T-RND-40` niveaux de rendu | SHOULD | oui | valeurs par niveau de chaque réglage marqué (§9) | à mesurer |
| `T-NON-1` aucun réservoir | interdit | respecté | §3.14 | revue à chaque lot |
| illumination globale sans rayons matériels (brief, « Rendu », repli par sondes) | SHOULD | oui | §3.12 à §3.20 | à mesurer |
| `T-RND-19` débruitage joint | SHOULD | non ici | `P10/022` | — |
| `T-FILM-9` passes de composition (éclairage indirect) | MUST | pour sa part | `indirect_light` rend diffus et spéculaire séparés ; `015` les écrit dans ses passes de composition | à mesurer |

Aucune technique MUST du chantier n'est absente de la première version.

### État de l'art

Vérifié sur internet le 2026-12-19 (DEC-313) ; détail et sources : étude `002`.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| sondes à surfaces capturées puis rallumées | Stefanov, *The Division*, GDC 2016 ; *Project A1*, 2016 (lus le 2026-12-19) | indirect dynamique sans rayons ; rallumage bien moins cher qu'une capture | oui (§3.13, §3.14) | B-li-1, B-li-10 |
| visibilité par moments de distance | Majercik et coll., JCGT 2019 et 2021 ; demande US 2021/0012562 **abandonnée** selon Google Patents (lu le 2026-12-19), à revérifier dans Patent Center (dossier 16/926529) | moins de fuites | oui, tirée de la capture (§3.16) | B-li-4 |
| ZH3 | Roughton et coll., I3D 2024, ACM CGIT 7(1) | qualité proche de l'ordre 2 à 15 coefficients au lieu de 27 | oui par défaut ; ordre 2 aux niveaux hauts (§3.15) | B-li-1 |
| briques adaptatives, sondes enterrées décalées, occlusion du ciel | Unity APV, Unity 6, 2024 (lu le 2026-12-19) | précalcul dense là où la géométrie l'est | oui, et mieux : l'occlusion du ciel ne demande aucun recuit (§3.18, §3.20) | B-li-9 |
| masque de visibilité à l'écran | Therrien, Levesque, Gilet, *The Visual Computer* 2023 | occlusion, normale courbée et rebond proche en une passe, peu de bruit | oui (§3.22) | B-li-8 |
| terme à rebonds multiples, occlusion spéculaire par cônes | Jimenez et coll., ATVI-TR-16-01, 2016 | occlusion juste sur les albédos clairs | oui (§3.22) | B-li-1 |
| reflets d'écran hiérarchiques, cadence selon la rugosité | AMD FidelityFX SSSR 1.5, MIT (lu le 2026-12-19) | coût borné, reflets flous à quart de cadence | oui, écrit par nous (§3.25) | B-li-6 |
| filtrage rapide des sondes de reflets | Manson et Sloan, EGSR 2016 | filtrage plusieurs fois plus rapide | oui (§3.24) | B-li-7 |
| reflets projetés par pixel pour les plans | Cichocki, SIGGRAPH 2017 Advances | plan réfléchissant sans seconde scène | oui par défaut (§3.27) | B-li-6 |
| occlusion analytique par sphères | Iwanicki, SIGGRAPH 2013 | occlusion des personnages hors de l'écran, coût par personnage | oui (§3.23) | B-li-8 |
| reconstruction locale précalculée | Silvennoinen et Lehtinen, SIGGRAPH Asia 2017 | moins de fuites au précalcul | plus tard : alternative mesurée si B-li-4 l'exige (§11) | B-li-4 |
| hiérarchie de voxels parcourue (HDDAGI), cascades de radiance | Godot, 2023 à 2026 ; arXiv 2505.02041 (2025) | rebond hors de l'écran | non en P3 : c'est un traceur de scène, travail de `P10/022` (DEC-364) | — |

### Notions tirées de Trillion3D

Le dossier de cette spec n'a pas d'étude de Trillion3D. Les notions viennent de l'étude « lumière et
reflets » de `015` (`009-` à `012-etudes-trillion3d-lumiere-et-reflets*.md`), lue le 2026-12-19.
Trillion3D donne des notions, ni un modèle ni un plafond.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-10 harmoniques linéaires : 15,4 % d'écart à la référence | dépassé : ZH3 par défaut, ordre 2 aux niveaux hauts, banc à la référence (§3.15) | B-li-1 |
| D-12 fuites à travers les murs, sondes enterrées | retenu et dépassé : moments de distance, sonde enterrée déplacée puis éteinte, critère de distance seulement (§3.16) | B-li-4 ; mire `mires-indirect-fuites` |
| D-13 rayon épuisé qui éclaire ou assombrit | retenu : un texel de capture sans surface lit le ciel ; une sonde éteinte pèse zéro, jamais noir (§3.16) | `dead_probe_weighs_zero_never_black` |
| D-30, D-31 sondes du mauvais côté d'un mur | retenu : poids nul pour une sonde derrière la surface du pixel (§3.17) | mire `mires-indirect-fuites` |
| D-32 monde éclairé par l'émission seule ne rebondit pas | retenu : l'émission des surfaces capturées entre au rallumage (§3.14) | `emissive_only_scene_bounces` |
| D-37 grain des sondes à chaque pas de résolution dynamique | dépassé : nos sondes sont dans le monde, sans historique à la taille de l'écran ; l'occlusion d'écran garde son historique à travers un pas (§3.22) | `fraction_change_keeps_probe_light` |
| EX-34 occlusion courte dans les sondes ; occlusion classique seulement sans rebond | retenu : rayon de l'occlusion d'écran lié à l'espacement des sondes (§3.22) | B-li-1 |
| D-38 boucle d'images bloquée par une capture de ciel | retenu : aucune capture d'un bloc (§3.13) | B-li-3 |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| sondes en mode `baked` | gardée | correspondance vers le volume de sondes de Trillion3D (harmoniques) ; ZH3 converti en ordre 1 ou 2 selon sa cible |
| sondes `dynamic` et `captured` | réduite | rallumage gardé si la cible web le porte, sinon converti en `baked` à l'export, dit par la commande d'export (T3D-8) |
| occlusion à l'écran | gardée | correspondance vers l'occlusion à l'écran de Trillion3D |
| reflets d'écran | gardée | correspondance vers ses reflets d'écran |
| sondes de reflets | gardée | cubes cuits exportés ; rallumage perdu, dit |
| plans de réflexion | réduite | reflets projetés gardés si portés, sinon perdus et dits |
| occlusion des personnages | perdue | dit avant l'export |
| commandes et réglages `indirect.*` | réduite | table de correspondance de l'export |

## 9. Surface de commande
[008-commandes-et-reglages.md](008-commandes-et-reglages.md)

### Réglages
[008-commandes-et-reglages.md](008-commandes-et-reglages.md)

### Dans l'éditeur

Décision : DEC-063. Le panneau « Qualité » de l'éditeur existe (`crates/t3dd_editor/src/panels.rs`).
Ce design y ajoute une section « Lumière indirecte », et des lignes d'inspecteur pour ses
composants. Les composants d'interface sont ceux de l'éditeur (DEC-265). Tout est livré par
`lumiere-indirecte-L11-editeur`.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| par terme : qualité voulue, plafond de la zone, qualité effective, coût de la dernière image | section « Lumière indirecte » du panneau « Qualité » | `t3dd_editor` (`src/quality_indirect.rs`) | L11 | `indirect.status`, `indirect.cost`, `settings.set indirect.*.quality` |
| budget de temps et étape du repli en cours | ligne et petit graphe | idem | L11 | `indirect.budget.status`, `settings.set indirect.budget_ms` |
| volumes de sondes : mode, cascades, sondes vivantes, éteintes, déplacées ; captures et rallumages en attente | lignes d'inspecteur de `LightProbeVolume` | idem | L11 | `indirect.probes.status`, `indirect.probes.recapture` |
| sondes de reflets : taille, mode, priorité, âge de la capture ; bouton « recapturer » | lignes d'inspecteur de `ReflectionProbe` | idem | L11 | `indirect.reflections.status`, `indirect.reflections.recapture` |
| précalcul : lancer, avancement, briques changées, durée estimée ; bouton « arrêter » | section « Précalcul » | idem | L11 | `indirect.bake.start`, `indirect.bake.status`, `indirect.bake.cancel` |
| vues de diagnostic (sondes, poids, visibilité, occlusion, reflets d'écran et confiance, source du reflet, plans, coût par terme) | entrées de la section de diagnostic existante ; les modes vivent dans `t3dd_indirect` (`src/debug.rs`, lot L1) | idem | L11 | `indirect.debug.view` |
| sphères et capsules d'un personnage | outil de la vue 3D (dessin des formes) | idem | L11 | `indirect.body.status` |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes de la table du §9.

## 10. Stack et dépendances
[009-stack-tests-et-bancs.md](009-stack-tests-et-bancs.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| cartes de lumière 2D par maillage | détail fin sur le décor fixe ; Unreal les offre | UV uniques, permutations de la passe de lumière, itération lente (LIN-F9) ; DEC-364 fixe le précalcul par le code des sondes ; aux niveaux moyen et plus, briques de 0,25 m au plus fin (plus fin par `indirect.bake.levels`) et occlusion d'écran couvrent le détail ; aux niveaux bas, sans occlusion d'écran, la perte n'est pas exclue : elle est mesurée, et un module vient si elle passe le seuil de Q-LI-1 (§13) |
| mise à jour des sondes par rayons logiciels sur une hiérarchie de boîtes | rebond des objets mobiles | c'est un traceur de scène, travail de `P10/022` ; coût mesuré par Trillion3D : 78 à 87 ms pour le rebond sur 10 M triangles (D-8) |
| capture complète de la lumière dans chaque sonde à chaque changement (rendu éclairé) | simple | une scène éclairée par sonde coûte un rendu complet ; le rallumage d'une capture coûte un calcul sur 256 texels |
| hiérarchie de voxels ou cascades de radiance en 3D | rebond hors de l'écran | traceur de scène, mémoire forte en 3D ; `P10/022` (DEC-364) |
| codage d'irradiance en harmoniques linéaires seules | 12 coefficients | 15,4 % d'écart mesuré par Trillion3D (D-10) |
| ordre 2 partout | précision | 27 coefficients au lieu de 15 ; gardé aux niveaux hauts ; B-li-1 tranche |
| occlusion à l'écran par deux méthodes (au choix) | habitude | une méthode suffit ; LIN-F14 |
| occlusion qui multiplie la couleur de scène avant les lumières | forme d'Unreal | assombrit l'émission ; bande passante (LIN-F5, INV-5) |
| reflets d'écran sur la couleur de l'image en cours, avant le spéculaire | aucun retard | il manque la lumière indirecte et la transparence ; DEC-364 tranche pour l'image résolue précédente |
| une vue miroir complète par plan, à chaque image | reflet exact | presque un rendu de plus par plan (LIN-F8) ; gardée en option, seulement quand elle change |
| reconstruction locale précalculée (Silvennoinen 2017) pour tout le précalcul | moins de fuites | opérateur lourd par point ; gardée en réserve si B-li-4 montre des fuites au-delà du seuil |
| sondes de reflets en tableau de cubes d'une seule taille | forme habituelle | mémoire en côté² × sondes ; copie au redimensionnement (LIN-F7) |

## 12. Plan de tests et de mesures
[009-stack-tests-et-bancs.md](009-stack-tests-et-bancs.md)

## 13. Écarts, risques, questions ouvertes
[010-ecarts-questions-et-lots.md](010-ecarts-questions-et-lots.md)

Questions au mainteneur : Q-LI-1 (cartes de lumière) et Q-LI-2 (rebond des objets mobiles hors de
l'écran en P3), avec la recommandation en premier (§13.4).

## 14. Découpage en lots
[010-ecarts-questions-et-lots.md](010-ecarts-questions-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse
repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Les défauts « à mesurer » fixés
par les bancs s'écrivent dans la table des réglages (§9) par le lot qui les mesure.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : comparaison aussi à l'éclairage sans précalcul d'Unreal (retard dit, fermé en P10), cartes de lumière en module sur critère chiffré, ombres figées des lumières fixes et ombres par capsules prises dans 370.
