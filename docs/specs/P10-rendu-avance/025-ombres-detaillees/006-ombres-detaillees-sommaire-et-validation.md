# Design — Ombres détaillées : pages d'ombre, rayons d'ombre, pénombre en étages et débruitage par le cadre commun

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 (décisions DEC-142, DEC-146, DEC-148, DEC-149, DEC-160, DEC-161, DEC-162, DEC-303, DEC-323, DEC-348, DEC-349, DEC-363) |
| **Specs d'entrée** | `001-etude-reference.md` (lecture de l'app de référence, version 5.8) ; études `002` à `004` (état de l'art du 2026-11-18) ; `005-etude-recherche-ombres-detaillees-mise-a-jour.md` (état de l'art et brevets du 2026-12-19) ; brief `../000-presentation-du-chantier/001-chantier-rendu-avance.md` |
| **Crates concernées** | existante et vide : `t3dd_virtual_shadows` ; touchées par ligne de déclaration ou fichier neuf accordé : `t3dd_shadows` (valeur `Rays` de l'échelle, lecture des pages et du masque de rayons, demandes R-OM-1 à R-OM-6), `t3dd_editor` (panneau) |
| **Designs dont celui-ci dépend** | validés : `P3/024-ombres-ciel-et-image` (visibilité unique, échelle, budget, compteurs), `P3/369-niveaux-de-rendu`, `P3/370-lumiere-indirecte`, `P3/032-image-temporelle-et-montee-en-resolution`, `P3/015-eclairage-et-matieres` (arbre de lumières, tirages), `P3/014-rendu-de-la-scene` (meshlets, journal des changements, profondeur), `P3/012-graphe-de-rendu`, `P3/013-shaders-et-pipelines` ; P2 : `010-carte-graphique` (`gpu`) ; P6 : `371-cheveux-et-poils`, `372-monde-ouvert` ; écrits en même temps, sans recouvrement : `P10/021-geometrie-a-detail-infini`, `P10/022-eclairage-global` |

Sources de ce design, lues le 2026-12-19 : l'étude d'Unreal `001` en entier ; les études `002` à
`005` en entier ; le brief de P10 ; les parties `010` (§3.9, §3.10 bis), `011` (§3.10 à §3.21),
`016` (§4.1) et `017` (§9.1, réglages des ombres) de `024` ; les parties `004` à `008` de `370` ; la
partie `006` de `369` ; la tête de `032` ; la tête et la partie `017` de `015` ; les parties `003`
et `010` de `P2/010` ; la partie `006` de `371`. Les sources internet sont dans l'étude `005` et
dans `003`, `004`. Rien ici ne vient du source de l'app de référence : les constats sur elle sont
ceux de `001`.

## Parties du document

| Partie | Contenu |
|---|---|
| [007-architecture-existant-et-frontieres.md](007-architecture-existant-et-frontieres.md) | 3.1 à 3.8 : ce que ce design ajoute à `024`, frontières avec les specs voisines, modules et crate, échelle complétée, ordre de l'image, compteurs, table des chemins, petite et grosse machine, vues multiples |
| [008-pages-d-ombre.md](008-pages-d-ombre.md) | 3.9 à 3.20 : espace virtuel, table à deux niveaux, réserve, couches, marquage temporel, priorité et biais par lumière, invalidation, rendu des pages en quatre chemins, hiérarchie de profondeur, soleil en niveaux emboîtés, lumières locales, grands mondes |
| [009-rayons-penombre-et-debruitage.md](009-rayons-penombre-et-debruitage.md) | 3.21 à 3.30 : barreau `rays`, segment « rayon » de la visibilité, pénombre en étages, masque de rayons, débruitage par le mode `shadows` de `022`, gel, ombre lointaine par champ de distance, milieux (brouillard, translucides, cheveux, eau), brevets |
| [010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande ; Réglages ; Constantes |
| [011-stack-tests-bancs-ecarts-questions-et-lots.md](011-stack-tests-bancs-ecarts-questions-et-lots.md) | 10. Stack et dépendances ; 12. Plan de tests et de mesures ; 13. Écarts, demandes, risques, questions ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Donner aux lumières qui comptent le plus une ombre **nette au texel près à toute
distance**, à coût presque nul quand rien ne bouge. Donner à toutes les autres lumières une ombre
**tracée** sous budget quand leur case d'atlas ne suffit pas (DEC-160). Rendre la pénombre
**physique** : nette au contact, large loin de l'occulteur. Tout se branche sur ce que `024` a
réservé : la place `pages` de l'échelle, la fonction de visibilité unique, le budget unique, les
compteurs de version (`024` §3.21). Rien n'est réécrit.

**Ce que ce design ajoute à `024`, en une phrase.** `024` donne à chaque lumière une ombre par
tranches, cases d'atlas et contact ; ce design ajoute trois barreaux et deux étages au-dessus :
les **pages** (barreau `pages`), le **rayon d'ombre** (barreau `rays`, neuf), l'**ombre lointaine
par champ de distance** (méthode de la tranche `far`) et la **pénombre en étages**. Ce design
n'écrit aucun débruiteur : il demande le mode `shadows` du débruiteur commun de `022` (§3.27).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| tranches du soleil, atlas des lumières locales, contact à l'écran, filtre fixe, ombres colorées, budget et descente rang par rang, table des ombres, fonction `shadow_visibility` | `P3/024` (§3.10 à §3.20) ; ce design les emploie |
| ombres figées des lumières fixes, ombre directe par capsules des personnages | `P3/370` (§3.20 bis, §3.23) |
| valeurs par niveau, groupe `shadows`, bascule de niveau | `P3/369` ; ce design donne ses valeurs |
| gigue, vitesse, coupures d'historique, image résolue | `P3/032` |
| arbre de lumières, tirages par pixel, éclairage analytique des lumières à surface | `P3/015` |
| structure d'accélération des rayons, champ de distance de la scène, cadre commun de débruitage | `P10/022` (DEC-349, DEC-303 (4)) ; ce design les lit |
| hiérarchie de grappes, rastérisation des petits triangles, niveaux de détail continus | `P10/021` ; ce design lui demande des vues d'ombre (§3.17) |
| auto-ombre et proxy d'ombre des cheveux | `P6/371` (§3.16, §3.17) ; le proxy se dessine aussi dans les pages |
| capacités de la carte (atomiques, éparse, vues multiples, rayons) | `P2/010` ; ce design lui demande une ligne (R-OM-7) |
| rendu de référence par tracé de chemins | sujet `trace-de-chemins` (plan, à écrire) ; le banc B-om-11 le lit dès qu'il existe |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais
un modèle (DEC-323). Ses cartes virtuelles sont la barre de la netteté. Leurs faiblesses sont
dites par sa propre documentation et par la lecture `001` §11.

| Ce que le système fait mieux | Constat de la spec | Mesure qui le montrera |
|------------------------------|--------------------|------------------------|
| **scène immobile : zéro passe d'ombre**, ni marquage, ni allocation, ni projection ; Unreal rejoue toute la gestion des pages et sa projection bruitée à chaque image | VSM-F1, VSM-F2, VSM-F11, §4.2 | B-om-1 « gel » : passes enregistrées = 0 ; essai `still_scene_records_no_page_pass` ; **C-5** |
| **gestion proportionnelle aux pages occupées** : une carte vide coûte environ 1,4 Kio de table (calcul, §6) au lieu d'environ 300 Kio balayés à chaque image | VSM-F1, §7 | B-om-4 : ms de gestion contre nombre de cartes à occupation égale |
| **toutes les plateformes** : pages rendues par un `min` atomique 32 bits, ou par la mémoire de tuile, ou par le tramage matériel ; Unreal exige les atomiques 64 bits (M2 et macOS 15 au moins) | CL-15, §12 | B-om-2, B-om-13 ; essai `pages_run_without_atomic64` |
| **jamais de manque d'ombre arbitraire** : priorité déterministe au débordement et biais par lumière décidé sur la carte dans l'image même, sans boucle par le processeur | VSM-F7, CL-1, CL-2 | B-om-4 (débordement forcé) ; essai `overflow_serves_by_priority` |
| **pénombre stable à l'arrêt** : bruit bleu fixe, accumulation puis arrêt du calcul ; Unreal relance ses rayons avec un bruit neuf à chaque image | VSM-F11, CL-16 | B-om-7 (FLIP sur le masque, part qui scintille) ; **C-11** |
| **mille lumières et plus, chacune avec une ombre** à coût plafonné : pages pour quelques héros, atlas, rayon tiré sous budget ; Unreal sature 4 Go de pages et réserve ses cartes virtuelles au soleil quand les lumières sont nombreuses | `003` §2.1 (source SIGGRAPH 2025) | B-om-6 « foule » (100 à 2 000 lumières) ; **C-10** |
| **lumières nombreuses sans rayons matériels** : le système de lumières nombreuses d'Unreal (MegaLights) exige les rayons matériels ; son soleil est pris en charge mais éteint par défaut, et sa qualité au loin dépend de la scène de rayons | documentation d'Unreal, `005` §2.7 | B-om-6 et `cmp-ombres` contre MegaLights allumé, soleil compris, à niveau égal |
| **mémoire** : une couche mobile seulement pour les pages qui contiennent un mobile ; Unreal tient deux couches pour toute page | §7 « Pool physique » | B-om-4 : octets par page servie (calcul : 1,25 couche au lieu de 2, à 25 % de pages mobiles) |

**Ce que le design apporte à C-10 et C-11 ensemble** (DEC-069). C-10 : la cible publiée est un
temps de carte des passes d'ombre **au plus égal à 50 %** de celui des cartes virtuelles d'Unreal,
caméra en mouvement, sur `bench/cmp-ombres`, à niveau et netteté égaux (texels par pixel) ; à
l'arrêt, zéro passe contre une gestion complète. Le même banc compare aussi au système de lumières
nombreuses d'Unreal (MegaLights), soleil compris, à niveau égal (§12.2). Ce chiffre est une **cible de design**, non mesurée
(DEC-162 : l'enveloppe est à valider par bancs). C-11 : l'écart du **masque de visibilité par
lumière** au rendu de référence (FLIP, T-RND-28) est publié par B-om-11. Un gain de temps avec une
ombre moins juste n'est pas un gain : les deux bancs se lisent ensemble.

## 2. Exigences reprises des specs

### `001-etude-reference.md`, §14

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 coût quasi nul à l'arrêt, processeur compris | §3.6 (compteurs) ; §3.13 (marquage temporel) ; §3.25 (gel de la pénombre) ; B-om-1 |
| EX-2 gestion proportionnelle aux pages occupées et changées | §3.10 (table à deux niveaux, listes de blocs occupés et de pages changées) |
| EX-3 aucune allocation dans le chemin chaud | §6 : réserves fixées au chargement, listes à capacité bornée, échec dit |
| EX-4 rendu piloté par la carte pour tous les casseurs, un seul chemin | §3.17 : un chemin de sélection, quatre façons d'écrire la profondeur |
| EX-5 priorité au débordement, déterministe | §3.15 |
| EX-6 régulation sans retour retardé, ou retard borné et stable | §3.15 : biais par lumière écrit par la carte pour l'image suivante ; le processeur ne lit qu'en différé, pour l'état |
| EX-7 invalidation fine par instance, par page, statique et mobile | §3.16 |
| EX-8 invalidation vérifiable | §3.16 : commande `shadows.pages.verify` ; essai `verify_finds_a_missed_invalidation` |
| EX-9 cache qui survit aux réglages non structurels ; changement structurel annoncé, à une frontière d'image | §3.11 : agrandissement de la réserve par recopie hors de l'image ; réglages marqués `r` |
| EX-10 lumière lointaine qui entend les objets proches dans un délai borné | §3.19 : pas de mode « lointain » sourd ; une lumière trop petite pour des pages descend vers l'atlas de `024`, qui entend la région sale |
| EX-11 projection réutilisable ou déterministe | §3.25 : bruit fixe, accumulation, gel |
| EX-12 tout pilotable | §9 |
| EX-13 défauts par palier lu au démarrage, limites détectées et dites (corrigée par DEC-148) | §3.7 (table des chemins) ; réglages par niveau (§9) |

| Question | Réponse |
|----------|---------|
| Q-1 granularité du cache ; « rien n'a changé » sans balayer | page, bloc de pages, lumière ; versions tenues par le processeur (§3.6) |
| Q-2 taille de page, nombre de niveaux | réglages ; défaut provisoire 128 texels, tranché par B-om-4 ; le nombre de niveaux se déduit de la taille virtuelle (§3.9) |
| Q-3 table dense ou creuse | à deux niveaux : répertoire par carte, blocs de feuilles alloués à la demande (§3.10) |
| Q-4 marquage temporel et découvertes | tuiles d'écran remarquées si leur profondeur change ou si la caméra passe un pas (§3.13) |
| Q-5 priorité et forme de l'échec | grossier d'abord, puis couverture × importance ; repli sur le niveau plus grossier présent, dit (§3.15) |
| Q-6 contrat statique et mobile | celui de `024` (§3.14, `shadows.cache.still_after_images`) ; mode déclaré par casseur (R-OM-3) |
| Q-7 géométrie classique pilotée par la carte, pages grossières | même sélection par la carte ; seuil de taille à l'écran par niveau (§3.17) |
| Q-8 rayons par pixel ou filtre ; budget à l'arrêt | étages (§3.23) ; à l'arrêt, zéro rayon après accumulation (§3.25) |
| Q-9 vues multiples sans doubler le cache | réserve unique par appareil ; niveaux du soleil partagés selon la règle de `024` §3.20 (§3.8) |
| Q-10 coexistence avec l'éclairage stochastique | barreau `rays` : un rayon par tirage de `015` (§3.21) |
| Q-11 sans atomiques 64 bits ni géométrie virtualisée | chemin 32 bits de base, trois autres chemins ; sans `021`, les meshlets de `014` (§3.17) |
| Q-12 surface de commande | §9 |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Réponse |
|---------|---------|
| brief P10 : pages, marquage, cache des pages inchangées, filtrage ; dire ce qui est gardé et remplacé de P3 | §3.1, §3.2 |
| DEC-160 : toute lumière a une ombre ; atlas puis rayon tiré sous budget ; contact en repli ; pages pour le soleil et un nombre borné de lumières | §3.4 (échelle complétée), §3.21 |
| DEC-161 : conseil en brevets avant le design | étude `005` §3 ; chaque voie dite (§3.30) ; **la porte du code des lots L4, L9 et L10 reste fermée jusqu'à l'avis écrit du conseil** (§13.1, §14). Les autres lots n'en dépendent pas |
| DEC-162 : 32 bits de base, éparse en option, débruitage sans réservoir, soleil quantifié, compteur réservé | §3.17, §3.27 (mode `shadows` de `022`, qui remplit DEC-162 et DEC-303 (4) ensemble), §3.18 ; compteur : `024` |
| DEC-149 : aucun réservoir | §3.21 : un tirage indépendant par image, aucun choix gardé |
| DEC-303 (4) : débruitage à cadre commun | §3.27 : aucun débruiteur ici ; le mode `shadows` de `t3dd_denoise` (`022`) débruite ; ce design donne ses entrées, ses valeurs par niveau et ses règles de brevets (R-OM-9) |
| DEC-349 : champ de distance construit par `022` | §3.28 : l'ombre lointaine le lit |
| DEC-142, DEC-148 : tous les chemins écrits, rien supposé | §3.7 |
| `024` §3.21 : place `pages`, `handoff_distance_m`, visibilité, budget, compteur | §3.2, §3.4, §3.6 |
| `024` §3.11 : bascule par lumière et par distance, fondu | §3.4 : les barreaux neufs suivent la même règle |
| `371` R-CHV-3 : le proxy d'ombre des cheveux se dessine dans les pages | §3.29 |
| `370` R-LI-7 : visibilité sans pixel | §3.22 : pages et rayon répondent sans pixel ; le masque de rayons, seulement avec pixel |

## 3. Architecture

### 3.1 à 3.8 Frontières, modules, échelle, ordre, compteurs, chemins, machines, vues
[007-architecture-existant-et-frontieres.md](007-architecture-existant-et-frontieres.md)

### 3.9 à 3.20 Les pages d'ombre
[008-pages-d-ombre.md](008-pages-d-ombre.md)

### 3.21 à 3.30 Rayons, pénombre, débruiteur, ombre lointaine, milieux, brevets
[009-rayons-penombre-et-debruitage.md](009-rayons-penombre-et-debruitage.md)

## 4. API publique
[010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md)

## 5. Modèle d'exécution
[010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md)

## 6. Mémoire
[010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | les composants (`PagedShadow`, `ShadowCasterMode` de `024`) sont des données de l'ECS ; les cartes, pages et masques sont des réserves de la carte adressées par `LightId` et par indices ; aucun pointeur partagé | revue ; essai `no_shared_pointer_in_page_state` |
| D2 | oui | la préparation par lumière (matrices, niveaux, versions) se fait par les workers de la piste, par blocs de lumières ; aucune boucle sur les objets | essai `page_setup_runs_on_workers` |
| D3 | oui | la décision de l'image N lit les faits de N−1 ; les comptes de pages reviennent par l'anneau de lecture sans attente ; le biais par lumière est décidé sur la carte | `no_readback_wait_in_pages` (attentes : zéro) |
| D4 | oui | réserve de pages, blocs de feuilles, listes de requêtes et masques dimensionnés au chargement ; aucune allocation dans l'image ; dépassement = échec dit | test d'allocation `page_frame_allocates_nothing` |
| D5 | non | sans objet : réflexion seulement pour les composants et réglages, par les macros du socle | — |
| D6 | oui | variantes `Constant` seulement (chemin de rendu, format, étage de pénombre) préparées au chargement ; changer de barreau ne compile rien (`024` §3.11) | **C-3** ; `rung_change_compiles_nothing` |
| D7 | oui | sélection des casseurs, marquage, allocation, rendu et débruitage lancés par la carte ; aucun parcours processeur lumière × objet | B-om-6 (temps processeur constant de 1 à 2 000 lumières) |
| D8 | oui | toutes les ressources par image sont déclarées au graphe de `012` ; la réserve et les historiques sont des ressources gardées ; barrières et file décidées par le graphe | revue ; validation de `012` |
| D9 | non | sans objet : aucun script | — |
| D10 | oui | un changement de réglage `r` se reconstruit hors de l'image, sans perdre le cache (§3.11) ; aucun précalcul d'ombre ici | essai `pool_resize_keeps_pages` |
| D11 | non | sans objet : aucun processus séparé ; la commande de vérification est une lecture | — |
| D12 | oui | matrices des niveaux construites en `f64` puis ramenées à la caméra ; adresses des pages en entiers 64 bits côté processeur ; défilement entier des niveaux (§3.20) | B-om-9 (dérive à 0, 10, 100, 1 000 km) ; `far_from_origin_page_edges_do_not_drift` |
| D13 | oui | aucune lecture attendue ; un changement de niveau de détail (`021`, P4) invalide sous budget, jamais en bloquant (§3.16) | `lod_change_invalidates_without_wait` |
| D14 | oui | une crate, modules derrière des fonctions de compilation ; aucun générique public | carte des crates ; **C-1** |
| D15 | oui | pages redessinées par image plafonnées (`shadows.pages.redraw_pages_max`) et comptées dans le budget de temps de `024` ; rotation du soleil étalée sur des images | B-om-10 (ms au 1 % le plus lent) |
| D16 | oui | **défaut central** : compteurs de version ; aucune passe de pages, de rayons ni de débruitage quand rien ne change ; marquage limité aux tuiles changées | B-om-1 ; `still_scene_records_no_page_pass` ; **C-5** |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `VSM-F1` gestion indépendante de l'occupation (haute) | table à deux niveaux ; passes lancées sur la liste des blocs occupés et la liste des pages changées (§3.10) | B-om-4 |
| `VSM-F2` marquage refait à chaque image (haute) | marquage temporel par tuiles d'écran changées (§3.13) | B-om-1 ; `unchanged_tiles_are_not_marked` |
| `VSM-F3` couche mobile du soleil périmée en permanence (moyenne) | masque de récepteurs versionné ; il ne périme rien (§3.16) | `receiver_mask_does_not_dirty_still_pages` |
| `VSM-F4` machinerie d'invalidation active à chaque image (moyenne) | invalidation lue dans le journal des changements de `014` ; aucun état par instance balayé (§3.16) | B-om-1 (instances immobiles : zéro travail) |
| `VSM-F5` chemin classique piloté par le processeur (haute) | une sélection par la carte pour toute géométrie (§3.17) | B-om-6 |
| `VSM-F6` tampons au pire cas (moyenne) | capacités tirées de la réserve et des réglages ; aucun produit instances × vues × niveaux (§6) | `page_buffers_sized_by_pool` |
| `VSM-F7` débordement sans priorité (haute) | priorité déterministe (§3.15) | `overflow_serves_by_priority` |
| `VSM-F8` lumières lointaines sourdes (moyenne) | aucun mode sourd ; descente vers l'atlas, qui entend la région sale (§3.19) | `small_light_hears_nearby_motion` |
| `VSM-F9` perte du cache sur réglage (moyenne) | recopie de la réserve hors de l'image (§3.11) | `pool_resize_keeps_pages` |
| `VSM-F10` masque à 4 bits, 16 lumières par pixel (basse) | aucune passe de projection ; la visibilité se lit par la fonction de `024` ; le masque de rayons garde 8 bits par lumière (§3.24) | `penumbra_has_no_4bit_banding` |
| `VSM-F11` bruit changeant, recalcul à l'arrêt (moyenne) | bruit fixe, accumulation, gel (§3.25) | B-om-7 |
| `VSM-F12` régulation de temps absente (basse) | budget de temps unique de `024` ; les pages redessinées et les rayons y comptent (§3.15, §3.21) | B-om-6, B-om-10 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-7` ombres virtuelles, cache des pages inchangées (amendée : seuil 32 bits, pages bornées) | SHOULD | oui | §3.9 à §3.20 | conçu sans être mesuré |
| `T-RND-29` rien ne bouge, rien ne coûte | MUST | oui | compteurs de `024` étendus aux pages, rayons et débruiteur (§3.6) | à mesurer (B-om-1) |
| `T-RND-30` toute lumière a une ombre à coût plafonné | MUST | oui pour la partie P10 | barreau `rays` sous budget (§3.21) ; atlas et contact : `024` | à mesurer (B-om-6) |
| `T-RND-32` pages sans atomiques 64 bits | SHOULD | oui | chemin `compute_min32` de base ; matériel, éparse et mémoire de tuile en option (§3.17) | à mesurer (B-om-2, B-om-3, B-om-13) |
| `T-RND-33` gestion proportionnelle à l'occupation ; pages bornées | SHOULD | oui | §3.10 ; `shadows.pages.max_lights` | à mesurer (B-om-4) |
| `T-RND-34` soleil mobile quantifié, pages en roulement | SHOULD | oui pour les pages | pas de `024` ; niveaux rafraîchis en roulement (§3.18) | à mesurer (B-om-10) |
| `T-RND-35` visibilité en trois segments | SHOULD | oui, segment « rayon » | §3.22 ; écran et carte : `024` | à mesurer (B-om-7, B-om-11) |
| `T-RND-36` pénombre en étages, bruit fixe, gel | SHOULD | oui | §3.23 à §3.25 | rayons matériels : conçus sans être mesurés (pas d'unité sur la machine de mesure) |
| `T-RND-37` débruiteur d'ombre à nous, sans réservoir | SHOULD | oui, par le mode `shadows` de `022` | §3.26, §3.27 | à mesurer (B-om-12) |
| `T-RND-39` ombre lointaine | SHOULD | oui, partie champ de distance | §3.28 | à mesurer (B-om-5) |
| `T-RND-40` niveaux d'ombre par palier | SHOULD | oui | valeurs par niveau de chaque réglage (§9) | à mesurer |
| `T-RND-28` banc de calibration (FLIP, référence) | MUST | oui | B-om-11 compare le masque par lumière | à mesurer |
| `T-GPU-17` rayons | — | lu | structures de `022`, capacités de `P2/010` | conçu sans être mesuré |
| `T-NON-1` aucun réservoir | interdit | respecté | §3.21 | revue à chaque lot |

### État de l'art

Sources et dates : étude `005` (2026-12-19), `003` et `004` (2026-11-18).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| pages rendues par `min` atomique 32 bits | Stratus SVSM (lu le 2026-12-19) ; Blender EEVEE | pages sur toute carte sans atomique 64 bits ; M1 et mobiles compris | oui, chemin de base | B-om-2 |
| profondeur accumulée en mémoire de tuile, sans atomique | Blender, demande de fusion pour GPU Apple (non vérifié) | moins de trafic mémoire sur GPU à tuiles | oui, en option mesurée | B-om-13 |
| lecture en temps constant du niveau présent le plus fin | Blender (propagation entre niveaux) ; `001` INV-4 | repli sans boucle à la lecture | oui (§3.10) | `finest_present_level_in_one_read` |
| atlas à cache et rayon tiré pour la foule | HypeHype, SIGGRAPH 2025 ; éclairage stochastique de l'app de référence, SIGGRAPH 2025 | ombre pour toutes les lumières sans saturer la mémoire | oui (atlas : `024` ; rayon : §3.21) | B-om-6 |
| rapport d'ombre sur éclairage analytique | Heitz, Hill, McGuire, I3D 2018 | débruiter l'ombre seule garde les textures nettes | oui (§3.26) | B-om-7, B-om-12 |
| tuiles classées (sûr éclairé, sûr ombré, incertain) | AMD Hybrid Shadows (GPUOpen, MIT) | rayons seulement sur les pixels incertains | oui, classement par recherche d'occulteurs (§3.24) | B-om-7 |
| roulement des niveaux du soleil | attribué à Ubisoft, *AC Shadows* (`003` §2.1) ; **non vérifié** : la présentation SIGGRAPH 2025 trouvée traite des rayons de la lumière indirecte, et sa lecture a été refusée (`005` §4) | soleil mobile sans pic | oui, par inférence (§3.18) | B-om-10 |
| unité de rayons dédiée sur Apple famille 9 | Apple, 2023-10-30 | rayons d'ombre héros rapides sur M3 et plus | chemin `hardware` lu au démarrage | conçu sans être mesuré sur la machine de mesure (famille 8) |
| débruiteur d'ombre FidelityFX | AMD, MIT ; manuel en ligne « 1.3 », dernier dans le SDK 1.1.4 ; les effets du SDK 1 sont obsolètes depuis le SDK 2.0.0 | étalon de vitesse et d'erreur | étalon seulement | B-om-12 |
| FSR Ray Regeneration | AMD, 2025 ; débruiteur par apprentissage, signal « visibilité de la lumière dominante » ; Radeon RX 9000, D3D12 | étalon de qualité | étalon local seulement | B-om-12 |
| débruiteur du système (agrandisseur débruitant) | `022` §3.33 | étalon de qualité | étalon seulement | B-om-12 |
| opacity micromaps | DXR palier 1.2 ; Vulkan `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap` | feuillage tracé sans programme de test alpha sur la plupart des texels | oui, construites par `022` (§3.29) | B-om-15 |
| carte d'ombre profonde par importance | « Importance Deep Shadow Maps », citée CGF 2025, **non vérifié** | translucides et fumée | piste (§3.29) | B-om-16 |

### Notions tirées de Trillion3D

Le moteur web du mainteneur tient ses cartes virtuelles de l'app de référence (DEC-071) : ce design
n'en reprend ni l'architecture ni les noms. Notions retenues, citées par `003` et par `024` :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| image entière tenue quand rien ne bouge (« held ») | retenu et étendu : aucune passe de pages, de rayons ni de débruitage (§3.6) | B-om-1 |
| projection 1,2 à 1,5 ms, débruitage 2,0 ms par itération (mesures du web) | dépassé : aucune passe de projection ; débruitage seulement des pixels incertains des lumières à masque (§3.24) | B-om-7, B-om-12 |
| D-2 biais en mètres corrigés par le mainteneur | retenu : les biais de `024` s'appliquent aux pages ; une page convertit le biais en texels de son niveau | mire `shadow-acne-grazing` (de `024`) avec pages |
| D-3 coutures entre faces d'un cube | retenu : carte octaédrique par défaut pour les ponctuelles à pages, bordure recopiée (§3.19) | B-om-14 ; mire `point-light-seams` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| pages d'ombre | réduite | réserve en tampon d'entiers 32 bits, `min` atomique sur tampon (WebGPU n'a pas d'atomique sur image, `005` §2.5) ; réglages convertis vers les pages de Trillion3D (T3D-7) |
| barreau `rays` | perdue | aucun rayon matériel dans WebGPU ; la lumière prend son barreau suivant (`contact`), dit par la commande d'export |
| pénombre en étages | réduite | étages a et b gardés ; étage c perdu |
| débruitage de l'ombre | réduite | suit l'export du mode `shadows` de `022` |
| ombre lointaine par champ de distance | réduite | gardée si `022` exporte son champ ; sinon la tranche `far` de `024` |
| commandes et réglages `shadows.pages.*`, `shadows.rays.*`, `shadows.penumbra.*`, `shadows.far_field.*` | réduite | table de correspondance de l'export |

## 9. Surface de commande
[010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md)

### Réglages
[010-api-execution-memoire-commandes-et-reglages.md](010-api-execution-memoire-commandes-et-reglages.md)

### Dans l'éditeur

Décision : DEC-063. Le panneau « Qualité » existe (`crates/t3dd_editor/src/panels.rs`) ; `024` y place
sa section « Ombres ». Ce design y ajoute une sous-section « Ombres détaillées » et des lignes
d'inspecteur sur les lumières. Les composants d'interface sont ceux de l'éditeur (DEC-265). Tout est
livré par le lot `ombres-virtuelles-L12-editeur`.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| réserve de pages : occupation, pages servies, cachées, redessinées, débordées, chemin de rendu pris | sous-section « Ombres détaillées » du panneau « Qualité », lignes et petit graphe | `t3dd_editor` (`src/quality_shadow_pages.rs`) | L12 | `shadows.pages.status`, `settings.set shadows.pages.*` |
| rayons et pénombre : chemin pris, rayons par pixel, lumières à masque, pixels incertains, gel ; âge de l'historique lu chez `022` | même sous-section | idem | L12 | `shadows.rays.status` ; `gi.denoise.status` de `022` |
| par lumière : pages occupées, biais courant, raison, niveaux du soleil | lignes d'inspecteur de la lumière, à côté de celles de `024` | idem | L12 | `shadows.pages.light`, `settings.set` du composant `PagedShadow` |
| vérification d'une lumière ; bouton « vérifier le cache » et résultat | bouton et ligne | idem | L12 | `shadows.pages.verify` |
| vues de diagnostic (pages virtuelles, cache, pages sales, niveau lu, débordement, chemin de rendu, masque de rayons, pixels incertains ; l'historique du débruitage est une vue de `022`) | entrées de la section de diagnostic de `024` ; les modes vivent dans `t3dd_virtual_shadows` (`src/debug.rs`, lot L1) | idem | L12 | `shadows.debug.view` (modes ajoutés par R-OM-6) |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes du §9.

## 10. Stack et dépendances
[011-stack-tests-bancs-ecarts-questions-et-lots.md](011-stack-tests-bancs-ecarts-questions-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| atomiques 64 bits comme base (profondeur et identité du triangle) | forme d'Unreal ; un seul chemin | une page n'écrit que de la profondeur ; exclut M1, M2 sous iOS et beaucoup de mobiles (`003` §2.1) ; DEC-162 |
| table de pages dense par carte | lecture simple | environ 300 Kio par carte balayés à chaque image (VSM-F1) ; coût qui croît avec le nombre de lumières |
| deux couches complètes (statique, mobile) pour toute page | simple | double la mémoire ; une couche mobile ne sert qu'où un mobile est présent (§3.12) |
| biais global de résolution réglé par le processeur sur un retour retardé | une seule valeur | oscillations et retard (CL-2) ; proche de US 12,746,467 (facteur commun) ; biais par lumière sur la carte (§3.15) |
| passe de projection plein écran à 4 bits par lumière | une lecture par pixel ensuite | 16 lumières au plus, bandes (VSM-F10) ; `024` lit la visibilité par une fonction |
| mode « lumière lointaine » rendu une fois et sourd | économise des pages | ombres périmées (VSM-F8) ; l'atlas de `024` fait mieux pour une petite lumière |
| six cartes de cube par ponctuelle | habitude | six tables, six chaînes de niveaux ; coutures (D-3) ; l'octaèdre garde une table (§3.19) ; le cube reste mesuré (B-om-14) |
| pages pour toutes les lumières | netteté partout | la réserve sature (4 Go cités par l'app de référence, `003` §2.1) ; DEC-160 |
| débruiteur SIGMA | qualité publiée | licence NVIDIA hors liste blanche (`003` §2.6) |
| filtre de débruitage dimensionné par la pénombre projetée | meilleure netteté de bord | revendication 1 de US 10,740,954 ; règle demandée au mode `shadows` de `022` (R-OM-9) ; repris seulement si le conseil l'autorise (§13, Q-OM-2) |
| un débruiteur d'ombre propre à ce design | réglé pour l'ombre | DEC-303 (4) : un seul cadre, celui de `022` |
| rééchantillonnage par réservoirs pour la foule | moins de bruit | DEC-149 |
| champs de distance par maillage précalculés | ombre douce lointaine | précalcul lourd, mémoire ; le champ global de `022` existe (DEC-349) |
| feuillage retiré de la structure de rayons | rayons moins chers | DEC-264 : on ne retire rien à `022` ; un bit de masque par sorte de rayon et les opacity micromaps tracent le feuillage (§3.29) |

## 12. Plan de tests et de mesures
[011-stack-tests-bancs-ecarts-questions-et-lots.md](011-stack-tests-bancs-ecarts-questions-et-lots.md)

## 13. Écarts, risques, questions ouvertes
[011-stack-tests-bancs-ecarts-questions-et-lots.md](011-stack-tests-bancs-ecarts-questions-et-lots.md)

Questions au mainteneur : Q-OM-1 (rayons logiciels dans le champ de distance quand la carte n'a
pas de rayons), Q-OM-2 (forme du filtre du mode `shadows` de `022` tant que le conseil n'a pas lu
les brevets de NVIDIA ; posée une seule fois pour `022` et ce design), Q-OM-3 (niveau où les pages du soleil s'ouvrent par défaut). La recommandation vient en
premier (§13.4).

## 14. Découpage en lots
[011-stack-tests-bancs-ecarts-questions-et-lots.md](011-stack-tests-bancs-ecarts-questions-et-lots.md)

**Porte des brevets (DEC-161).** L'avis écrit du conseil en brevets ferme la porte du code de
trois lots : `ombres-virtuelles-L4-rendu` (brevet Tencent US 12,675,946), `ombres-virtuelles-L9-rayons`
et `ombres-virtuelles-L10-penombre` (brevets de NVIDIA). Aucun de ces lots ne démarre sans cet avis,
même après la validation de ce design. Les autres lots n'en dépendent pas.

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse
repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Les défauts « à mesurer » fixés
par les bancs s'écrivent dans la table des réglages (§9) par le lot qui les mesure.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal (cartes virtuelles, ombres tracées, MegaLights), D1–D16, l'état de l'art du web 2025-2026 et les brevets ; manques comblés : débruitage confié au seul cadre de 022 (mode shadows, noyau hors US 10,740,954), pixels éclairés de dos marqués, feuillage tracé par micro-cartes d'opacité, masques par sorte de rayon sans rien retirer à 022, comparaison à MegaLights, soleil tracé en option. Plusieurs sources restent « non vérifié » (quota de recherche épuisé) ; l'avis du conseil ferme le code de L4, L9 et L10.
