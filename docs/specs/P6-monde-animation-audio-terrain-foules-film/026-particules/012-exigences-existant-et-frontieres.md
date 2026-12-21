# Particules — 2. Exigences reprises ; 3.1 à 3.6 existant, frontières, modules, machines, chemins, face à Unreal (partie 1/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

Les marques des sources suivent DEC-323 : **source** (lien daté, ou fichier du dépôt), **inférence**
(raisonnement de ce design), **à mesurer** (avec son banc). Les renvois `001 §x` visent la spec
d'entrée ; `008` à `010 §x` les études du 2026-12-18 ; `003 §x` l'étude du 2026-11-18.

## 2. Exigences reprises des specs

### 2.1 Les vingt-huit exigences de la spec (`001` §14)

| Exigence | Ce que la spec demande, en bref | Prise en compte | Section |
|----------|----------------------------------|-----------------|---------|
| `EX-1` | un seul moteur, un seul langage, compilé une fois vers deux cibles, mêmes résultats | un jeu d'instructions en données, deux interprètes (Slang, Rust) vérifiés égaux à quelques ulps ; aucune option de compatibilité | §3.9, §3.10, §3.19 |
| `EX-2` | lots parallèles, tranches, finalisation hors du fil de jeu, pas fixe et préchauffage hors du fil de jeu | tranches de 64 particules, vol de tâches ; aucun fil de jeu ; préchauffage en tâche de fond | §3.19 |
| `EX-3` | bornes sûres par défaut | boîte calculée à la compilation par chaque module ; sinon boîte mesurée par la carte avec marge et retard | §3.18 |
| `EX-4` | nombre vivant connu sans bloquer, retard borné et dit | compte exact par la carte, lu par l'anneau de lecture de `010` ; majorant analytique tout de suite | §3.18 |
| `EX-5` | pas de copie si rien ne change, tampons partagés entre vues, tri sur la carte | le rendu lit l'état ; aucune copie, processeur compris (tampon partagé ou envoi des seules tranches changées) ; tri sur la carte seulement si demandé | §3.19, §3.28, §3.31 |
| `EX-6` | ordre global de la transparence ou transparence sans ordre | grille d'extinction, active par défaut ; WBOIT en repli ; raccord à la couche transparente de `024` | §3.30 |
| `EX-7` | contrat de collision unique | « distance et normale en ce point », quatre sources, retard nul partout, « inconnu » hors écran | §3.24 |
| `EX-8` | budget ms processeur et carte, actif, dégradation graduelle | budget de famille `effects_sim` (processeur) et `effects.gpu_budget_permille` (carte) ; quatre niveaux puis sommeil | §3.46, §3.47 |
| `EX-9` | hors champ ou immobile presque gratuit ; figé : rien | visibilité testée par la carte à chaque image ; aucun lancement sans travail ; fait de vue | §3.49 |
| `EX-10` | visibilité à jour, vérification courte, ne pas démarrer ce qui sera coupé, profil par défaut | test sur la carte à chaque image ; naissance « déclarée » sans état si coupée ; profil `default` actif | §3.48, §3.49 |
| `EX-11` | zéro allocation, tableaux dimensionnés par règle | capacité calculée ; réserve au chargement ; essais d'allocation | §3.14 |
| `EX-12` | déterminisme complet | ordre stable par défaut, Philox, pas fixe, sons triés | §3.21 |
| `EX-13` | retours GPU → jeu : capacité, retard, ordre, pertes | anneau par effet, ordre par indice de naissance, pertes comptées et dites | §3.23 |
| `EX-14` | événements typés, ordonnés, bornés, aussi sur la carte | listes d'événements de 16 octets, compaction stable, capacité déclarée | §3.22 |
| `EX-15` | cache compressé, interpolation, rebasage, tolérance à la qualité | format à nous : briques, plage par brique, delta temporel, zstd de `017` ; interpolation ; ancre | §3.44 |
| `EX-16` | forme fermée sans état, même modèle d'auteur | mode sans état du même langage, choisi par le compilateur | §3.11 |
| `EX-17` | lumières de particules reliées à l'éclairage commun, plafond par défaut | lumières passagères écrites par la carte dans la table de `015` (`LightTable::reserve_gpu_written`), plafonds de DEC-354 (12 et 4, tenus seulement quand un effet lumineux vit, comptés dans le seuil du mode exact), fusion ; éclairées par l'arbre (DEC-350) | §3.35 |
| `EX-18` | un seul moteur livré | aucun ancien moteur | §3.3 |
| `EX-19` | chaque action est une commande | `effects.*` (§9) | partie 019 |
| `EX-20` | chaque réglage a un défaut et se règle | table des réglages | partie 019 |
| `EX-21` | mémoire par particule mesurée | 28 octets d'état et 8 de listes ; 0 sans état ; banc | §3.13 |
| `EX-22` | gestionnaire jamais événements × particules | gestionnaire par événement, en lot indexé | §3.22 |
| `EX-23` | plafonds par plateforme dits et signalés | plafond lu sur l'appareil (taille de liaison, adressage), dit par `effects.status` et `effects.capacity_reached` | §3.14, §3.50 |
| `EX-24` | décalques, composants, lumières sans objet de scène | décalcomanies et lumières passagères dans les tables de `015` ; aucun composant par particule | §3.35, §3.36, §3.51 |
| `EX-25` | pas long rattrapé par sous-pas bornés, perte dite, même comportement | `frame.effects.max_steps_per_image` ; perte dite par `frame.status` ; sans état sans perte | §3.16 |
| `EX-26` | sons ordonnés par identifiant stable, plafond, pertes comptées | demandes triées par indice de naissance, plafond par image, pertes comptées | §3.23 |
| `EX-27` | calcul GPU dans le graphe avec ses dépendances | passes déclarées par crochets ; dépendances par usage ; aucun point fixe | §3.29 |
| `EX-28` | délai maximal, repli, signalement si PSO manque | aucun pipeline par effet ; les familles sont prêtes au chargement ; un module chaud absent retombe sur la famille générique | §3.10, §3.12 |

### 2.2 Les seize questions de la spec

| Question | Réponse | Section |
|----------|---------|---------|
| `Q-1` unité de parallélisme processeur | la **tranche de 64 particules** d'un émetteur ; vol de tâches entre workers (DEC-341) ; un émetteur de 10⁶ particules donne 15 625 tranches | §3.19 |
| `Q-2` critère de bascule processeur et carte | le répartiteur de `010` déplace un **groupe d'effets** quand le gain mesuré, moins le coût du transfert, dépasse `offload.hysteresis_ms` pendant `effects.offload.confirm_images` images ; un effet à plus de `effects.offload.cpu_max_particles` reste sur la carte ; DEC-173, DEC-174 | §3.20 |
| `Q-3` langage | tranchée (DEC-297 (1)) : un langage, deux cibles, même résultat | §3.7 à §3.10 |
| `Q-4` bornes sûres sans relecture | boîte analytique par module à la compilation ; sinon boîte mesurée et dilatée par la vitesse maximale × retard | §3.18 |
| `Q-5` nombre vivant | exact sur la carte ; lu une à trois images plus tard (retard mesuré) ; sert à la fin d'effet, aux comptes et au budget ; la culture se fait sur la carte, sans attendre | §3.18 |
| `Q-6` tri entre rendeurs et effets | aucun tri : la grille d'extinction compose tous les effets ensemble | §3.30 |
| `Q-7` collision et technique par plateforme | contrat « distance et normale » ; ordre : formes analytiques, champ de distance, carte du dessus, profondeur de la vue, rayons (DEC-341 en donne l'ordre pour la scène ; DEC-349 : le champ de distance vient de P10, la profondeur le remplace en attendant) | §3.24 |
| `Q-8` valeurs de départ du budget | 150 ‰ de la période sur la carte, 80 ‰ sur le processeur, à mesurer par `prep-budget-effets` | §3.46 |
| `Q-9` calcul dans le graphe ou points fixes ; latence du translucide | dans le graphe, placé par ses usages ; le translucide lit toujours l'image courante, sans retard | §3.29 |
| `Q-10` déterminisme | tranchée (DEC-201) ; ce design donne mieux : identique au bit près par défaut sur une machine | §3.21 |
| `Q-11` cache de simulation | format à nous, compressé, sans réseau, au moins 12 fois plus petit que le VDB brut (DEC-341) ; rôle : effets lourds cuits, film, séquenceur | §3.44 |
| `Q-12` plafond des lumières de particules | 12 lumières individuelles et 4 lumières de grappe par sortie, rayon de 10 m au plus ; comptées dans le seuil du mode exact de `015` (16 lumières, DEC-350) ; places tenues seulement quand un effet lumineux vit (DEC-354) | §3.35 |
| `Q-13` export web | dégradation automatique et rapport (DEC-341) | tête §8 « Export web » |
| `Q-14` ce que voit la personne en direct | aperçu, coût par émetteur et par famille, niveau, retard des comptes, vues de diagnostic | tête §9 « Dans l'éditeur » |
| `Q-15` réserve de composants | non : un effet est une entité et une réserve de mémoire calculée | §3.51 |
| `Q-16` mémoire par particule | 28 octets d'état, 8 de listes ; 0 sans état ; 44 en positions larges (DEC-341) | §3.13 |

### 2.3 Les décisions qui s'appliquent à la lettre

| Décision | Ce qu'elle impose ici | Où |
|----------|----------------------|----|
| DEC-142, DEC-148 | tous les chemins écrits ; aucune machine supposée ; plateformes à égalité | §3.4, §3.5 |
| DEC-162 | transparence sans ordre en chemin principal, WBOIT en repli ; FLIP-image en Rust pour les bancs | §3.30 ; partie 019 |
| DEC-173 | deux versions, répartiteur, jamais de relecture dans la même image | §3.20 |
| DEC-174 | physique d'effets sur la carte, sans retour, repli visible | §3.20, §3.24 |
| DEC-199 | brevets des effets lus par le conseil ; la conception les évite | partie 019 §10.3 |
| DEC-200 | fumée et feu en grille creuse, version processeur réduite, bloqué et visible sans matériel | §3.37 à §3.42 |
| DEC-201 | identique au bit près sur une machine ; tolérance bornée entre cartes ; chemin sans atomiques ordonnés | §3.21 |
| DEC-202 | éclairage par l'éclairage commun (la grille de DEC-202 est remplacée par l'arbre de DEC-350) ; modules plus graphe de valeurs ; MLS-MPM éteint ; quatre niveaux ; « FLIP-image » et « FLIP-fluide » | §3.8, §3.34, §3.43, §3.47 |
| DEC-297 | un langage compilé deux fois ; budget actif par défaut | §3.9, §3.46 |
| DEC-313 | état de l'art vérifié à chaque design et à chaque lot qui écrit un algorithme | tête §8 ; chaque lot (partie 019) |
| DEC-323 | Unreal à battre ; tout sourcé ; aucun doublon | §3.1, §3.2, §3.6 |
| DEC-332 | jamais une technique brevetée ; une autre voie, dite par brevet | partie 019 §10.3 |
| DEC-334 | météo dans le ciel de P3 ; les particules la lisent | §3.25, §3.27 |
| DEC-341 | dix réponses sur les particules | §3.10, §3.13, §3.18, §3.19, §3.24, §3.30, §3.35, §3.38, §3.44 ; export |
| DEC-346, DEC-350 | `015` : aucune grille de lumières ; l'arbre de lumières est le seul chemin, mode exact sans tri sous 16 lumières | §3.34, §3.35 |
| DEC-348 | cinq niveaux de rendu dans toutes les specs ; éclairs dès P3 aux niveaux hauts | partie 019 (réglages) ; §3.27 |
| DEC-349 | ordre stable par défaut, rapide en jeu seulement s'il gagne au banc, stable pour le film ; champ de distance par P10, profondeur en attendant ; `t3dd_effects*` ; positions 16 bits, 32 bits au-delà de 2 mm ; décalques sur personnages dans `019` ; courbes à clés évaluées dans `t3dd_scene` | §3.8, §3.13, §3.17, §3.24, §3.36 ; §3.3 |
| DEC-354 | lumières d'effets comptées dans le seuil du mode exact de `015` ; 12 individuelles et 4 de grappe, tenues seulement quand un effet lumineux vit ; aucun passage à part | §3.35 |
| DEC-358 | un système à état sans classe est refusé en film | §3.21 bis |
| DEC-360 | le miroir Slang de Philox et les fonctions transcendantes déterministes : un lot neuf du socle, inscrit avant nos lots | §3.15 ; partie 019 (lots) |
| DEC-351 | un seul générateur, Philox du socle ; son miroir Slang appartient à la bibliothèque Slang du socle (R-TV-10 de `030`) | §3.15 ; partie 019 (lots) |

### 2.4 Les propositions de l'étude de Trillion3D (`007` §11)

Elles sont des propositions (T3D-2) ; ce design les pèse.

| Proposition | Réponse | Section |
|-------------|---------|---------|
| EX-1 rien sur le processeur par particule ; graine et horloge donnent l'effet | retenu | §3.15, §3.21 |
| EX-2 avance, saut, pause, ralenti sans survivant d'avant | retenu ; saut gratuit sans état | §3.16 |
| EX-3 traînée à sa vitesse terminale | retenu | §3.25 |
| EX-4 naissances le long du chemin ; saut sans vitesse prêtée | retenu | §3.15 |
| EX-5 précision loin de l'origine | retenu, 10⁷ m | §3.13 |
| EX-6 lots par ensemble de modules | dépassé : lots par famille pour tous les effets | §3.10 |
| EX-7 besoins de dessin ; un dessin deux fois lit ses mots | retenu ; nos rendeurs (§3.28) | §3.28 |
| EX-8 tri entre pools, ruban par naissance | dépassé : aucun tri ; ruban dans l'ordre stable | §3.28, §3.30 |
| EX-9 formes de naissance | retenu ; liste à nous | §3.8 |
| EX-10 forces ; vortex avant collision | retenu | §3.25 |
| EX-11 collision sur l'étendue dessinée, ciel jamais une surface | retenu | §3.24 |
| EX-12 trois réactions hors vue | retenu sous nos noms : `drain`, `release`, `freeze` | §3.48 |
| EX-13 part de débit par niveau, refus par nom | retenu ; dépassé par le budget | §3.47 |
| EX-14 module éteint par monde, émetteurs déclarés | retenu | §3.3 |
| EX-15 compte sans bloquer | retenu | §3.18 |
| EX-16 aspect stable caméra en marche | retenu par les vecteurs de mouvement | §3.33 |
| EX-17 champs à chaud ; refus par nom | retenu | §3.12 |
| EX-18 format exportable, commande qui dit les pertes | retenu | tête §8 |
| EX-19 tout pilotable | retenu | §9 |
| EX-20 difficultés devenues essais | retenu : table « Notions » de la tête | tête §8 |
| EX-21 tampon jamais détruit sous une image ouverte | porté par `010` | — |
| EX-22 banc de temps GPU | `bench/particules` | partie 019 |
| Q-1 émetteurs par pool ; enfants | une instance tient tous ses émetteurs ; enfants par événement | §3.14, §3.22 |
| Q-2 budget global | oui, en ms | §3.46 |
| Q-3 éclairage, ombres, lumière émise | oui | §3.34, §3.35 |
| Q-4 sources de collision, hors champ | §3.24 | §3.24 |
| Q-5 limite de pool, mémoire | §3.13, §3.14 | §3.13 |
| Q-6 pas de temps | horloge d'effet de `frame`, 60 Hz par défaut (`frame.effects.rate_hz`) | §3.16 |
| Q-7 vecteurs de mouvement | oui | §3.33 |
| Q-8 tri total ou transparence sans ordre | transparence sans ordre | §3.30 |
| Q-9 gravité 9,8 ou 9,81 | celle du monde physique (`027`) ; sans physique, 9,80665 m/s² (pesanteur normale, constante de la CGPM, 1901) | §3.25 |
| Q-10 courbes à 128 échantillons ou à clés | à clés, par l'évaluateur unique de `t3dd_scene` (DEC-349) | §3.8 |
| Q-12 sous-ensemble exportable | tête §8 | — |
| Q-13 offrir ce que l'éditeur web n'offre pas | oui : toutes les formes et courbes | §3.8 |
| Q-14 effets et physique | éclats lus, aucun retour (DEC-174) | §3.26 |
| Q-15 pause, chargement, ralenti | `frame.effects.follow_game_pause` ; l'horloge suit l'échelle du monde | §3.16 |
| Q-16 parts de débit différentes de 1 | remplacées par le budget et les niveaux | §3.47 |

## 3. Architecture

### 3.1 Ce qui existe déjà et que ce design réutilise

Règle de DEC-323 : ce qui existe se référence, ne se réécrit pas. Chaque ligne est reprise telle
quelle ; ce design n'en écrit aucune autre version.

| Ce qui existe | Où (fichier et section) | Ce que ce design en prend |
|---------------|-------------------------|---------------------------|
| Noms des modules `effects`, `effects_render`, `effects_tools` ; domaine de commandes `effects` ; jamais sur l'hôte `server` | `P1-…/001-socle-…/010-core-le-temps-du-film-et-de-la-video-l.md` point 3 ; `007-commandes-et-pilotage/009-…` | les trois modules ; deux sous-modules neufs demandés (R-PTC-6) |
| Le tirage à compteur Philox 4×32-10, `draw::block`, `draw::child_key` | `P1-…/001-socle-…/011-core-api-publique.md` (module `draw`) ; §3.16 point 2 de `core` | tout aléa d'une particule : clé = graine de l'effet, compteur = indice de naissance |
| Le miroir Slang de `t3dd_math::draw` et l'essai `gpu_draw_matches_cpu_draw` | bibliothèque Slang du socle, seul propriétaire (R-TV-10 de `030`, `030/029` §13.3 bis ; DEC-351) | tous les tirages de nos noyaux ; ce design ne l'écrit pas |
| Les conversions `to_half`, `from_half` | `crates/t3dd_math/src/half.rs` | stockage des vitesses et des tables en `f16` côté processeur |
| L'évaluateur unique des courbes à clés (`evaluate_curve`, `CurveView`) | `t3dd_scene`, écrit par un lot de `019` (DEC-349 ; `019/018` §4.10) | toutes les courbes d'un effet (§3.8) |
| L'horloge des effets `EffectClock`, `frame.effects.rate_hz` (60), `frame.effects.max_steps_per_image` (4), `frame.effects.follow_game_pause` | `P1-…/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.17 point 3 ; `010-reglages.md` | le pas de simulation, l'âge déduit, le temps abandonné dit |
| Le budget de la famille `effects_sim` (`frame.family.effects_sim.budget_permille`) et la déclaration d'une version carte (`gpu_variant`, `Determinism::Free`) | `frame` §3.17 point 3 ; `P1-…/005-ordonnanceur-de-taches/` §3.24 point 5 | le budget processeur ; le nœud à deux versions ; ce design en donne le défaut (`KeyDefault`) |
| Le composant `effects.instance` (type, graine `u64`, pas de naissance) ; l'événement de présentation daté à clé stable | `P1-…/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md` §3.22.5 | l'entité d'un effet ; la naissance rejouée sans doublon après un retour en arrière ; le registre des clés jouées est ici |
| Le registre des clés jouées sous l'option `rollback` (`frame.effects.max_per_step`, `frame.effects.ledger_capacity`) | `frame` `010-reglages.md` | dimensionne notre registre ; rien de neuf |
| L'ancre en deux flottants, la réduction relative à la caméra (`WorldAffine`, `camera_relative`) | `core` §3.16 point 1 | l'ancre d'une instance |
| Le registre des réglages, les familles réservées (`effects.*`, `effects.gpu_budget_permille`) | `P1-…/001-socle-…/169-reglages-le-multijoueur-par-defaut-reglage.md` ligne `effects.*` | tous nos réglages ; le budget de la carte garde ce nom |
| Le registre des commandes, les événements par abonnement | `P1-…/007-commandes-et-pilotage/` | toutes nos commandes |
| Les sections, `SectionHook`, `ViewResources`, `ViewFacts`, l'interrupteur de vue | `014-…/004-vues-et-niveaux-de-detail.md` §3.9 ; `007-api-publique.md` ; `005-…` §3.17 | toutes nos passes de vue ; notre fait `effects_version` |
| Le magasin des maillages (`MeshId`, format de paquet) | `014` §3.7 ; API | les maillages des particules |
| Les contributions, `PassSetBuilder`, historiques, `async_candidate`, `MeasuredPolicy`, importations à version | `012-graphe-de-rendu/005-api-publique.md` | nos passes, notre file asynchrone, nos tampons importés |
| Les recettes à axes `Constant`, la porte de chargement, `VariantTable` | `013-shaders-et-pipelines/005-api-publique.md` | nos familles, préparées au chargement |
| Le lot indirect `IndirectBatch`, le lancement indirect, les noyaux communs (somme préfixe, tri par base stable départagé par l'indice de naissance, compaction, remplissage) | `010-carte-graphique/009-gpu-lectures-…-ex.md` §3.15 ; `t3dd_gpu_kernels` (lot `noyaux-L1`) | compaction stable, tri sur demande, arguments ; aucun noyau commun réécrit |
| L'anneau de lecture (`ReadbackRing`) | `010` §3.13 | comptes, boîtes, retours vers le jeu |
| Les portées de temps de la carte et l'étalonnage | `010` §3.21 | le budget en millisecondes |
| Le répartiteur `offload`, les travaux de fond `GpuJob`, `offload.variant.set` | `010` §3.22 | la bascule processeur et carte ; les effets de fond |
| La mémoire de tuile et la capacité `tile_based` | `010` §3.16 | le chemin de mélange en tuile de la transparence |
| L'arbre de lumières, `sample_lights` de `shaders/lighting_sample.slang` (mode exact sous le seuil, descente au-dessus), la table des lumières versionnée, `LightTable::reserve_gpu_written`, `release_gpu_written`, `add_transient`, la table des décalcomanies (même forme) | `015` §3.23 à §3.30 (`015/020` lignes 104 à 113, 342, 344, 411 ; `015/021` lignes 179 à 185) | l'éclairage des particules ; nos lumières et décalcomanies passagères (R-PTC-3) |
| Le champ météo (`WeatherQueries` : `wind_at`, `ground_water_at`, `tile_at`), la carte du dessus, le volume de cases et son ancre `fog_effects_input`, la couche transparente et sa vitesse, les méthodes `transparency` (`TR/src/methods.rs`), la copie de la couleur de scène, l'ancre `screen_effects`, `shadow_visibility`, la lumière du ciel, l'événement `weather.lightning` | `024` §3.39 à §3.57, §3.69 bis, §4.3 (`024/016`) ; réponses `024/019` §13.2 bis | lus ; méthode `extinction_grid` et passes d'écran écrites par nos lots (R-PTC-2, accordée) |
| La liste des collisionneurs d'effets (`physics.effects_colliders`) et la liste d'éclats (`destruction.fracture`) | `027/016` §3.16, §3.17 ; `027/012` nœud 11 ; `027/010` ligne 227 | sources de collision (§3.24) ; éclats (§3.26) |
| Les sommets déformés des personnages et leurs UV, la borne cuite de la pose ; `DecalRequest`, `anim.decal.add` | `019/016` §3.35 (ligne 92), §3.35.7 | naissances sur maillage animé ; décalques d'impact sur personnages |
| `AudioPlay::play_batch` | `020/016` (ligne 49) | sons des effets, par lot, dans notre ordre |
| `terrain_height_at` et le champ de contact, en Slang | `030` (`R-TV-11`) | sol sous une particule, si un effet le demande |
| La réactivité tirée de la couche transparente ; le bit « mouvement inconnu » | `032` §3.5 (partie 008) | rien à écrire de plus que la couche et sa vitesse |
| Le chargement par blocs, la décompression zstd choisie par banc | `017` §3.13 (partie 010) | lecture des caches et des volumes |
| Le contrat par type d'asset, les poignées qui suivent le rechargement, l'import hors processus, la cuisson reproductible | `018` §3.29 (partie 013), tête de `018` | nos types d'asset (effet, planche, cache) ; l'import de volumes |
| Les mesures d'image (FLIP-image en Rust) | `P2-…/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (`mires-L2`) | juges des bancs |
| Les composants de l'interface (`t3dd_controls`), le panneau des propriétés | `009-editeur` ; `crates/t3dd_editor/src/panels.rs` | notre panneau ; aucun champ dessiné à la main |
| Les libellés inertes « Système de particules » et « Effet de particules » de l'éditeur | `crates/t3dd_editor/src/labels.rs` (`KindParticleSystem`, `PlaceParticles`), `shell.rs` (entrées grisées) | le lot de l'éditeur les rend actifs ; aucun libellé neuf pour ces deux entrées |

### 3.2 Qui possède quoi : les frontières avec les sujets voisins

Une ligne par chose ; une seule colonne « possédée par ». Aucun recouvrement.

| Chose | Possédée par | Ce que ce design en fait |
|-------|--------------|--------------------------|
| Langage d'effet, compilation, interprètes, format de l'asset d'effet | **ce design** (`t3dd_effects_lang`) | §3.7 à §3.12 |
| Instances, réserve des particules, naissance, simulation, compaction, événements, retours, budget, niveaux | **ce design** (`t3dd_effects`) | §3.13 à §3.27, §3.46 à §3.51 |
| Rendeurs de particules, distorsion des effets, éclairage par particule, lumières de particules (production) | **ce design** (`t3dd_effects_render`) | §3.28 à §3.36 |
| Méthode de transparence `extinction_grid` (code, réglages `transparency.extinction.*`) | **ce design** (lot `particules-transparence-extinction`, fichiers neufs dans `t3dd_transparency`) | §3.30 ; la liste des méthodes reste à `024` |
| Interface des méthodes de transparence, couche transparente, WBOIT, mémoire de tuile, verre trié | `024` (`t3dd_transparency`) | ce design y écrit ses fragments |
| Fumée et feu en grilles, rendu des volumes d'effets | **ce design** (`t3dd_effects_grid`) | §3.37 à §3.42 |
| Fluides d'effet | **ce design** (`t3dd_effects_fluid`) | §3.43 |
| Formats de cache de simulation et de volume ; lecture | **ce design** (`t3dd_effects_cache`) | §3.44 |
| Cuisson des planches, capture des caches, aperçu | **ce design** (`t3dd_effects_tools`) | §3.45 |
| Champ météo, vent, humidité, carte du dessus, pluie lointaine en couches | `024` (DEC-334) | lit (§3.25, §3.27) |
| Particules de pluie et de neige proches, éclaboussures, ruban de l'éclair | **ce design** (`024` §3.4 les lui laisse) | §3.27 |
| Volume de cases (brouillard) et son injection | `024` (`fog_volume`) | y dépose la densité des particules (R-PTC-2 (b)) |
| Arbre et table des lumières, `sample_lights`, décalcomanies | `015` | y ajoute des lumières et des décalcomanies passagères (R-PTC-3) |
| Visibilité des ombres, lumière du ciel, irradiance du brouillard | `024` | lit (§3.34) |
| Tramage de la visibilité, sections, interrupteur | `014` | ajoute ses passes et ses faits ; demande une source d'instances extérieures pour les maillages opaques (R-PTC-1) |
| Agrandisseur, historique | `032` | lit la couche transparente ; rien d'autre |
| Noyaux communs, lot indirect, anneau de lecture, temps, répartiteur | `010` | utilise ; demande une variante sans attente active (R-PTC-5) |
| Horloge des effets, budget de famille, composant d'instance, événement daté, Philox | P1 | utilise |
| Corps rigides, collisionneurs d'effets, liste d'éclats, gravité du monde | `027` (P5) | lit (§3.24, §3.26) |
| Décalques sur personnages en espace UV, sommets déformés | `019-animation` (DEC-349) | envoie `DecalRequest` ; lit les sommets déformés (R-PTC-9, accordée) |
| Sons joués, voix, plafond de voix | `020-audio` | appelle `AudioPlay::play_batch` avec des demandes triées (R-PTC-10, accordée) |
| Champ de distance de la scène | éclairage global de P10 (DEC-349) | source écrite, bloquée et dite jusque-là ; la profondeur le remplace |
| Cuisson, index, contrat par type, import | `018` | enregistre trois types (R-PTC-8) |
| Lecture par blocs, décompression | `017` | utilise |
| Effets d'écran : l'ancre `screen_effects` | `024` | ce design y déclare ses passes (§3.36 bis) |
| Effets d'écran : les passes | **ce design** (`t3dd_effects_render`) | §3.36 bis |
| Valeurs par niveau de rendu | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | une valeur par niveau pour chaque réglage concerné (partie 019) |
| Export vers le web | `t3dd_export_web` (P8) | notre lot ajoute la correspondance des effets en fichiers neufs |

### 3.3 Modules et crates (DEC-101)

Le brief nomme une crate `t3dd_particles`. Le socle réserve déjà les noms de modules `effects`,
`effects_render` et `effects_tools` (`core` §3.16 point 3) et le domaine `effects`. Ce design aligne
les crates sur ces noms (DEC-349). Une crate porte un module, comme `t3dd_render_graph`.

| Module (crate) | Couche | Rôle | Dans un projet neuf | Requiert | Pourquoi ce défaut |
|----------------|:---:|------|---------------------|----------|---------------------|
| — (`t3dd_effects_lang`) | 3 | modèle d'auteur, validation, compilation en tables, interprète de référence | bibliothèque, liée par `effects`, l'outil de cuisson et l'éditeur | `t3dd_math`, `t3dd_reflect` | sans module : une bibliothèque pure, aucun coût |
| `effects` (`t3dd_effects`) | 4 | instances, simulation carte et processeur, événements, retours, collision, budget | pris, actif (hôtes `game`, `editor`) ; jamais `server` | `ecs`, `frame`, `gpu`, `shader`, `render_graph` | un jeu sans effet est rare ; coût nul sans instance |
| `effects_render` (`t3dd_effects_render`) | 4 | rendeurs, éclairage par particule, lumières, distorsion, vues de diagnostic | pris, actif | `effects`, `render` (`014`) ; lit `lighting`, `transparency`, `shadows`, `sky` s'ils sont pris | sans lui, aucun effet ne se dessine ; la simulation reste (serveur d'images hors ligne) |
| `effects_grid` (`t3dd_effects_grid`) | 4 | fumée et feu en grilles, rendu des volumes | pris ; actif aux niveaux moyen et au-dessus | `effects_render` | DEC-200 : dès P6 ; coût nul sans volume |
| `effects_fluid` (`t3dd_effects_fluid`) | 4 | fluides MLS-MPM et leur rendu en espace écran | **non pris** | `effects_render` | DEC-202 : éteint par défaut |
| — (`t3dd_effects_cache`) | 3 | formats de cache et de volume, lecteur | bibliothèque | `t3dd_asset`, `t3dd_streaming` | sans cache, aucun coût |
| `effects_tools` (`t3dd_effects_tools`) | 5 | aperçu, cuisson des planches, capture des caches, importeur de volumes | pris dans l'hôte `editor` seulement | `effects_render`, `t3dd_cook` | jamais dans un jeu livré |

**Ce que devient une scène qui nomme un module absent.** Elle se charge. Ses composants
`effects.instance` sont gardés tels quels et dits « sans module » par `scene.status` (règle de
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). Sans `effects_render`, les instances simulent si un consommateur le demande (cache,
retours), sinon rien. Sans `effects_grid`, un module de grille dans un effet est remplacé par sa planche
de repli si l'effet en déclare une ; sinon le module est sauté et dit (`effects.module_absent`).

**Pris mais éteint pendant le jeu** : aucun système ordonnancé, aucune mémoire de carte, aucune passe
(`absent_module_costs_nothing`, `effects_off_holds_no_gpu_memory`). Les émetteurs restent
« déclarés » ; au rallumage, chacun repart de son début (proposition EX-14 de Trillion3D).

**Pourquoi sept crates.** La couche 3 garde ce qui n'a pas besoin du monde (langage, formats) : l'outil
de cuisson les lie sans tirer l'ECS. La grille et les fluides sont des sous-modules qu'un projet laisse
hors du jeu livré. Deux lots ne touchent jamais le même fichier (§14).

### 3.3 bis Les modules par hôte

| Hôte (`core`) | `effects` | `effects_render` | `effects_grid` | `effects_fluid` | `effects_tools` |
|---------------|:---:|:---:|:---:|:---:|:---:|
| `game` (jeu livré) | oui | oui | oui | si le projet le prend | jamais |
| `editor` | oui | oui | oui | si le projet le prend | oui |
| `server` (serveur dédié) | jamais (T-EFX-27) | jamais | jamais | jamais | jamais |
| outil de cuisson (`018`) | bibliothèque `t3dd_effects_lang` et `t3dd_effects_cache` seulement | — | — | — | — |
| rendu hors ligne d'un film | oui | oui | oui | si le projet le prend | non |

Essai de build `server_build_has_no_effects` : le binaire du serveur dédié ne contient aucun symbole des
crates `t3dd_effects*`.

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé. Tout se lit au démarrage : capacités de la carte (`010` §3.6), largeur d'onde,
mémoire de la carte et son genre (unifiée ou séparée), nombre de cœurs donnés à l'image, cadence de
l'écran, temps de la carte mesuré. Les valeurs ci-dessous sont ce que la règle donne, pas des seuils.

| Machine | Ce que la règle donne |
|---------|-----------------------|
| un ou deux cœurs, carte intégrée modeste, mémoire partagée | réserve des particules = 2 % de la mémoire déclarée à la carte, au plus 64 Mio : environ 1,8 million de particules à 36 octets ; simulation sur la carte ; tranches processeur pour les petits effets seulement ; grille processeur dense de 32³ ; niveau 1 (demi-débit) par défaut pour les effets de fond |
| mobile à mémoire de tuile | même règle ; mélange de la transparence en tuile (WBOIT en tuile, capacité lue) ; demi-résolution des nappes choisie par l'aire ; fluides non pris |
| carte de bureau moyenne | réserve 256 Mio : environ 7,4 millions de particules ; grilles emboîtées 3 × 64×64×32 ; briques creuses pour les grands panaches |
| grosse carte, écran à 240 Hz | réserve 1 Gio : environ 29 millions de particules ; grilles 3 × 128×128×64 ; la simulation reste à 60 Hz et l'image extrapole par la vitesse, donc le coût de simulation ne monte pas avec la cadence de l'écran |
| plusieurs cartes | une réserve et une simulation par carte qui rend une vue ; une instance vit sur la carte de sa sortie ; aucune copie entre cartes |
| beaucoup de cœurs | les tranches se partagent sur tous les workers de l'image ; un seul gros émetteur processeur monte avec les cœurs (C-4 sur la famille) |

**Largeur d'onde.** Les noyaux de famille lisent `subgroup_size` (`010`) et choisissent leur variante
parmi 16, 32, 64 au chargement (axe `Constant`). Aucune largeur supposée.

**Taille d'un tampon.** Le plafond de particules d'une réserve se lit : plus petite des tailles de
liaison et d'adressage de l'appareil, divisée par 28 octets, arrondie à 64 (EX-23). Une réserve plus
grande que la liaison se découpe en plusieurs tampons ; une instance ne chevauche jamais deux tampons.

### 3.5 Table des chemins (DEC-142, DEC-148, T-EFX-28)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Web (WebGPU, à l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------------------------|-----------------|------|
| calcul et lancement indirect | oui | oui | oui | non lu | oui (`dispatchWorkgroupsIndirect`) | simulation processeur à budget réduit, dite | à mesurer ici (macOS) ; autres conçus |
| dessin indirect à compte | exécution indirecte à compte | dessin indirect à compte, ou chaîne de `010` | tampon indirect encodé par noyau | non lu | dessin indirect simple, un par lot, sans compte | lot indirect de niveau 1 de `010` | à mesurer ici |
| atomiques entiers 32 bits (ajout, min, max) sur tampon | oui | oui | oui | non lu | oui | requis (aucun chemin sans) | requis |
| demi-flottants en tampon et en calcul | oui | selon l'appareil | oui | non lu | option `shader-f16`, lue | état en 32 bits (disposition `Wide`), dit | à mesurer ici |
| sous-groupes (somme, min, max dans la vague) | oui | selon l'appareil | oui | non lu | option `subgroups`, lue | réductions en mémoire de groupe | conçu |
| file de calcul asynchrone | oui | file de calcul si présente | file à part, mesurée | non lu | non (une file) | file principale | `MeasuredPolicy` de `012` |
| file de fond à basse priorité | priorités de file | priorités si présentes | lue | non lu | non | tranches bornées dans la file de calcul (`010` §3.22) | conçu |
| texture 3D en écriture (grilles) | oui | oui | oui | non lu | oui (formats de stockage permis seulement) | grille en tampon, lue à la main | conçu |
| mémoire de tuile (mélange de la transparence) | non | selon l'appareil | oui | non lu | non | mélange ordinaire | à mesurer ici |
| rayons en ligne dans un calcul (collision) | DXR 1.1 | requête de rayon | requête d'intersection de Metal (famille à vérifier) | non lu | non | profondeur à l'écran | conçu, bloqué sans structure de scène (P10) |
| horodatage par passe | oui | oui | oui | non lu | option `timestamp-query`, lue | budget en nombre de particules seulement, dit | à mesurer ici |
| mémoire unifiée lue | fait `gpu.unified_memory` | idem | idem | non lu | jamais exposée : copie | copie par tranche pour le processeur | à mesurer ici |
| grilles : briques en table logicielle | oui | oui | oui | non lu | perdue à l'export (planche) | grilles emboîtées seules | conçu |
| fluides MLS-MPM : ajout atomique entier | oui | oui | oui | non lu | perdue à l'export | sous-module refusé, dit | conçu |

La colonne « Web » dit ce que la cible de l'export (Trillion3D, WebGPU) porte ; ce qu'elle ne porte pas
est réduit ou perdu à l'export seulement (T3D-3, tête §8 « Export web »), jamais dans le moteur natif.

« PlayStation : non lu » veut dire : le kit n'est pas accessible ; le chemin est écrit sur les mêmes
capacités et reste bloqué et visible tant qu'aucune lecture ne le confirme (DEC-142). Chaque ligne a son
état lisible par `effects.status` (essai `every_path_has_a_state`).

### 3.6 Face à Unreal : chaque choix, son gain, son banc

| Sujet | Unreal fait (spec `001`) | Nous faisons | Gain attendu | Banc |
|-------|--------------------------|--------------|--------------|------|
| Langage | un traducteur, deux exécuteurs qui divergent, un programme par émetteur (PTC-F9, PTC-F10) | un jeu d'instructions en données, des noyaux par famille, deux interprètes égaux | pipelines d'effets (simulation et rendu) ≤ 48 pour tout le projet ; zéro compilation en jeu | `prep-effets-pipelines` |
| Mémoire | 2 à 3 tampons, champs de 4 octets, mouvement stocké, copie de rendu (PTC-F16) | 28 + 8 octets, un tampon, mouvement déduit, aucune copie | 3,5 à 5,3 fois moins par particule (128 à 192 contre 36 : calcul) | `prep-particules-memoire` |
| Capacité | estimation apprise, réallocations (PTC-F5) | borne calculée, réserve au chargement | aucun pic au démarrage d'un effet | `capacity_is_known_before_first_step` ; C-6 |
| Ordre | survivantes au hasard (un ajout atomique par groupe) | compaction stable par somme préfixe | film identique au bit près ; rubans sans tri | `prep-compactage-stable` |
| Comptes et bornes | majorant, une relecture en vol ; bornes GPU à deviner (PTC-F3, CL-1) | comptes et boîtes exacts par la carte, majorant analytique | culture juste ; fin d'effet exacte | `count_lag_is_bounded_and_shown` |
| Parallélisme processeur | lots de 4 instances, un émetteur sur un cœur (PTC-F1) | tranches de 64 particules, vol de tâches | un gros émetteur monte avec les cœurs | `cpu_slices_scale` |
| Place dans l'image | trois points fixes (PTC-F4) | passes placées par leurs usages ; file asynchrone mesurée | recouvrement avec la géométrie | `bench/particules` |
| Transparence | tri par rendeur, éteint ; transparence voxélisée éteinte pour les particules, bureau seulement (`010` §22.2) | grille d'extinction à nous, active, toutes plateformes ; WBOIT en repli | image juste entre effets | `prep-oit-particules` ; **C-11** |
| Collision | quatre techniques, retards 0 ou 1 image ; profondeur annulée au-delà de 500 unités (PTC-F8, CL-7) | un contrat, quatre sources, retard nul ; « inconnu » hors écran | même comportement partout | `prep-collision-effets` |
| Événements | processeur seul ; gestionnaires événements × particules (PTC-F14) | listes sur la carte ; gestionnaire par événement | coût linéaire | `event_handler_cost_is_linear` |
| Retours et sons | 64 éléments, pertes silencieuses ; 10 sons jetés dans un ordre de fils (PTC-F13, CL-10) | capacité réglable, ordre par indice, pertes comptées | ordre stable, rien de perdu sans le dire | `feedback_overflow_is_counted` |
| Budget | éteint, processeur seul (PTC-F6) | actif, processeur et carte, quatre niveaux | temps d'image tenu (C-6) | `prep-budget-effets` |
| Mise à l'échelle | aucun type d'effet par défaut ; vérification à la naissance (EX-10) | profil par défaut actif ; visibilité testée par la carte à chaque image | coût nul hors champ | `default_profile_culls_hidden_effect` |
| Pas long | 0,125 s, temps perdu (PTC-F17) | sous-pas bornés, perte dite ; sans état sans perte | effet juste après une saccade | `long_image_catches_up_or_says` |
| Éclairage | volume de translucidité 2 × 64³ jusqu'à 5 000 unités (CL-17) | arbre de lumières de `015` (`sample_lights`), ambiance du volume du brouillard, auto-ombrage | aucune coupure ; fumée auto-ombrée | `prep-lumiere-particules-grille` ; **C-11** |
| Lumières de particules | une lumière simple par particule, sans plafond (CL-16) | lumières passagères plafonnées, fusion en grappes | coût borné | `prep-lumieres-effets` |
| Fumée | grilles denses, plafonds fixes ; fluides 3D classés « cinéma » (PTC-F18) | grilles emboîtées, briques creuses, combustion à 4 grandeurs | feu en jeu ; mémoire suivant la matière | `prep-fumee-clipmap-briques` |
| Cache | blocs bruts sans compression ; 5 000 Mo de volumes ; interpolation éteinte (§7) | format à nous, compressé, interpolé, saut direct | au moins 12 fois plus petit que le VDB brut (DEC-341) | `prep-cache-volume` |
| Décalques, composants | un objet de scène par particule (PTC-F15) | décalcomanies passagères dans la table de `015` ; aucun composant | coût par tuile, pas par particule | `particle_decals_draw_nothing` |
| Déterminisme | éteint ; ne couvre ni sons ni ordre GPU (CL-14) | complet par défaut | rejeu au bit près | `film_run_twice_same_bits` |
| PSO manquants | attente sans délai (CL-15) | aucun pipeline par effet ; repli sur la famille générique | aucun effet absent à la première apparition | `effect_never_waits_a_pipeline` |
| Sans état | troisième moteur, 8 groupes de naissance (PTC-F19, CL-19) | mode du même langage, groupes sans plafond fixe | un seul outil | `stateless_and_stateful_same_author_model` |
