# Design — L'image temporelle : agrandissement, historique, résolution dynamique

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (décisions DEC-155, DEC-163, DEC-165, DEC-167, DEC-313, DEC-323 à DEC-327 ; appliquées le même jour : DEC-331 (profondeur de champ après l'agrandissement, mémoire des fabricants mesurée et non imposée), DEC-332 (jamais une technique brevetée, une autre voie pour chaque brevet ; pas de poste de mesure M5), DEC-336 (résolution dynamique active en jeu, fixe pour les films ; cible publiée : au plus la moitié du temps de TSR ; réseau en deux variantes mesurées), DEC-340 (jamais de SDK de fabricant dans l'éditeur), DEC-348 (cinq niveaux de rendu), DEC-360 (transparence fusionnée aux deux niveaux les plus bas, séparée aux autres) et DEC-349 (deux tailles de rendu par vue dans `014`, demande R-U2 accordée)) |
| **Specs d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/001-etude-reference.md` (lecture de l'app de référence, version 5.8) ; études `002` à `006` du même dossier (état de l'art, mise à jour du 2026-12-18) ; brief `../000-presentation-du-chantier/001-chantier-renderer.md` |
| **Crates concernées** | `t3dd_upscale` (existante, vide) ; neuves : `t3dd_upscale_learned`, `t3dd_upscale_train` (outil), `t3dd_upscale_metalfx`, `t3dd_upscale_dlss`, `t3dd_upscale_fsr`, `t3dd_upscale_xess`, `t3dd_dlss_bridge`, `t3dd_fsr_bridge`, `t3dd_xess_bridge`, `t3dd_test_scenes_upscale` (crate de mires de la famille « agrandissement ») ; touchée : `t3dd_metal_bridge` (MetalFX), `t3dd_editor` (panneau) |
| **Designs dont celui-ci dépend** | `012-graphe-de-rendu` (validé), `013-shaders-et-pipelines` (validé), `014-rendu-de-la-scene` (validé) ; P2 : `gpu`, `presentation`, `mires` ; voisins sans recouvrement : `015` éclairage et matières, `024` ombres, ciel et image, `niveaux-de-rendu` (§3.3) |

Sources de ce design, lues le 2026-12-18 : la spec et les études du dossier, en entier ; les designs
`012`, `013`, `014` et les parties de `gpu`, `presentation` et `mires` citées ; les crates
`t3dd_upscale`, `t3dd_render_graph`, `t3dd_editor` (panneau « Qualité ») ; sur internet : Karis,
« High Quality Temporal Supersampling » (SIGGRAPH 2014), Yang, Liu et Salvi (*Computer Graphics Forum*
2020), Yu et Zhao, « Frozen History » (arXiv 2610.15752, 2026-10-11), la documentation de FSR 2 (masque
de réactivité), le manuel de FSR 4.1.2 et le *DLSS Programming Guide* 310.6.0 (conventions, mémoire), crates.io (versions et licences de `objc2-metal-fx`, `libloading`, `burn`,
`candle-core`, et recherche de liaisons DLSS, FSR, XeSS, MetalFX). Rien ici ne vient du source de l'app
de référence : les constats sur elle sont ceux de la spec.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §9 et « Dans l'éditeur », §11, §16, Statut) et, pour chaque section
déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [008-architecture-et-contrat.md](008-architecture-et-contrat.md) | 3.1 Vue d'ensemble … 3.10 bis : ce qui existe et que ce design réutilise, qui possède quoi, modules, contrat unique, règle de choix, ordre de l'image, machines, table des chemins |
| [009-gigue-mouvement-et-historique.md](009-gigue-mouvement-et-historique.md) | 3.11 Gigue … 3.20 quater : biais de détail, enregistrement exact, historique, coupures, origine, vues multiples, exposition, gel, pause, déclarations aux mires |
| [010-agrandisseur-analytique.md](010-agrandisseur-analytique.md) | 3.21 … 3.28 ter : étage 1, les deux passes, transparence, objets fins, niveaux, mémoire, cas limites, agrandisseur simple, anticrénelage sans historique à pleine définition (`edge_antialias`) |
| [011-agrandisseur-appris.md](011-agrandisseur-appris.md) | 3.29 … 3.36 quinquies : étage 2, sans mémoire cachée, réseau, enveloppe convexe, trois chemins, poids, données, entraînement, brevets |
| [012-resolution-dynamique.md](012-resolution-dynamique.md) | 3.37 … 3.43 ter : fraction, étendues, boucle, mesure, garde-fou, niveaux de rendu, banc B11 |
| [013-agrandisseurs-des-fabricants-et-generation-d-images.md](013-agrandisseurs-des-fabricants-et-generation-d-images.md) | 3.44 … 3.51 ter : adaptateurs, mémoire des fabricants (DEC-331), MetalFX, DLSS, FSR, XeSS, conventions, entrées de la génération d'images |
| [014-api-publique-execution-et-memoire.md](014-api-publique-execution-et-memoire.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire |
| [015-surface-de-commande-et-reglages.md](015-surface-de-commande-et-reglages.md) | 9. Surface de commande ; Réglages ; Constantes |
| [016-stack-frontieres-tests-et-mesures.md](016-stack-frontieres-tests-et-mesures.md) | 10. Stack et dépendances ; Frontières non Rust ; 12. Plan de tests et de mesures |
| [017-ecarts-risques-questions-et-lots.md](017-ecarts-risques-questions-et-lots.md) | 13. Écarts, risques, demandes, questions ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Rendre chaque vue à une définition plus basse que sa sortie, puis reconstruire une image
nette et stable à la définition de la sortie, sur tous les matériels (DEC-148) ; tenir la cadence par
une résolution dynamique mesurée ; ne rien calculer quand rien ne change ; offrir un seul contrat à
tous les agrandisseurs, les nôtres et ceux des fabricants.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| vitesse universelle et masques (la passe) | `014` §3.15 ; ce design en fixe les conventions |
| profondeur de champ (après l'agrandissement, DEC-331), flou de mouvement, bloom, exposition, tonalité, netteté, grain | `024` |
| génération d'images (point d'accroche, rythme, générateurs) | `presentation` (P2) et le design de T-RND-11 ; ce design donne ses entrées (§3.51) |
| niveaux de rendu (noms, choix selon l'appareil) | `niveaux-de-rendu` |
| débruitage joint à l'agrandissement | P10 (T-RND-19) |
| distorsion d'objectif | image finale de P6 (`014` §3.8) |

**En quoi ce système fait mieux que l'app de référence.** Unreal (TSR, et DLSS, FSR, XeSS, NSS par
greffons) est le concurrent à battre, jamais un modèle (DEC-323). Chaque partie porte sa table « Face à
Unreal » ; voici l'essentiel :

| Ce que le système fait mieux | Constat de la spec | Mesure qui le montrera |
|------------------------------|--------------------|------------------------|
| deux passes au lieu de huit, historique de 5 octets par pixel de sortie : **temps de l'agrandisseur ≤ ½** de celui de TSR à même fraction (cible publiée, DEC-336) | §4 étape 10 ; TSR-F8 | B2 ; `bench/cmp-agrandissement` ; **C-10** |
| **3,5 à 13 fois moins de mémoire** d'historique à 4K (57 Mo contre 200 à 740 Mo, calculs) | §7 | B17 |
| **coût nul** d'une vue immobile ou en pause après convergence | TSR-F2, CL-8 | B5 ; `still_view_submits_none_of_its_passes` ; **C-5** |
| **image plus proche de la vérité et plus stable** : enregistrement exact, aucune traînée de transparence, objets fins, puis décideur appris | TSR-F5, CL-10, TSR-F8 | B1, B4, B13 ; mires `ghost-resolve`, `fine-detail-flicker`, `motion-reprojection` ; **C-11** (en P3 : captures côte à côte, DEC-074) |
| **résolution dynamique deux fois plus vive** (borne de fréquence réglable, 30 changements par seconde par défaut contre un toutes les huit images), avec part fixe dans le modèle et mesures datées | TSR-F3, INV-12 | B11 ; **C-10** (le budget de 120 images tenu plus souvent) |
| **zéro état d'échantillonneur**, zéro compilation en jeu | TSR-F9, TSR-F4 | `mip_bias_creates_no_sampler` ; C-3 |
| **contrat riche pour les fabricants, aucun plantage**, mémoire mesurée et libérable | TSR-F1, TSR-F10, Q-8 | `ghost-resolve` sous MetalFX ; `vendor_flush_gives_the_memory_back` |

**Ce que le design apporte à C-10 et C-11 ensemble** (DEC-069) : le temps gagné sur l'agrandisseur
(cible : la moitié de celui de TSR ; repère extérieur, TSR « environ 1,5 ms » sur PS5, étude [S5]) et
sur la vue immobile s'ajoute à celui des autres designs ; l'image reste au moins aussi proche de la
vérité (B1 l'exige à même fraction). Un gain d'images obtenu avec une image moins belle n'est pas un
gain : B1 et `bench/cmp-agrandissement` se lisent ensemble.

## 2. Exigences reprises des specs

### `001-etude-reference.md`, §14

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 base commune à tout agrandisseur | §3.5 |
| EX-2 vecteurs de mouvement complets, sans gigue, « pas de vitesse » distinct | `014` §3.15 ; conventions et essais : §3.5, §3.13 |
| EX-3 masques fournis, ignorables | §3.5 ; `vendor_ignores_unknown_inputs` |
| EX-4 gigue à faible discrépance, longueur selon la fraction, centrée, remise à zéro, désactivable par vue | §3.11 |
| EX-5 biais de détail dérivé et borné, peu d'états | §3.12 : aucun état |
| EX-6 historique attaché à l'identité, invalidé si incompatible | §3.5, §3.14 |
| EX-7 causes d'invalidation uniques et observables | §3.15 |
| EX-8 origine du monde | §3.16 (sans objet par construction) |
| EX-9 fraction sous une borne haute, variation bornée, bornes de l'agrandisseur | §3.37 ; variation bornée en fréquence par `upscale.dynamic.max_changes_per_second` (défaut 30 : à 120 Hz, au plus un changement toutes les quatre images ; réglable de 1 à 120 ; le garde-fou y a droit à un changement de plus), §3.38 étape 7 ; la gigue ne demande plus de période minimale (§3.11), la borne sert la stabilité de l'image et des autres historiques |
| EX-10 résolution dynamique sur temps de carte, budget, marge, réaction, amortissement, remplaçable | §3.38 à §3.40 ; l'heuristique est un trait enregistré, `FractionPolicy`, choisi par `upscale.dynamic.policy` ; `FractionController` en est la politique par défaut (`measured`) ; le module garde les bornes et la borne de fréquence, quelle que soit la politique (§4) |
| EX-11 place dans la chaîne | §3.7 (profondeur de champ après, DEC-331) |
| EX-12 copies réduites sans pénaliser les fabricants | §3.3 : aucune copie ici ; un seul chemin dans `024` pour tous |
| EX-13 sortie gardée pour les reflets d'écran | §3.14, `previous_resolved` ; seul lecteur : les reflets d'écran de `lumiere-indirecte` (P10) |
| EX-14 scène immobile et pause presque gratuites | §3.19, §3.20 |
| EX-15 shaders préparés, permutations contrôlées | §3.26 ; C-3 |
| EX-16 niveaux documentés, commutables sans coupure non annoncée | §3.26 |
| EX-17 conflits résolus par une règle | §3.6 |
| EX-18 tout pilotable | §9 |

| Question | Réponse |
|----------|---------|
| Q-1 masques par défaut | réactivité, transparence, animation de pixel pour tous ; objets fins aux niveaux moyens et hauts (DEC-324) : §3.5, §3.25 |
| Q-2 translucidité séparée | DEC-360 : fusionnée aux deux niveaux les plus bas, image séparée aux autres ; image séparée pour le nôtre, masque pour les fabricants (DEC-324) : §3.24 |
| Q-3 architecture de vitesse | universelle (DEC-163), écrite par `014` |
| Q-4 frontière avant et après l'agrandissement | profondeur de champ **après** par défaut, B7 compare (DEC-331) ; flou de mouvement après (DEC-326) ; bruit et grain après : §3.7 |
| Q-5 temps de carte fiable, retard | horodatages par sortie, numérotés, retard connu : §3.39 ; retard acceptable chiffré par B11 |
| Q-6 immobile contre gigue | converger puis geler : §3.19 |
| Q-7 génération d'images | module à part, compté à part, après la tonalité : §3.51 (entrées seulement) |
| Q-8 mémoire d'un fabricant | mesurée, affichée, libérée par commande, sous un budget ; jamais imposée (DEC-331) : §3.45 |
| Q-9 agrandisseur simple | un agrandisseur comme les autres (DEC-324) : §3.28 |
| Q-10 contrat des SDK | un contrat, un adaptateur par SDK, conventions converties : §3.44, §3.50 |
| Q-11 écran partagé | une mémoire par joueur (DEC-324) : §3.17 |
| Q-12 téléport sous le seuil | signal du jeu, saut de caméra, part de pixels rejetés (DEC-324) : §3.15 |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Réponse |
|---------|---------|
| brief de P3 : agrandisseur maison, fabricants, résolution dynamique, vecteurs de mouvement ; MetalFX mesuré, DLSS et XeSS conçus | parties 3 à 6 ; état par chemin : §3.9 |
| brief : surface minimale (choisir l'agrandisseur, la fraction, réinitialiser l'historique) | §9 |
| `014` §13.6 : contrat de la vitesse et des masques, gigue dans le bloc de caméra, fait « gigue figée », historiques du graphe, section `Resolve` | §3.5, §3.11, §3.19, §3.14, §3.1 |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` : mode de référence, déclarations d'histoire, mires nommées | §3.28 (mode de `014`), §3.20 ter, §12 |
| `presentation` : la boucle de résolution est à P3 et reçoit le temps de carte daté | §3.38, §3.39 |
| T-RND-41 à T-RND-45, T-RND-49, T-RND-50 | §8 |

## 3. Architecture

[008-architecture-et-contrat.md](008-architecture-et-contrat.md)

### 3.1 Vue d'ensemble · 3.2 Ce qui existe déjà et que ce design réutilise · 3.3 Qui possède quoi · 3.4 Module au choix ou socle (DEC-101) · 3.5 Le contrat unique · 3.6 La règle de choix · 3.7 L'ordre dans une image · 3.8 Très petite et très grosse machine · 3.9 Table des chemins
[008-architecture-et-contrat.md](008-architecture-et-contrat.md)

### 3.11 à 3.20 Gigue, biais de détail, enregistrement, historique, coupures, vues, exposition, gel
[009-gigue-mouvement-et-historique.md](009-gigue-mouvement-et-historique.md)

### 3.21 à 3.28 L'agrandisseur analytique (étage 1)
[010-agrandisseur-analytique.md](010-agrandisseur-analytique.md)

### 3.29 à 3.36 L'agrandisseur appris (étage 2)
[011-agrandisseur-appris.md](011-agrandisseur-appris.md)

### 3.37 à 3.43 La fraction de rendu et la résolution dynamique
[012-resolution-dynamique.md](012-resolution-dynamique.md)

### 3.44 à 3.51 Les agrandisseurs des fabricants ; les entrées de la génération d'images
[013-agrandisseurs-des-fabricants-et-generation-d-images.md](013-agrandisseurs-des-fabricants-et-generation-d-images.md)

## 4. API publique
[014-api-publique-execution-et-memoire.md](014-api-publique-execution-et-memoire.md)

## 5. Modèle d'exécution
[014-api-publique-execution-et-memoire.md](014-api-publique-execution-et-memoire.md)

## 6. Mémoire
[014-api-publique-execution-et-memoire.md](014-api-publique-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée du monde ici ; l'état est de l'infrastructure du module (une case publiée par vue) ; aucun `Rc` ni `Arc` dans le monde (U4.3) | revue du lot L1 ; contrôle du graphe des crates |
| D2 | oui | le nœud du point de service est court et sans attente ; capture, poids, calibration en travaux de fond de l'ordonnanceur ; aucun fil créé | `service_node_allocates_nothing` ; revue (aucun `std::thread`) |
| D3 | oui | la décision de l'image N lit des mesures de N−2 et avant ; la coupure par la carte se décide sur la carte ; aucune lecture attendue | `mass_rejection_cuts_without_a_readback_wait` (attentes : zéro) |
| D4 | oui | zéro allocation dans le nœud du point de service et l'enregistrement ; aucun état d'échantillonneur par fraction (§3.12) | `service_node_allocates_nothing` ; `controller_step_is_pure_and_allocates_nothing` ; `mip_bias_creates_no_sampler` |
| D5 | non | sans objet : aucune réflexion au-delà de la déclaration des réglages et commandes, faite par les macros du socle | — |
| D6 | oui | axes `Constant` seulement ; onde et précision lues une fois par appareil ; toutes les variantes préparées au chargement (§3.26) | `every_variant_is_prepared_at_load` ; C-3 |
| D7 | non | sans objet : aucun dessin ; deux ou trois lancements de calcul par vue | — |
| D8 | oui | toutes les ressources sont du graphe (historiques, transitoires) ; barrières, alias et file asynchrone décidés par le graphe ; la passe d'un SDK déclare ses états (§3.44 bis) | `vendor_pass_leaves_the_graph_states_as_declared` |
| D9 | non | sans objet : aucun script | — |
| D10 | oui | changer de méthode, de niveau, de format se fait à chaud, compilation de graphe en fond ; poids rechargeables par commande | `upscale.learned.load` ; essais de changement de niveau |
| D11 | oui | un SDK fermé qui plante emporte le processus qui l'a chargé. **Jamais dans l'éditeur (DEC-340)** : aucun SDK d'agrandisseur d'un fabricant n'est chargé dans le processus de l'éditeur ; ses vues emploient nos agrandisseurs ; un fabricant ne tourne que dans le processus enfant lancé par « Jouer » (T-EDI-1), dont la chute ne ferme jamais l'éditeur. Isoler le SDK du jeu livré dans un autre processus est rejeté : partage de textures et synchronisation à chaque image, au moins une image de latence (§13.4) ; le fabricant reste une option éteinte par défaut. Une erreur rendue par le SDK fait passer la vue à son repli | `vendor_sdk_is_never_loaded_in_the_editor_process` ; `two_methods_never_crash_and_the_refusal_is_said` |
| D12 | oui | rendu relatif à la caméra en 64 bits (`014`) : aucun réancrage à suivre (§3.16) ; une mémoire par joueur (§3.17) | `far_from_origin_motion_is_exact` ; `mires-rendu-echelle` |
| D13 | oui | poids lus sans désérialisation, en fond ; capture écrite en fond ; rien n'est lu ni écrit dans l'image | `weights_file_is_read_without_copy` ; `dataset_capture_runs_off_the_image` |
| D14 | oui | petites crates ; aucun générique public ; SDK isolés dans leurs crates-frontière et modules | carte des crates ; C-1 |
| D15 | oui | résolution dynamique à borne de fréquence réglable, garde-fou en une image mesurée, budget tiré de l'écran (§3.38 à §3.40) ; zéro image de retard pour suivre un mobile (§3.20 ter) | B11 ; `motion-reprojection` |
| D16 | oui | converger puis geler : la vue entière s'éteint (§3.19) ; en pause, coût nul ; aucun client, aucun coût des commandes | `still_view_submits_none_of_its_passes` (étendu) ; B5 ; `pause_costs_nothing_after_convergence` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSR-F1` interface tierce pauvre (haute) | contrat avec tous les masques, couche transparente, mouvement inconnu, exposition (§3.5) | `vendor_ignores_unknown_inputs` ; `ghost-resolve` sous MetalFX |
| `TSR-F2` travail intégral quand rien ne change (haute) | gel (§3.19), pause (§3.20) | B5 ; `still_view_submits_none_of_its_passes` |
| `TSR-F3` résolution dynamique retardée et grossière (haute) | modèle à part fixe, mesures datées, garde-fou sans vidage, borne de fréquence réglable plutôt qu'une période fixe de huit images (§3.38) | B11 |
| `TSR-F4` explosion de permutations (moyenne) | axes `Constant`, au plus 48 variantes par passe, moins de 10 pour un projet typique (calcul), tout au chargement (§3.26) | `every_variant_is_prepared_at_load` ; durée de compilation publiée par `013` |
| `TSR-F5` vitesse lacunaire, liée au flou (haute) | vitesse universelle de `014` ; conventions et quatre essais ; aucun lien au flou (§3.13) | essais du §3.13 ; `motion-reprojection` |
| `TSR-F6` vitesse de translucidité contournée (moyenne) | aucune passe de vitesse translucide : la couche transparente n'a pas d'historique (§3.24) | `ghost-resolve` |
| `TSR-F7` invalidation par plusieurs signaux (moyenne) | une coupure, une cause, un événement, lus par les autres accumulations (§3.15) | `every_cut_has_one_cause_and_one_event` |
| `TSR-F8` heuristiques empilées (moyenne) | deux passes à règles courtes, réglages déclarés avec défaut et banc ; étage 2 appris (§3.23, §3.29) | B1, B4, B13 |
| `TSR-F9` un état d'échantillonneur par fraction (moyenne) | biais appliqué aux dérivées : aucun état (§3.12) | `mip_bias_creates_no_sampler` |
| `TSR-F10` conflits par assertion (basse) | règle de choix et repli (§3.6) | `two_methods_never_crash_and_the_refusal_is_said` |
| `TSR-F11` pas de point d'accroche avant le flou ni pour la génération (moyenne) | flou de mouvement après l'agrandissement (DEC-326), qui lit la vitesse dilatée publiée ; génération : entrées publiées, point d'accroche à `presentation` (§3.51) | `frame_gen_inputs_create_nothing` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.9).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-5` agrandissement temporel maison et SDK | MUST | oui | parties 3, 4, 6 | étage 1 et MetalFX : mesurés ici ; DLSS, FSR, XeSS : conçus sans être mesurés |
| `T-RND-41` étage 1 analytique partout | MUST | oui | §3.21 à §3.28 | mesuré ici (B1, B2) |
| `T-RND-42` étage 2, réseau de poids S, M, L, INT8 | SHOULD | oui, après B1 à B3 (lot L13) | §3.29 à §3.36 ; noyau elliptique (mise à jour de l'étude) ; sans état caché (DEC-327) ; deux variantes de lecture du poids, mesurées (DEC-336) | `plain` et `matrix` (si `simdgroup_matrix` lu) mesurés ici ; `int8_dot` bloqué sous Metal |
| `T-RND-43` vitesse universelle et masques | MUST | pour sa part | conventions et essais (§3.5, §3.13) ; la passe est à `014` | à mesurer (bande passante : `014`) |
| `T-RND-44` un seul contrat, fabricants en modules éteints | MUST | oui | §3.5, §3.6, §3.44 | MetalFX mesuré ici |
| `T-RND-45` trois variantes de multiplication | SHOULD | oui | §3.33 ; capacités demandées (G-U1) | adapté : `int8_dot` bloqué sous Metal |
| `T-RND-46` entraînement et données à nous | SHOULD | oui | §3.35 ; outil en Rust | conçu ; B12 sur GPU loué |
| `T-RND-47`, `T-RND-48` chaîne finale, effets de caméra | SHOULD | non ici | `024` (§3.3) | — |
| `T-RND-49` résolution dynamique à entrée dynamique | SHOULD | oui | §3.37 à §3.43 ; attend R-U1 | à mesurer (B11) |
| `T-RND-50` scène immobile à coût quasi nul | MUST | oui | §3.19 | à mesurer (B5) |
| anticrénelage sans historique à pleine définition (captures, reflets plans, vues techniques) | — | oui | méthode `edge_antialias` derrière le même contrat, CMAA2 ou SMAA (§3.28 ter) | à mesurer (B1) |
| `T-RND-11` génération d'images | SHOULD | non ici | entrées publiées (§3.51) ; module et point d'accroche ailleurs (DEC-155, DEC-163) | — |
| `T-RND-19` débruitage joint | SHOULD | non | P10 | — |
| `T-NON-4`, `T-NON-5` | interdits | respectés | §3.36 | revue à chaque lot |

Aucune technique MUST du chantier n'est absente de la première version.

### État de l'art

Vérifié sur internet le 2026-12-18 (DEC-313), en plus de la mise à jour de l'étude du même jour
(`006-…`).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| accumulateur normalisé et enregistrement exact (quatre erreurs) | Yu et Zhao, « Frozen History », arXiv 2610.15752, 2026-10-11 ; README du code MIT (lus le 2026-12-18) | qualité : +0,34 à +0,62 dB de PSNR publiés (QRISP, H200 : autre matériel) ; gel deux ordres de grandeur moins coûteux sur pixels fixes | oui (§3.13, §3.21, §3.35) ; **sans** leur état récurrent (DEC-327) | B1, B13, B14 |
| réseau qui prédit un noyau elliptique, mélange explicite | Sony, PSSR 2, SIGGRAPH 2026 (notes lues par l'étude, [S48]) ; Arm NSS, code MIT ([S53]) | qualité et stabilité ; entraînement d'une semaine au plus (publié) | oui (§3.29 à §3.31) | B1, B13 |
| dilatation du mouvement par l'avant-plan, boîte min/max YCoCg avec écrêtage, poids 1/(1+L), lecture Catmull-Rom en cinq lectures | Karis, SIGGRAPH 2014 (diapositives lues le 2026-12-18) ; Yang, Liu, Salvi, CGF 2020 (lu le 2026-12-18) | la base publique, hors brevet de la variance | oui (§3.22, §3.23) | B1, B4 |
| noyau conscient de l'échelle pour l'agrandissement temporel | Yang 2020 §5.1 | qualité à basse fraction, sans « décalage de gigue agrandi » par pixel | oui (§3.23) | B1 |
| masque de réactivité tiré de l'alpha, plafond vers 0,9 | AMD, documentation FSR 2 (lue le 2026-12-18) | moins de traînée des objets mélangés | oui (§3.22) | B4, `ghost-resolve` |
| profondeur de champ après l'agrandisseur | AMD, manuel de FSR 4.1.2, « Placement in the frame », colonne « Post processing B » (cité par DEC-331, lu le 2026-12-18) | netteté et stabilité de l'agrandisseur | oui, par décision (DEC-331) ; B7 compare | B7 |
| mémoire des agrandisseurs des fabricants mesurée et non imposée | NVIDIA, *DLSS Programming Guide* 310.6.0 §3.14 (cité par DEC-331, lu le 2026-12-18 : total global, cache compris ; `FreeMemOnReleaseFeature` ; cache rendu à `Shutdown`) ; AMD, FSR 4.1.2, « Memory requirements » (mémoire par définition, pas par mode) | un fabricant garde sa qualité ; la mémoire se voit et se rend | oui (§3.45) | B17 |
| diffusion causale pour l'agrandissement (CIDER) | arXiv 2611.26963, 2026-11-20 (étude, [S56]) | environ 13 images par seconde publiées : hors budget | non (génératif, trop lent ; DEC-327) | — |
| rendu neuronal génératif (DLSS 5) | NVIDIA, 2026-09-01 (étude, [S49]) | change le contenu de l'image | non en P3 (DEC-327) | — |
| anticrénelage morphologique conservateur en calcul (CMAA2) ; anticrénelage morphologique à formes riches (SMAA 1×) | Intel, article CMAA2 et dépôt `GameTechDev/CMAA2` (Apache-2.0) ; Jimenez et coll., Eurographics 2012 (lus le 2026-12-19) | bords doux sans historique ni flou des traits fins : **C-11** des captures et vues techniques | oui, méthode `edge_antialias` (§3.28 ter) ; CMAA2 par défaut, B1 tranche ; forme avec multiéchantillonnage (US 10,902,605, US 11,354,807) non écrite | B1 |
| matrices coopératives de Metal en f16 | wgpu 30.0.0, 2026-07-01 (étude, [S66]) | chemin `matrix` sous Metal | oui, par notre couche (`cooperative_matrix` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | B3 |

### Notions tirées de Trillion3D

Le dossier de cette spec n'a pas d'étude de Trillion3D. Les notions ci-dessous viennent de l'étude
« lumière et reflets » de `015` (`009-` à `012-etudes-trillion3d-lumiere-et-reflets*.md`), lue le
2026-12-18. Trillion3D donne des notions, ni un modèle ni un plafond.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| image tenue après convergence (motif `taaConverging`) | retenu et dépassé : la vue entière s'éteint, faits du processeur seulement (§3.19) | B5 ; `still_view_submits_none_of_its_passes` |
| D-35 image fixe jamais calme (historique arrêté à 1/16) | dépassé : le gel donne une image exactement calme ; bruit de quantification de l'historique gardé (§3.23) | `frozen_image_equals_converged_image` |
| D-36 coût de suréchantillonnage constant (5,5 à 6,2 ms) | dépassé : deux passes ; coût nul au repos | B2, B5 |
| D-37 changement de résolution dynamique : grain des sondes | retenu comme règle pour les autres historiques (R-U7) ; notre historique est à la définition de sortie et ne redémarre pas | `fraction_change_recompiles_nothing` ; B11 |
| D-33 débordement des demi-flottants sans pré-exposition | retenu : entrées pré-exposées, rapport des pré-expositions dans l'image (§3.18) | `exposure_jump_keeps_the_history_in_range` |
| résolution dynamique par seizièmes, marge 10 %, retour après 4 s, fraction 0,5 à 4K et 0,73 en 1080p | retenu comme point de départ des réglages (T3D-9), à mesurer ; montée par pas plus tôt, mesure datée (§3.37, §3.38) | B11 |
| plancher de 30 images par seconde du web | sans objet en natif (T3D-3) : le budget vient de l'écran lu | — |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| étage 1 (accumulateur) | réduite | correspondance vers l'anticrénelage temporel et la résolution de rendu de Trillion3D ; réglages non portés dits par la commande d'export (T3D-8) |
| étage 2 (réseau) | perdue | WebGPU n'a qu'une extension expérimentale de matrices (étude partie 4 §2.8) : bloqué et dit ; repli sur l'étage 1 |
| agrandisseurs des fabricants | perdue | dit avant l'export |
| résolution dynamique | gardée | correspondance vers la résolution dynamique de Trillion3D (son budget de frame) |
| gel de la scène immobile | gardée | correspondance vers l'image tenue de Trillion3D |
| coupures (`upscale.history.cut`) | gardée | correspondance tenue par `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (T3D-7) |
| commandes et réglages `upscale.*` | réduite | table de correspondance de l'export |

## 9. Surface de commande
[015-surface-de-commande-et-reglages.md](015-surface-de-commande-et-reglages.md)

### Réglages
[015-surface-de-commande-et-reglages.md](015-surface-de-commande-et-reglages.md)

### Dans l'éditeur

Décision : DEC-063. L'éditeur a **déjà** un panneau « Qualité » avec une section « Résolution » et une
section de diagnostic (`crates/t3dd_editor/src/panels.rs`, `QUALITY_SECTIONS`). La section
« Résolution » a déjà ses six modes et ses champs « Échelle » et « Adaptative » (§3.2 bis) : ce design
**ne les redéfinit pas**, il les relie aux réglages. Il ajoute seulement les lignes qui manquent. Les
composants sont ceux de l'éditeur (DEC-265). Tout est livré par `image-temporelle-L5-editeur`.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| les six modes et les champs « Échelle » et « Adaptative » **existants** | lignes existantes, branchées sur les réglages (table du §3.2 bis) | `t3dd_editor` (`src/quality_upscale.rs`) | `image-temporelle-L5-editeur` | `settings.set upscale.fraction.mode`, `upscale.fraction`, `upscale.vendor.quality` |
| méthode voulue et effective, raison d'un refus | ligne neuve de la même section | idem | idem | `settings.set upscale.method`, `upscale.status`, `upscale.methods.list` |
| bornes de la fraction ; courbe du temps de carte et de la fraction des dernières secondes | ligne et petit graphe neufs | idem | idem | `upscale.dynamic.status` |
| historique : âge, mémoire, dernière coupure ; bouton « couper l'historique » | lignes et bouton neufs | idem | idem | `upscale.history.list`, `upscale.history.cut` |
| état de gel de chaque vue, réveil | indicateur sur la vue 3D, ligne du panneau | idem | idem | `upscale.status`, `upscale.freeze.wake` |
| mémoire d'un fabricant (mesure globale et source) **dans le processus enfant de « Jouer »** (DEC-340 : jamais dans l'éditeur), budget ; bouton « libérer » | lignes | idem | idem | `upscale.history.list`, `upscale.vendor.flush`, `settings.set upscale.vendor.memory_budget_mib` |
| vues de diagnostic (poids, rejet, découverte, objets fins, réactivité, mouvement, transparence, décisions, gigue) | entrées de la section de diagnostic existante | idem ; les modes eux-mêmes sont dans `t3dd_upscale` (`src/debug.rs`, lot L2) | idem | `upscale.debug.view` |
| étage 2 : poids, variante, chemin, taille, calibration | lignes ; bloquées et dites tant que `upscale_learned` n'est pas pris | idem | idem | `upscale.learned.info`, `upscale.learned.calibrate` |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes de la table du §9.

## 10. Stack et dépendances
[016-stack-frontieres-tests-et-mesures.md](016-stack-frontieres-tests-et-mesures.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| reprendre la chaîne de TSR avec d'autres noms (guide à la définition de rendu, moiré, résurrection, couverture) | elle marche, elle est publiée en partie | « jamais pareil » (DEC-069) ; huit passes, 200 à 740 Mo d'historique à 4K ; notre accumulateur à poids explicite fait le même travail en deux passes et 57 Mo (calcul) |
| boîte « moyenne ± écart-type » pour le rejet | réputée moins sujette aux valeurs isolées (Yang 2020) | brevet US 10,116,916 (T-NON-5, DEC-163) |
| historique à 150 ou 200 % de la sortie | moins de flou de rééchantillonnage | mémoire et bande passante multipliées par 2,25 à 4 ; la lecture Catmull-Rom limite déjà ce flou (Yang 2020 §6.1) ; **rouvrable** si B1 montre une perte de netteté au-delà du bruit |
| un réseau qui prédit la couleur | plus libre | peut inventer ; difficile à entraîner (PSSR, première version : quatre mois de GPU) ; aucune garantie d'enveloppe convexe |
| un réseau à état caché (caractéristiques récurrentes) | la recherche l'emploie | brevet d'Arm US 12,211,183 ; écarté par DEC-327 |
| un moteur d'inférence tiers dans le jeu | moins de code | une dépendance lourde par plateforme ; nos trois chemins en Slang suffisent pour un petit réseau |
| entraîner en Python | outillage courant | « tout en Rust » pour les outils ; `burn` et `candle` existent, sous licences admises en tête |
| un fabricant comme chemin par défaut | qualité publiée élevée | fermé, lié à un matériel, change avec les pilotes (DEC-146, DEC-148) |
| imposer une taille mémoire aux fabricants | contrôle strict | révisé par DEC-331 : le SDK alloue ce qu'il veut ; mesure, affichage, libération et budget suffisent |
| profondeur de champ avant l'agrandisseur par défaut | évite une passe à pleine définition | révisé par DEC-331 (source AMD) ; reste comparée par B7 |
| produire les copies réduites dans l'agrandisseur | évite une passe de réduction | lie les fabricants à un chemin plus lent ; deux chemins à tenir (spec §12) |
| une période minimale fixe de huit images entre deux fractions | évite de casser la gigue | la suite progressive ne casse pas ; la stabilité vient d'une borne de fréquence réglable (§3.38, étape 7) |
| un état d'échantillonneur par biais, quantifié | forme habituelle | les dérivées exactes de `014` rendent le biais gratuit |
| une passe d'anticrénelage spatial des pixels rejetés | forme de l'app de référence | le noyau s'élargit dans la même passe |
| une seule cible partagée par les vues, rectangles placés par fraction haute | moins de ressources en écran partagé | chaque vue de `014` a ses textures ; le partage oblige à aligner et à placer |
| porter FSR vers Metal | demandé « à évaluer » par le brief | §3.48 : aucun gain attendu sur l'étage 1 ; MetalFX couvre Apple |

## 12. Plan de tests et de mesures
[016-stack-frontieres-tests-et-mesures.md](016-stack-frontieres-tests-et-mesures.md)

## 13. Écarts, risques, questions ouvertes
[017-ecarts-risques-questions-et-lots.md](017-ecarts-risques-questions-et-lots.md)

Questions tranchées : Q-U1, Q-U2 et Q-U3 par DEC-336 ; l'ancienne question du Mac M5 par DEC-332 (non :
ces chemins restent conçus sans être mesurés) ; le SDK de fabricant dans l'éditeur par DEC-340 (jamais).
Aucune question ne reste ouverte (§13.5).

## 14. Découpage en lots
[017-ecarts-risques-questions-et-lots.md](017-ecarts-risques-questions-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Les défauts « à mesurer » fixés par les
bancs s'écrivent dans la table des réglages (§9) par le lot qui les mesure.

- 2026-12-19 : **ajout** de la méthode `edge_antialias` (§3.28 ter, §3.6), demandé par la relecture des
  specs pour le mainteneur. Aucune promesse retirée : `off` et `simple` restent ; les vues `Capture` et
  les reflets plans prennent `edge_antialias` par défaut (`upscale.edge_antialias.capture_views`).
  Lignes ajoutées : réglages (§9), API (`UpscalerId`), B1, lot L1.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
