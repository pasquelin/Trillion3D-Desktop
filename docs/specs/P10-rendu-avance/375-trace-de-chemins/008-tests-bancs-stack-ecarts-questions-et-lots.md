# Tracé de chemins — 10. Stack ; 12. Tests et bancs ; 13. Écarts, demandes, questions ; 14. Lots
Index : [003-trace-de-chemins-sommaire-et-validation.md](003-trace-de-chemins-sommaire-et-validation.md)

## 10. Stack et dépendances

| Élément | Choix | Licence | Remarque |
|---------|-------|---------|----------|
| noyaux du traceur, du réseau en U et du filtre du film | Slang (exception des shaders), compilés par la chaîne de `013` | — | aucun code tiers ; produits de matrices par `t3dd_matmul.slang` de `032` |
| poids du réseau spatial | ceux d'Open Image Denoise, livrés comme données | Apache-2.0 | avis de licence dans le jeu livré ; contrôle de licence au lot |
| bibliothèque d'Intel (option) | crate-frontière `t3dd_oidn`, appel de la bibliothèque C | Apache-2.0, chaîne à contrôler (TBB : Apache-2.0 `[à vérifier]`) | dossier `unsafe` de DEC-083 au lot ; le conducteur inscrit la crate (DEC-086) |
| FLIP et HDR-FLIP | module `measure` de `t3dd_test_scenes` | à nous (BSD-3 de l'article) | aucune autre copie |
| cadre de débruitage temps réel, MetalFX compris | `t3dd_denoise` et module `gi_denoise_system` de `022` | — | lus, jamais refaits |

Aucune autre dépendance. `cargo deny` contrôle la chaîne entière au lot qui ajoute une dépendance.

## 12. Plan de tests et de mesures

### 12.1 Essais (dans `cargo test`, jamais dans le jeu livré)

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `white_furnace_conserves_energy` | four blanc : une sphère blanche non absorbante dans un ciel uniforme disparaît, écart sous 0,1 % (T-RND-28) |
| `reference_mode_has_no_clamp` | en `reference`, aucun plafond ni approximation n'est actif |
| `trace_is_deterministic_on_a_device` | deux traces de la même clé donnent les mêmes octets |
| `refine_equals_one_go_traced` | l'affinage de `367` donne les octets d'un rendu d'un coup, avec le traceur |
| `path_classes_sum_to_beauty` ; `light_groups_sum_to_beauty` | les passes se somment à l'image |
| `compute_traversal_matches_hardware` | troisième chemin de `gi_trace.slang` (calcul exact, de `022`) et requêtes de rayons : mêmes impacts sur les mires, lus par le traceur |
| `trace_compiles_nothing_after_load` | aucune compilation de pipeline après le chargement |
| `trace_allocates_nothing_per_frame` | aucune allocation par image (C-2) |
| `idle_converged_trace_costs_nothing` | convergé et immobile : zéro passe de carte (C-5) |
| `scene_change_keeps_previous_until_better` | la vue ne revient jamais au bruit après un changement |
| `compare_reports_flip_per_path_class` | le rapport donne chaque classe et refuse une référence trop bruitée |
| `film_filter_uses_common_reprojection` | le filtre du film suit la reprojection et la validité du cadre de `022`, pas un flot estimé |
| `film_filter_uses_no_color_patch` | aucun poids du filtre du film ne vient d'une distance entre patchs de couleur (repli de `006` §3.17) |
| `film_frame_record_names_neighbours` | la fiche d'une image débruitée nomme les empreintes de ses `2k` voisines ; une voisine refaite marque l'image à refaire |
| `trace_uses_only_gi_trace` | le traceur n'a aucune traversée à lui : tout rayon passe par `trace_closest` ou `trace_any` |
| `reference_scene_has_no_silent_drop` | un objet absent de la scène tracée « référence » est compté et dit |
| `holdout_and_visibility_masks_match_realtime` | objet découpé et masques de visibilité donnent la même couverture que le temps réel |
| `denoisers_agree` | `unet_shader` et `oidn_library` sous `denoise.parity_flip` |
| `module_off_costs_nothing` | module éteint : aucune passe, aucune mémoire |

### 12.2 Bancs

| Banc | Ce qu'il mesure | Seuil ou cible publiée |
|------|-----------------|------------------------|
| `bench/trace-convergence` | HDR-FLIP et relMSE selon le temps, contre une image à très grand nombre d'échantillons ; nous et Unreal, scènes `cmp-*` et mires ; chemin requêtes de rayons et chemin calcul | **cible : l'erreur d'Unreal en moins de la moitié de son temps** ; plancher : plus rapide ; fixe `samples.max`, `noise_flip`, `rr.start_bounce`, `batch.budget_ms` |
| `bench/trace-meme-image` | HDR-FLIP du temps réel contre la référence, par classe, aux cinq niveaux ; donne la référence de `370` B-li-1, de `371`, `376`, `026` et des mires de `011` | publié ; une classe dont l'écart monte est un défaut de son module |
| `bench/trace-face-a-unreal` | écart entre notre référence et celle d'Unreal (DEC-075) sur les scènes `cmp-*` | publié |
| `bench/trace-debruitage` | HDR-FLIP à échantillons égaux, avec et sans réseau en U ; scintillement après le filtre du film (module `measure`) ; nous, Unreal (spatial et temporel) | moins d'écart et moins de scintillement qu'Unreal à échantillons égaux (T-FILM-6) ; fixe `film_filter.radius_frames` |
| `bench/trace-reprise` | temps entre un changement et la première image débruitée dont le bruit est sous le seuil d'aperçu ; nous et Unreal | **cible : 10× plus court qu'Unreal** |
| `bench/trace-immobile` | coût de carte après convergence, scène immobile, volumes compris | zéro passe (C-5) |
| `bench/trace-four-blanc` | perte d'énergie, verre épais, intérieur sombre, sous la surface | sous 0,1 % |
| `bench/trace-film` | temps par image de film à HDR-FLIP égal ; nous et la file de film d'Unreal | plus rapide qu'Unreal ; cible le double |
| `bench/trace-memoire` | mémoire à 4K par plans choisis ; aucune croissance par échantillon | publiée ; aucune croissance |
| `bench/trace-guidage` | gain du guidage à temps égal, intérieur éclairé par une fente | décide le défaut de `guiding.enabled` |
| `bench/trace-spectral` | écart RVB contre spectral, mires de couleur et de verre | publié |
| `bench/trace-plusieurs-cartes` | gain par carte ajoutée | conçu sans être mesuré (une carte sur la machine de mesure) |

Chaque banc a sa fiche (machine, commande, commit) dans `bench/`. Sur la M2 Max, tout chiffre porte
« sans unité de rayons ». Un banc à la fois ; jamais l'app de référence pendant un banc.

## 13. Écarts, risques, demandes aux autres specs, questions

### 13.1 Demandes aux autres specs

| Id | Spec | Demande | Pourquoi |
|----|------|---------|----------|
| D-015-1 | `015` (validée) | une entrée « rayons » de chaque matière, tirée **du même source** que l'entrée tramée : évaluer, tirer une direction, densité ; une seule variante par matière, inscrite à l'inventaire de `013` ; groupe de lumières posé sur chaque lumière | même image (EX-3) ; aucune permutation (D6) |
| D-015-2 | `015` | un compteur de version des matières et des lumières, publié à chaque changement | §3.10 |
| D-015-3 | `015` | les **triangles émissifs** des matières dans l'arbre de lumières lu par `sample_lights` ; la **reconstruction par branche** quand une seule lumière change (aujourd'hui l'arbre se refait entier à chaque `light_version`, ou se réduit seul quand l'intensité change) | §3.5 ; un seul arbre dans le moteur |
| D-015-4 | `015` | un nœud de matière « qualité tracé » qui choisit une branche selon le mode de rendu (temps réel ou tracé), dans la même variante | §3.3 (M1) |
| D-015-5 | `015` | par lumière : visible ou non des rayons de caméra ; liaison de lumière et d'ombre (une lumière éclaire ou ombre seulement certains objets), la même pour le temps réel et le traceur | §3.3 |
| D-014-1 | `014` (validée) | un compteur de version de la liste d'instances ; la vitesse exacte lisible au point touché par un rayon | §3.10, §3.17 |
| D-014-2 | `014` | par instance : objet découpé pour le compositing ; masques de visibilité caméra, reflets, réfraction, ombres, lumière indirecte, posés dans la table des instances lue par `022` | §3.3 |
| D-021-1 | `021` (en cours) | la scène tracée voit la coupe de la vue à son erreur, sans biais, ou le détail le plus fin résident | TDC-F4 |
| D-022-1 | `022` (en cours) | la scène tracée (structures, instances, mises à jour par changement) est un service lu par ce design ; aucune structure à lui | Q-3 |
| D-022-2 | `022` | **tranché par le conducteur** : `022` porte la traversée **exacte des triangles** en calcul, troisième chemin de `gi_trace.slang`, pour toute carte sans interface de rayons et pour WebGPU ; mêmes impacts que le chemin matériel | TDC-F5 |
| D-022-4 | `022` | une **configuration « référence »** de la scène tracée : coupe à l'erreur de la vue sans biais, ou la plus fine résidente ; matière simplifiée ignorée ; aucune sortie silencieuse d'un objet ; construite à la demande du traceur, et seulement alors | EX-3, TDC-F4 |
| D-022-5 | `022` | un mode `path_traced` du cadre de débruitage (`t3dd_denoise`) pour l'aperçu qui bouge ; une ligne « aperçu du tracé de chemins » dans la politique de `gi_denoise_system` (MetalFX) | §3.18 ; un seul cadre |
| D-024-1 | `024` (validée) | ciel, atmosphère, nuages et brouillard exposés en forme volumique juste (densités et fonctions de phase), en plus des tables du temps réel | EX-2 |
| D-024-2 | `024` | la fin d'image accepte l'image tracée comme entrée de la vue, avec la même exposition | §3.1 étape 7 |
| D-024-3 | `024` | projections orthographique et panoramique (équirectangulaire, cube, œil de poisson) de la caméra, lisibles par un rayon primaire | §3.2, §3.3 (M1) |
| D-026-1 | `026` (validée) | les grilles de fumée et de feu lisibles comme volumes par le traceur (densité, température, émission) | EX-1 |
| D-026-2 | `026` | une géométrie de rayons pour les particules en sprites et en rubans, dans la scène tracée de `022` | §3.3 |
| D-031-1 | `031` (en cours) | une lecture de page par un rayon, à un niveau choisi par cône de rayon, sans attente, avec un compteur de manques | D13 |
| D-367-1 | `367` (validée) | le réglage de rendu du travail accepte `path_traced` ; les plans de classes et de groupes sont des plans d'accumulation | §3.15 |
| D-367-2 | `367` | trois étapes du travail de film : `images` (accumulations brutes gardées), `denoise` (plages qui se recouvrent de `k` images), `encode` ; la fiche d'une image débruitée nomme les empreintes de ses voisines ; « une image ne dépend d'aucune autre » reste vrai à l'étape `images` | §3.17 |
| D-013-1 | `013` (validée) | les noyaux du traceur, les variantes « rayons » des matières, le réseau en U et le filtre du film à l'inventaire, prêts avant l'allumage du module | D6 |

Les specs en cours (`021`, `022`, `025`, `031`) s'écrivent en même temps : ce design ne touche pas leurs
dossiers. Le conducteur leur transmet ces demandes.

### 13.2 Écarts à la spec d'Unreal

| Écart | Raison |
|-------|--------|
| pas de débruiteur temporel par régression | brevet US 10,096,088 |
| pas de bibliothèque de NVIDIA | licence fermée (DEC-149) |
| pas de réservoirs ni de cache neuronal | DEC-149 |
| pas de limite de 32 rebonds | roulette russe par énergie, plafond de sécurité seulement |

### 13.3 Risques

| Risque | Effet | Parade |
|--------|-------|--------|
| la M2 Max n'a pas d'unité de rayons | temps de convergence long ici | la cible se juge à machine égale face à Unreal, sur la même machine ; le chemin calcul est mesuré aussi |
| le réseau en shaders est plus lent que la bibliothèque | débruitage de film plus long | produits de matrices de la carte ; option `oidn_library` |
| la configuration « référence » de `022` tarde | la comparaison mélange géométrie et lumière | demande D-022-4 ; `isolate = all` le dit dans le rapport |
| Open Image Denoise 3 tarde, ou tombe sous US 11,532,073 ou US 10,475,165 | pas de temporel neuronal ouvert | le filtre du film à nous est le chemin ; OIDN 3 reste une évaluation après lecture des brevets |
| le conseil juge le filtre du film sous US 10,096,088 | méthode à changer | repli déjà choisi : poids tirés seulement de la géométrie et des demi-images (`006` §3.17) |
| brevets non lus (volumes, sous la surface) | méthode à changer | lot `trace-de-chemins-brevets` avant tout code de ces parties |

### 13.4 Ce qui n'a pas pu être vérifié

- La sortie d'Open Image Denoise 3 après le 2026-12-19, et sa licence.
- La chaîne de licences de la bibliothèque d'Intel (dépendances de la version 2.5).
- Les brevets listés « non lus » au §2.8, et l'état légal complet de US 10,096,088.
- L'agrandissement d'Open Image Denoise 3 (seule source : un résumé non officiel).
- Le traçage des particules et les caméras orthographique et panoramique dans le traceur d'Unreal.
- Une interface de rayons dans WebGPU.
- Le détail de la géométrie virtualisée dans la scène tracée d'Unreal.
- Tous les gains : rien n'est mesuré.

### 13.5 Questions pour le mainteneur

| Id | Question | Options | Recommandation | Tranché le 2026-12-19 (DEC-367) |
|----|----------|---------|----------------|---|
| Q-A | Quel débruiteur spatial par défaut ? | (1) réseau d'Open Image Denoise exécuté par nos shaders, poids Apache-2.0 ; (2) bibliothèque d'Intel en crate-frontière ; (3) réseau entraîné par nous | **(1)** : tout en Rust et Slang, aucun `unsafe`, toutes les cartes et le web ; (2) en option pour comparer | option 1, réseau d'Open Image Denoise exécuté par nos shaders |
| Q-B | Le mode spectral : dans les premiers lots ou après ? | (1) après le noyau et le film ; (2) dès le noyau | **(1)** : il ne sert pas la comparaison au temps réel ; il sert le film | option 1, après le noyau et le film |
| Q-C | Entraîner nos propres poids plus tard ? | (1) oui, dans un sujet neuf, à partir de nos références ; (2) non | **(1)**, après mesure de `bench/trace-debruitage` | option 1, oui, plus tard |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec. Ordre conseillé. Aucun code avant la validation de
cette spec ; aucun code d'une partie à brevet avant le lot `trace-de-chemins-brevets`.

| Lot | Contenu | Dépend de | Bancs et essais |
|-----|---------|-----------|-----------------|
| `trace-de-chemins-brevets` | lecture des brevets, texte seulement : **US 10,096,088, revendication 1 et ses dépendantes en entier**, puis avis du conseil en propriété industrielle avant tout code du filtre du film (DEC-161) ; suivi des volumes et marche sous la surface (Disney) ; licence et brevets d'Open Image Denoise 3 à sa sortie (US 11,532,073, US 10,475,165). L'arbre de lumières n'y est pas : `015` l'a lu. Les arbres larges et les brevets de type SVGF sont lus par `022` | — | rapport écrit dans ce dossier |
| `trace-de-chemins-noyau` | module, front d'onde, surfaces, lumières par `sample_lights` de `015`, ciel, roulette russe, demi-plans, arrêt, modes ; rayons par `gi_trace.slang` de `022` (Metal d'abord) | D-015-1, D-015-3, D-022-1, D-022-4, D-013-1 | four blanc, déterminisme, zéro compilation, zéro allocation |
| `trace-de-chemins-changements` | changements classés, image d'avant gardée, zéro passe à l'arrêt | noyau ; D-014-1, D-015-2 | `bench/trace-immobile` |
| `trace-de-chemins-comparaison` | `pathtrace.compare`, classes de chemins, règle du bruit, vue partagée chiffrée | noyau ; D-024-2 | `bench/trace-meme-image` |
| `trace-de-chemins-volumes-et-sous-surface` | volumes, atmosphère et nuages justes, marche sous la surface, cheveux par `371`, particules en sprites et rubans | noyau ; brevets ; D-024-1, D-026-1, D-026-2 | four blanc des volumes |
| `trace-de-chemins-repli-calcul` | aucun code de traversée : le traceur choisit le troisième chemin de `gi_trace.slang` (calcul exact, livré par `022`) et prouve l'accord des impacts | noyau ; D-022-2 | `compute_traversal_matches_hardware` |
| `trace-de-chemins-debruitage-spatial` | réseau en U en shaders par `t3dd_matmul.slang`, paliers progressifs ; aperçu qui bouge par le mode `path_traced` de `022` | noyau ; D-022-5 | `bench/trace-reprise`, `denoisers_agree` |
| `trace-de-chemins-oidn` | crate-frontière de la bibliothèque d'Intel, dossier `unsafe` | débruitage spatial | `denoisers_agree` |
| `trace-de-chemins-filtre-du-film` | étape `denoise` du film, plages qui se recouvrent, fiches des voisines, poids sans patch de couleur | débruitage spatial ; brevets (avis du conseil) ; D-367-2 ; cadre de `022` | `bench/trace-debruitage` |
| `trace-de-chemins-film` | moteur de sous-image de `367`, plans par classe et par groupe, affinage, objet découpé, visibilités, caméras orthographique et panoramique | noyau ; D-367-1, D-014-2, D-024-3, D-015-5 | `bench/trace-film`, `refine_equals_one_go_traced` |
| `trace-de-chemins-editeur` | mode de vue, barre d'avancement, vues de diagnostic, panneau | comparaison | revue à l'écran |
| `trace-de-chemins-adaptatif-et-guidage` | échantillonnage adaptatif ; guidage en option | noyau ; brevets | `bench/trace-guidage` |
| `trace-de-chemins-spectral` | mode spectral (Q-B) | noyau | `bench/trace-spectral` |
| `trace-de-chemins-plusieurs-cartes` | file de lots partagée, somme ordonnée | noyau | `bench/trace-plusieurs-cartes` |
| `trace-de-chemins-web` | export : chemin calcul, réseau sur WebGPU | repli calcul ; débruitage spatial | mire tracée dans le navigateur |
| `trace-de-chemins-bancs` | bancs `trace-convergence`, `trace-face-a-unreal`, `trace-memoire`, `trace-four-blanc` et rapport | noyau, film, débruitage | tous les §12.2 |
