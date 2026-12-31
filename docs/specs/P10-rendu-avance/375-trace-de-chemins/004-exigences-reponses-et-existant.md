# Tracé de chemins — 2. Exigences, réponses, existant, propriété, brevets, nos risques
Index : [003-trace-de-chemins-sommaire-et-validation.md](003-trace-de-chemins-sommaire-et-validation.md)

## 2.1 Exigences du sujet

| Id | Exigence | Réponse | Où |
|----|----------|---------|----|
| EX-1 | toutes les fonctions attendues, sur toutes les plateformes, repli sans rayons matériels | surfaces, verre, sous la surface, cheveux, volumes, ciel, atmosphère, nuages, brouillard, autocollants, lumières à surface et à motif ; repli par la traversée exacte en calcul de `022` (même scène) | §3.3, §3.8, §3.12 |
| EX-2 | image juste par défaut | mode `reference` : aucun plafond, aucune caustique approchée, atmosphère et lentille justes ; le mode `preview` peut couper, et le dit | §3.6, §3.9 |
| EX-3 | même scène que le temps réel | même liste d'instances (`014`), même code de matière (`015`), mêmes lumières et même arbre (`015`), même scène tracée en configuration « référence » (`022`, D-022-4), même détail de géométrie (`021`) | §3.2 |
| EX-4 | écart chiffré, par composante | `pathtrace.compare` : HDR-FLIP global et par classe de chemin, carte d'écart, bruit de la référence | `006` §3.14 |
| EX-5 | image lisible dès les premiers échantillons | réseau en U aux paliers 1, 2, 4, 8… échantillons, hors du chemin de l'image ; vue qui bouge : mode `path_traced` du cadre de `022` | `006` §3.18 |
| EX-6 | ne pas tout jeter | trois sortes de changement : vue, lumière, matière ; l'image débruitée d'avant reste affichée jusqu'à ce que la nouvelle la vaille | §3.10 |
| EX-7 | rien ne coûte à l'arrêt | après convergence et sans changement : zéro passe de carte | §3.10, D16 |
| EX-8 | débruitage temporel sans brevet, mouvement exact | filtre du film à nous, étape à part du travail de film ; poids tirés de la géométrie et des demi-images, sans patch de couleur ; reprojection et validité du cadre de `022` | `006` §3.17 |
| EX-9 | aucune compilation après le chargement | front d'onde : un noyau par étape ; une variante de matière de rayons par matière, dans l'inventaire de `013` | §3.4, D6 |
| EX-10 | déterministe sur un appareil | ordre de somme fixe par pixel ; suite pure de la clé d'échantillon (`367` §3.12) | §3.5 |
| EX-11 | passes par groupe de lumières et par chemin | classes de chemins et groupes de lumières, en plans d'accumulation de `367` | `006` §3.15 |
| EX-12 | tout pilotable, tout réglable | §9 de `007` ; une seule source par réglage (`163`) | `007` |

## 2.2 Exigences des briefs et des techniques

| Source | Exigence | Réponse |
|--------|----------|---------|
| T-RND-18 (SHOULD) | rendu de référence par tracé de chemins, dans le moteur, pour vérifier le temps réel ; il ne juge pas C-11 | ce design ; `pathtrace.compare` ; la référence de C-11 reste celle de DEC-075 |
| T-RND-28 (MUST) | banc de calibration : FLIP en Rust, four blanc, tracé de chemins | le traceur est la référence de `bench/indirect-qualite` (`370` B-li-1) et des bancs de lumière de `371`, `376`, `026` ; four blanc en essai permanent |
| T-FILM-5 (MUST) | accumulation, flou et profondeur exacts, repère de convergence ; plancher sans débruiteur | le traceur est un moteur de sous-image du film de `367` ; la convergence se lit par le bruit des deux demi-images |
| T-FILM-6 (SHOULD) | débruitage de film par Open Image Denoise ou à nous ; FLIP à nombre d'échantillons égal | `006` §3.16 et §3.17 ; Q-1 |
| T-RND-9 (SHOULD, DEC-149) | pas de réservoirs ; arbre de lumières et filtre à nous | arbre de lumières de `015` (`sample_lights`) ; cadre de débruitage de `022` ; aucun réservoir, ni d'un pixel à l'autre ni d'une image à l'autre |
| T-GPU-17 | structures d'accélération comme ressource du graphe | lues par `accel_read` (`012`) ; construites par `022` |
| DEC-141 | sans plafond sur la grosse machine | aucune limite en dur ; plusieurs cartes ; rebonds réglés par énergie |
| DEC-142, DEC-148 | toute fonction écrite, bloquée seulement où le matériel manque ; aucun trait de machine supposé | table des chemins §3.12 ; faits `gpu.*` lus au démarrage |
| DEC-182 | qualité maximale par rayons en P10 | ce design |
| brief P10 C-11 | « le rendu de référence du moteur (T-RND-18) sert de vérification » | `pathtrace.compare` |

## 2.3 Questions du sujet

| Id | Question | Réponse |
|----|----------|---------|
| Q-1 | débruiteur spatial par défaut | réseau en U à prédiction directe, poids d'Open Image Denoise (Apache-2.0), exécuté par nos shaders ; la bibliothèque C++ reste une option en crate-frontière ; **question au mainteneur** (`008` §13.5 Q-A) |
| Q-2 | arrêt de l'accumulation | par bruit atteint (écart des deux demi-images sous un seuil) ou par nombre au plus ; le premier atteint arrête |
| Q-3 | propriétaire de la scène tracée | `022`, tranché par le conducteur : scène tracée, configuration « référence », traversée exacte en calcul (troisième chemin de `gi_trace.slang`) ; ce design la lit par `trace_closest` et `trace_any` ; demandes D-022-1, D-022-2, D-022-4 |
| Q-4 | ce qui survit à un changement | §3.10 |
| Q-5 | mode spectral | oui, en option ; éteint pour la comparaison au temps réel ; **question au mainteneur** sur son lot (Q-B) |

## 2.4 Décisions reprises

DEC-069 (vitesse et qualité ensemble), DEC-075 (référence de C-11), DEC-083 et DEC-086 (`unsafe` et crates-frontière),
DEC-141, DEC-142, DEC-148, DEC-149, DEC-182, DEC-260, DEC-264, DEC-265 (interface en composants), DEC-313
(techniques connues vérifiées), DEC-322 (aucun amendement), DEC-323.

## 2.5 Ce qui existe déjà et que ce design réutilise

| Existant | Spec | Ce que ce design en prend |
|----------|------|---------------------------|
| clé d'échantillon, instant, accumulateur somme et poids, affinage, travail de film | `367` §3.12 à §3.15 (validée) | le traceur est une façon de rendre une sous-image ; il écrit dans les mêmes plans |
| gigue pure `JitterPlan::offset_for_key` | `032` (validée) | le décalage sous le pixel de chaque échantillon |
| point de pupille, obturateur, lentille | `024` §3.66, §3.67 (validée) | la caméra du rayon primaire ; aucun composant de caméra neuf |
| passes d'identifiants, élimination ordonnée, mode de référence par tramage | `014` §3.19 (validée) | identifiants et vitesses de la première surface vue ; la comparaison oppose le traceur au rendu temps réel ou au mode de référence par tramage |
| matières, lumières, unités physiques | `015` (validée) | le même code de matière, évalué par rayons (demande D-015-1) |
| niveau sans plafond, groupe `capture` | `369` (validée) | le traceur n'a pas de niveau propre ; ses réglages sont au groupe `capture` |
| lumière indirecte, banc B-li-1 | `370` (validée) | ce design donne la référence tracée de B-li-1 |
| FLIP, HDR-FLIP, stabilité, four | `011` mires, `t3dd_test_scenes::measure` | toute mesure d'écart ; aucune autre copie de FLIP |
| arbre de lumières, `sample_lights` | `015` §3.24, §3.25 (validée) | le tirage des lumières ; demande D-015-3 |
| cadre de débruitage, reprojection, validité, `gi_denoise_system` | `022` §3.28 à §3.33 (en cours) | l'aperçu qui bouge et la reprojection du filtre du film ; demande D-022-5 |
| scène tracée, `trace_closest`, `trace_any` | `022` §3.18 (en cours) | tout rayon du traceur |
| produits de matrices `t3dd_matmul.slang` | `032` partie 011 (validée) | le réseau en U |
| précalcul de la lumière sur toute carte (sondes, sans carte de lumière) | `370` §3.20 (validée) | rien : la cuisson de lumière, qui partage le noyau tracé, a son propriétaire dans `370` |
| structures d'accélération, compaction, rayons | `010` §3.18 (validée) | requêtes de rayons, tri par la carte quand elle le porte |
| graphe de rendu, `accel_read` | `012` (validée) | toutes les passes du traceur |
| inventaire des pipelines, attente hors ligne | `013` (validée) | noyaux et variantes de matière de rayons |
| fin d'image, exposition, HDR-FLIP avant la courbe | `024` §3.70 (validée) | l'image tracée passe par la même fin d'image |

## 2.6 Qui possède quoi

| Sujet | Propriétaire | Ce design |
|-------|--------------|-----------|
| scène tracée (structures, instances, mises à jour, configuration « référence », traversée exacte en calcul) | `022` | lit par `gi_trace.slang` ; demandes D-022-1, D-022-2, D-022-4 |
| détail de la géométrie virtualisée dans la scène tracée | `021` | demande D-021-1 |
| pages de texture résidentes | `031` | demande D-031-1 |
| fonction de matière (évaluer, tirer, densité) | `015` | demande D-015-1 ; l'appelle |
| cheveux (fonction de diffusion, brins dans la scène tracée) | `371` | l'appelle (son §3.19) |
| ciel, atmosphère, nuages, brouillard, lentille, fin d'image | `024` | demande D-024-1, D-024-2 |
| volumes de fumée et de feu | `026` | demande D-026-1 |
| intégrateur, accumulation tracée, échantillonnage, lumières tirées, guidage, spectre | **ce design** | possède |
| réseau en U spatial et filtre du film (hors temps réel) | **ce design** | possède ; code dans `t3dd_path_tracer` |
| cadre de débruitage du moteur (`t3dd_denoise`), mode `path_traced` de l'aperçu, MetalFX (`gi_denoise_system`) | `022` | lit ; demande D-022-5 ; aucun réglage à lui |
| commande de comparaison, règle du bruit de référence | **ce design** | possède ; la mesure vient de `measure` |
| travail de film, sorties, plages | `367` | ce design y ajoute un moteur de sous-image |

## 2.7 Choix par choix

| Sujet | Nous faisons | Gain attendu | Banc |
|---------------------|--------------|--------------|------|
| Débruitage (`TDC-R1`) | débruitage progressif aux paliers, hors du chemin de l'image | image lisible après 1 à 4 échantillons au lieu de 2 048 | `bench/trace-reprise` |
| Remise à zéro (`TDC-R2`) | trois sortes de changement ; image d'avant gardée jusqu'à ce que la nouvelle la vaille | aucun retour au bruit visible | `bench/trace-reprise` |
| Mode de référence (`TDC-R3`) | mode `reference` sans plafond ni approximation | référence juste ; four blanc à 0,1 % | `bench/trace-four-blanc` |
| Géométrie tracée (`TDC-R4`) | même détail que la vue | écart de comparaison dû à la lumière seule | `bench/trace-meme-image` |
| Sans rayons matériels (`TDC-R5`) | troisième chemin de `gi_trace.slang` : traversée exacte des triangles en calcul, portée par `022` | référence sur toute plateforme, web compris | `bench/trace-convergence` (chemin calcul) |
| Permutations de matières (`TDC-R6`) | front d'onde, une variante par matière dans l'inventaire | zéro compilation après chargement | `trace_compiles_nothing_after_load` |
| Filtre temporel (`TDC-R7`) | filtre du film à nous, étape `denoise` sur des plages qui se recouvrent, sans patch de couleur | moins de scintillement à échantillons égaux | `bench/trace-debruitage` |
| Mouvement (`TDC-R8`) | reprojection du cadre de `022`, tirée des vitesses exactes de `014` | aucune traînée sur les surfaces fines | `bench/trace-debruitage` |
| Rebonds (`TDC-R9`) | roulette russe réglée par l'énergie restante ; plafond de sécurité réglable | verre et intérieurs justes, sans temps perdu | `bench/trace-convergence` |
| Mesure d'écart (`TDC-R10`) | `pathtrace.compare` et vue partagée chiffrée | l'artiste lit un chiffre | essai `compare_reports_flip_per_path_class` |
| Lots de calcul (`TDC-R11`) | lots bornés par un budget de temps mesuré | carte pleine sans délai dépassé | `bench/trace-convergence` |
| Volumes (`TDC-R12`) | structure de volume refaite à son changement seulement | zéro passe à l'arrêt | `bench/trace-immobile` |
| Composantes (`TDC-R13`) | classes de chemins et groupes de lumières | compositing par lumière | essai `light_groups_sum_to_beauty` |
| Arrêt du calcul | arrêt au bruit atteint | même qualité, moins d'échantillons | `bench/trace-convergence` |

**Cible chiffrée (C-10 du traceur).** Le temps pour atteindre un HDR-FLIP donné, face à une image à très grand
nombre d'échantillons, a un budget à fixer par la mesure. `bench/trace-convergence` le publiera.

## 2.8 Brevets

| Sujet | État | Ce que fait ce design |
|-------|------|------------------------|
| réservoirs (ReSTIR), cache neuronal | brevets accordés (DEC-149) | rien de cette forme |
| US 10,096,088 (actif, échéance 2036-10-23) | revendication 1 lue sur la page publique le 2026-12-19 : régression sur un voisinage, poids tirés au moins en partie d'une distance entre **patchs de couleur** | filtre du film sans patch de couleur ni régression (`006` §3.17) ; revendication entière lue au lot `trace-de-chemins-brevets` ; **avis du conseil avant le code (DEC-161)** |
| réseaux temporels (US 11,532,073 ; US 12,169,914 ; US 10,699,382 ; US 10,672,109) | listés | pas de réseau temporel ; US 11,532,073 s'applique à Open Image Denoise 3 s'il est temporel et neuronal : lecture avant toute évaluation |
| réseau à noyaux prédits (US 10,475,165) | listé | le réseau spatial prédit la couleur, pas des noyaux ; s'applique à Open Image Denoise 3 et à un réseau publié en 2025 s'ils prédisent des noyaux : lecture avant toute évaluation |
| suivi des volumes et marche sous la surface | non lus | **lot `trace-de-chemins-brevets` avant tout code de ces parties** |
| arbres larges compressés ; débruitage guidé par la variance (famille SVGF : US 11,600,036, ombres, 2023 ; US 12,423,905, variances temporelle et spatiale ; US 12,437,371 `[à vérifier]`) | lus par `022` | ce design n'a ni traversée ni filtre temps réel à lui |
| arbre de lumières | `015` : aucun brevet trouvé (2026-12-18) | arbre de `015`, lu tel quel |

Ce tableau résume des pages publiques. Ce n'est pas un avis juridique.

## 2.9 Nos risques

| Risque | Notre réponse | Vérification |
|----|---------|--------------|
| TDC-R1 | débruitage progressif (`006` §3.18) | `bench/trace-reprise` |
| TDC-R2 | changements classés (§3.10) | `scene_change_keeps_previous_until_better` |
| TDC-R3 | mode `reference` (§3.9) | `bench/trace-four-blanc` ; `reference_mode_has_no_clamp` |
| TDC-R4 | même détail (§3.2) | `bench/trace-meme-image` |
| TDC-R5 | troisième chemin de `gi_trace.slang`, porté par `022` (§3.12) | `compute_traversal_matches_hardware` |
| TDC-R6 | front d'onde (§3.4) | `trace_compiles_nothing_after_load` |
| TDC-R7 | filtre du film sans patch de couleur (`006` §3.17) | `bench/trace-debruitage` ; `film_filter_uses_no_color_patch` |
| TDC-R8 | reprojection du cadre de `022` (`006` §3.17) | `film_filter_uses_common_reprojection` |
| TDC-R9 | roulette russe par énergie (§3.6) | `bench/trace-convergence` |
| TDC-R10 | comparaison chiffrée (`006` §3.14) | `compare_reports_flip_per_path_class` |
| TDC-R11 | lots par budget (§3.11) | `bench/trace-convergence` |
| TDC-R12 | volumes refaits à leur changement (§3.7) | `bench/trace-immobile` |
| TDC-R13 | classes et groupes (`006` §3.15) | `light_groups_sum_to_beauty` |
