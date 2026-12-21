# Éclairage et matières — 2. Exigences reprises ; 3.1 à 3.6 Existant, frontières, modules, machines, chemins, face à Unreal
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Les exigences de la spec `001-etude-reference.md` (§14)

| Exigence | Ce qu'elle demande | Prise en compte |
|----------|--------------------|-----------------|
| EX-1 | dépendances entre étapes explicites, vérifiables ; une étape ajoutée ne change pas l'ordre des autres | §3.7 : passes déclarées dans les sections de `014` §3.9, ancres et usages ; essai `frame_order_is_the_same_for_every_option` |
| EX-2 | coût de l'éclairage direct borné par pixel et par case, pas par lumière | §3.25 : mode exact sous un seuil de lumières de la scène ; au-dessus, S descentes de l'arbre, en log₂ N chacune (§3.28) |
| EX-3 | ombre, fonction ou canal d'éclairage ne multiplient pas les passes | §3.25 (canaux : un masque dans la boucle) ; §3.29 (ombre : une lecture de la fonction de `024`) ; §3.32 (fonction : une lecture de l'atlas) |
| EX-4 | limites documentées, mesurables, dépassement signalé de façon répétée, dégradation définie | lumières : aucune capacité par case, l'arbre tient toute la table ; budget qui baisse les tirages, dit (§3.28) ; décalcomanies : repli sur la liste de la vue, événement à chaque point de service (§3.30) |
| EX-5 | scène et lumières immobiles : ni tri, ni empaquetage, ni envoi, ni grille refaite | §3.13, §3.23, §3.28 : arbre gardé tant que `light_version` ne bouge pas |
| EX-6 | aucune allocation par image dans l'éclairage et le shading | §6 ; `lighting_allocates_nothing_once_warm` |
| EX-7 | coût processeur du shading indépendant du nombre de matières visibles | §3.9 : lancements fixes par classe et programme, remplis par la carte, gardés |
| EX-8 | paramètre de matière en O(1), regroupé par image, sans attente | §3.18 |
| EX-9 | matière ou shader non prêt : jamais d'arrêt, repli défini et observable, aucune compilation en jeu | §3.20 ; DEC-293 (1) ; C-3 |
| EX-10 | aucun dessin processeur par décalcomanie | §3.30 |
| EX-11 | contrat de l'image des surfaces fixé en un endroit et testé ; pas de limite à 16 modèles | §3.11 (contrat unique) ; §3.8 (classes sur 8 bits, ouvertes) |
| EX-12 | mêmes données de lumières pour opaque, translucide, brouillard, stochastique ; un empaquetage par vue | §3.23, §3.28 ; §3.29 (`lighting_sample.slang` partagé avec `024`) |
| EX-13 | Metal d'abord ; une alternative à chaque fonction absente de Metal | §3.5 : aucune dépendance aux groupes pré-enregistrés, graphes de travail, test de bornes de profondeur, conversion de type de tampon |
| EX-14 | tout pilotable et lisible par commande | §9 de la tête ; C-8 |
| EX-15 | un seul jeu de formules, énergie toujours conservée, non réglable par projet | §3.15 |
| EX-16 | capacités fixes en réglages, dépassement dit ; atlas des motifs redessiné au seul changement | §3.31, §3.32 ; réglages (partie 022) |
| EX-17 | une lumière à surface n'élargit pas son empreinte ; rejet hors portée sans test de bornes de profondeur | §3.26 (LTC par la forme et ses volets) ; §3.28 (importance nulle hors de la portée) |

### 2.2 Les questions de la spec (§14)

| Question | Réponse | Section |
|----------|---------|---------|
| Q-1 tout l'opaque par le tampon de visibilité ? | **oui.** Aucun chemin classique à G-buffer tramé. Cheveux, eau et verre ont leurs passes chez leurs designs (personnages, `024`) ; ils lisent l'arbre et `lighting_sample.slang` d'ici | §3.7 |
| Q-2 contenu minimal de l'image des surfaces, extension sans casser | aucune image sur une tuile fusionnée ; sinon 16 octets par pixel, plus 16 octets dans une réserve par tuile pour les classes étendues ; un modèle neuf ajoute une classe (DEC-325 Q-2) | §3.10, §3.11 |
| Q-3 qui décide des ombres, du mode stochastique, du groupé | ombres : `024` (`LightShadow`, DEC-349) ; mode de lumière : par appareil, par le nombre de lumières locales de la table de la scène contre un seuil réglable par niveau (DEC-350) ; aucun choix par lumière ; aucun groupé par grille | §3.24, §3.25, §3.29 |
| Q-4 structure spatiale, résolution, dégradation | un arbre binaire parfait des lumières, construit sur la carte (§3.28) ; aucune grille de lumières (brevet AMD, §3.24) ; dégradation par le nombre de tirages, sous budget | §3.24, §3.28 |
| Q-5 que garder d'une image à l'autre | la table des lumières, l'arbre et leurs versions ; **rien sur le choix d'une lumière par pixel** | §3.23, §3.28 |
| Q-6 décalcomanies : où, sur quelle structure | dans leur grille, sur un seul niveau, pendant l'évaluation de la matière (DEC-325 Q-6) | §3.30 |
| Q-7 mise à jour des paramètres, sans état périmé | table GPU unique par identifiant, bits sales, un envoi par image (DEC-325 Q-7) ; aucun pointeur copié | §3.16, §3.18 |
| Q-8 coût par matière, par lumière, exposé aux outils | compteurs lisibles par commande et vues de débogage (DEC-325 Q-8) | §3.33 |
| Q-9 calcul asynchrone sur Metal, ordre sans sérialiser | passes candidates (`async_candidate`, `012`) ; la politique mesurée de `012` décide, jamais présumé | §3.7 |
| Q-10 ordre de frame sans variantes non testées | ordre fixé par les sections ; une option allume ou éteint une passe, elle ne la déplace pas | §3.7 |
| Q-11 un seul format pour tous, ou une variante pour GPU à tuiles | un seul contrat ; sur GPU à tuiles, l'image intermédiaire (le défaut) vit dans la mémoire de tuile quand la carte le permet (DEC-293 (3)) | §3.10, §3.11 |
| Q-12 le groupé par grille doit-il subsister ? | **non** : aucune grille de lumières (US 10,803,655, §3.24) ; aucune passe par lumière ; l'arbre est le chemin unique | §3.24 |

### 2.3 Les réponses du mainteneur, appliquées à la lettre

| Décision | Réponse | Où ce design l'applique |
|----------|---------|-------------------------|
| DEC-325 Q-2, révisée par DEC-331 | tampon de visibilité de 64 bits, triangle et objet ; une classe de matière par tuile ; s'accorde avec `014` | §3.8 ; l'accord avec `014` : §3.1 |
| DEC-325 Q-5 | liste, tri et grille gardés avec un numéro de version ; rien n'est refait si rien ne change | table, arbre, liste de vue et grille des décalcomanies versionnés (§3.13, §3.23, §3.28) |
| DEC-325 Q-6 | décalcomanies dans la grille, pendant le calcul de la matière ; aucun dessin | §3.30 (grille des décalcomanies seules) |
| DEC-325 Q-7 | une table GPU unique indexée par identifiant ; un seul envoi par image | §3.16, §3.18 |
| DEC-325 Q-8 | compteurs lisibles par commande, et vues de débogage | §3.33 |
| DEC-325, DEC-149 | aucun rééchantillonnage par réservoirs ; arbre et tirage par pixel | §3.27, §3.28 |
| DEC-332, DEC-346, DEC-350 (rendu) | image intermédiaire de 16 octets par défaut (`split`) ; fusion texture et lumière mesurée au banc, prise par clé si elle gagne | §3.10 |
| DEC-350 (éclairage) | arbre codé dès maintenant, seul chemin, sans liste ; mode exact sous 16 lumières ; conseil avant toute vente | §3.24, §3.28 |
| DEC-332 (brevets) | jamais une technique brevetée ; une autre voie, dite par brevet | partie 022, « Brevets et autres voies » |
| DEC-334 (textures) | BC7, BC5, BC4 sur PC et consoles ; ASTC sur Apple et mobiles ; RDO ; textures virtuelles ; aucune compression neuronale | §3.19 |
| DEC-334 (météo) | le champ météo du ciel est lu par le sol mouillé | §3.15 (vernis d'eau) ; propriété : `024` |
| DEC-293 (1) | chaque dessin a un repli toujours prêt | §3.20 |
| DEC-293 (3) | variante pour GPU à tuiles, étudiée et mesurée | §3.10 |
| DEC-293 (4) | groupé par grille optionnel ; grille gardée pour ses autres usages | groupé par grille absent (brevet, §3.24) ; grille gardée pour les décalcomanies (§3.30) |
| DEC-303 (2) | arbre de lumières, signal visible à la limite, budget de temps qui dégrade en douceur | §3.28 (chemin unique, budget sur le nombre de tirages) |
| DEC-303 (4) | débruitage à cadre commun | P10 (`022`) ; ici, `light_resolve` sans historique de choix, remplaçable par le cadre commun (§3.27) |
| DEC-146 (4) | débruiteur de MetalFX en option, jamais le seul chemin | §3.27 : aucun débruiteur d'un fabricant requis |

### 2.4 Les propositions de Trillion3D (étude `012` : EX-7 à EX-14 de l'étude Trillion3D, Q-11)

| Proposition | Réponse | Section |
|-------------|---------|---------|
| EX-7 de l'étude Trillion3D : seule une lumière déclarée éclaire ; vue sans éclairage | retenue | §3.25, §3.33 |
| EX-8 de l'étude Trillion3D : jeu de types et d'unités physiques | retenue, sans « sans unité » ; soleil à `024` (DEC-349) | §3.22 |
| EX-9 de l'étude Trillion3D : structure spatiale et classes de tuiles | classes de tuiles retenues sous notre forme ; structure des lumières : un arbre, pas une grille (§3.24) | §3.8, §3.28 |
| EX-10 de l'étude Trillion3D : GGX sans anneau, Fresnel sans `pow`, diffus conservatif, compensation | retenue | §3.15 |
| EX-11 de l'étude Trillion3D : ombre de surface, de transmission, de contact | interface lue chez `024` | §3.29 |
| EX-12 de l'étude Trillion3D : ombre de contact | `024` (EX-8 de sa spec) | §3.29 |
| EX-13 de l'étude Trillion3D : translucides par volume et boucle directe | `024` ; il appelle `sample_lights` d'ici | §3.29 |
| EX-14 de l'étude Trillion3D : brouillard de hauteur, volume de brouillard, atmosphère, valeurs réglables | `024` (DEC-334) ; ce design lui donne l'arbre et `sample_lights` pour les lumières locales du volume | §3.29 |
| Q-11 de l'étude Trillion3D : les lumières échantillonnées sont-elles dans P3 ou P10 ? | **P3** : la descente de l'arbre est le chemin de P3 au-delà du seuil (§3.24) ; P10 réutilise l'arbre pour ses rayons (DEC-149) | §3.24, §3.28 |

### 2.5 Ce que les autres designs attendent de ce design

| Demandeur | Ce qu'il attend | Réponse |
|-----------|-----------------|---------|
| `014` §13.6 | prendre la section `Lighting` quand le module est pris (la lumière simple n'est plus déclarée) | §3.7 |
| `014` §13.6 | remplir `AfterGeometry` (classement des matières) en lisant le tampon par `surface.slang` | §3.8, §3.9 |
| `014` §13.6, §3.13 | le tableau des paramètres de matière lu par la découpe (`rendu-decoupe`) | §3.16 : `material_alpha_test` dans `material.slang` |
| `014` §13.6 | la structure de la frame après la géométrie | §3.7 |
| `014` §13.6 | le chemin « G-buffer en tuile » mesuré par B2 | §3.10 |
| `014` §13.6 | la pré-exposition | lue dans l'état d'exposition de `024`, forme de `032` (§3.29) ; `014` ne la porte pas |
| `014` §13.6 | un taux d'ombrage en calcul | §3.12 |
| `014` §3.4 | la forme de `MaterialSetRef` | §3.17 |
| `014` §3.20 | changer le fait `render.working_color_space` seulement par une précision du texte de `014` | aucun changement : les matières travaillent en `LinearSrgb` (§3.19) |
| `032` §3.3, §3.5 | réactivité (4 bits) et animation de pixel (1 bit) par matière, recopiées par la passe `velocity` | §3.16 |
| `032` R-U5 | fait `animated_materials_present` ; bit 5 « mouvement inconnu » écrit par `material_classify` depuis le drapeau de la matière | accordée : §3.13, §3.8, §3.16 (mot 2) |
| `024` R-OCI-5 | la réponse au mouillé (vernis d'eau) lit `wetness_at(position, normale, matière) -> Wetness { mouillé, flaque, normale_ondes }` | §3.15 |
| `024` R-OCI-6 | quatre bits de la table des matières (sorte d'ombre, transmet en couleur, reçoit le voile) et la classe de transparence | §3.16, mot 2 |
| `024` R-OCI-7 | l'éclairage des opaques appelle `shadow_visibility` | §3.25, §3.29 |
| `024` R-OCI-8 | une lumière éphémère datée (l'éclair) | §3.23 (`add_transient`, durée et courbe) ; elle entre dans l'arbre |
| `032` §3.10 bis | la couleur résolue d'avant, lue par les « reflets d'écran (015) » | les reflets d'écran sont à `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (chantier de l'image complète), puis à `P10/022` ; précision demandée au texte de `032` (§13.6) |

### 2.6 Ce qu'Unreal fait bien (spec §13) : la barre à dépasser

| Ce qu'Unreal fait bien | Ce que ce design en fait | Où |
|------------------------|--------------------------|----|
| profondeur complète avant la passe de base ; tampon de visibilité pour la géométrie virtualisée | pour **toute** la géométrie, par `014` | §3.1 |
| ombrage par bacs de matières, en mode pixel ou quad | une classe par tuile, programmes par paquets de pixels ; les dérivées exactes de `014` rendent le mode quad inutile | §3.8, §3.9 |
| tri des lumières par clé compacte, fusion des lumières simples | aucun tri : un seul chemin ; les lumières d'effets entrent dans la même table | §3.23 |
| une grille partagée par tous les consommateurs, découpe par profondeur, liste chaînée | **un arbre** partagé par tous (opaque, translucide, brouillard, effets), sans liste ; aucune lumière perdue | §3.24, §3.28 |
| échantillonnage stochastique guidé par l'historique | **non** : guidage par l'historique proche de US 11,948,246 ; mode exact sous le seuil, descente de l'arbre sans historique au-delà | §3.24, §3.27 |
| ombres virtuelles lues par bits de masque, sans masque d'écran | la visibilité de `024` se lit par une fonction, une lecture par lumière | §3.29 |
| expressions de matière évaluées une fois par changement | paramètres en table : rien n'est évalué tant que rien ne change ; un programme évalue ses expressions par pixel, seulement s'il en a | §3.16, §3.20 |
| repli immédiat sur une matière ou un shader générique | repli toujours prêt pour chaque clé et chaque programme (DEC-293 (1)) | §3.20 |
| atlas de motifs dédupliqué par matière | dédupliqué aussi, et redessiné au seul changement | §3.32 |
| calcul asynchrone pour la grille | construction de l'arbre et listes de vue candidates, décidé par la mesure | §3.7 |
| classification de tuiles par complexité | classes ouvertes, déclarées par les modules | §3.8 |
| tampons dimensionnés sur la taille maximale (résolution dynamique) | idem, par l'étendue de capacité de `012` | §3.34 |
| débruitage à confiance de l'éclairage stochastique | `light_resolve`, puis l'historique de couleur de `032` | §3.27 |
| mémoire d'une image à l'autre de 24 octets par tuile | aucune mémoire de choix (DEC-149) | §3.27 |
| conservation d'énergie tabulée, lumières rectangulaires par LTC | tabulée aussi, **toujours** active ; LTC pour toutes les formes à surface | §3.15, §3.26 |
| outils de visualisation (complexité de lumière, grille, modèles) | vues de débogage (tirages, profondeur d'arbre, classes), toutes par commande | §3.33 |

### 2.7 Les comportements discutables à ne pas reproduire (spec §12)

| Comportement d'Unreal | Ici |
|-----------------------|-----|
| chemin « forward » complet en parallèle du différé | aucun : tout l'opaque par le tampon de visibilité |
| éclairage précalculé qui multiplie les variantes de la passe de base | hors cible en P3 ; aucune variante de plus |
| une seule lumière directionnelle « forward » choisie par priorité | toutes les directionnelles évaluées ; leur nombre et leurs valeurs viennent de `024` (DEC-349) |
| mise en page de G-buffer variable | un contrat unique (§3.11) |
| motifs de lumière rendues dans le masque d'écran | jamais de masque d'écran par lumière |
| réécriture complète des listes chaque image | table persistante, arbre gardé, aucune liste de lumières |
| pointeurs de constantes recopiés | indices dans une table |
| une commande de rendu par paramètre modifié | un mot et un bit, un envoi par image |
| seize modèles dans un champ de 16 bits | classes sur 8 bits, traits sur 32 |
| chemin groupé retiré mais encore compilé | aucun code mort (`AGENTS.md`) |

### 2.8 Les études verrouillées du brief (DEC-150) et leur place ici

| Étude | Ce qu'elle impose | Place |
|-------|-------------------|-------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | OpenPBR en import, modèle à nous, multi-diffusion, four blanc, identifiant 32 bits (T-RND-21) | §3.14 à §3.16, §3.21 |
| idem | grille de lumières unique sans réservoir, arbre au-delà d'un seuil (T-RND-4) | §3.24 à §3.28 : sans réservoir, arbre au-delà d'un seuil ; la grille de lumières n'est pas écrite (brevet, écart du §13.1) |
| idem | LTC, tables refaites par nous (T-RND-20) | §3.26 |
| idem | décalques sur un seul niveau de grille (T-RND-27) | §3.30 |
| idem | banc de calibration permanent, table « capacité, chemin, repli » (T-RND-28) | §3.5, §12 |
| idem | mouillé = vernis d'eau (T-RND-26, part de P3) | §3.15 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | listes déterministes puis un tirage par pixel ; aucun lot tiré par case (T-NON-2) | §3.24, §3.27, §3.28 : aucune liste (revendication 11 d'AMD), un tirage par pixel, aucun lot par case |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | grille de lumières lisible par les effets ; décalques sur un seul niveau (T-EFX-9, T-EFX-16, DEC-199) | `lighting_sample.slang` et l'arbre lisibles par les effets (§3.29) ; décalques sur un seul niveau (§3.30) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | chaque matériau déclare son ombre (T-RND-38) | §3.16, mot 2 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` | masques de réactivité et d'animation par matière (T-RND-43) ; scène immobile (T-RND-50) | §3.16, §3.13 |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | peu de commandes d'API, niveau 1 suffisant à l'export (T-WEB-14) | §3.9 ; export web (tête) |
| `etude-gpu-shaders.md` | fusion de passes sur GPU à tuiles mesurée (T-GPU-8), niveaux de pilotage (T-GPU-11, T-GPU-12) | §3.9, §3.10 |

### 2.9 Les actions et états pilotables de la spec (§16), et leur commande ici

| Action ou état d'Unreal (spec §16) | Ici |
|------------------------------------|-----|
| mode de pré-passe, nettoyage avant la passe de base, passe de base parallèle | sans objet : `014` (tampon de visibilité) |
| format de précision du G-buffer ; format et octets du modèle en couches | contrat unique ; chemin `material.surface.path` |
| taille de cellule, tranches, budget, liste chaînée, découpe, asynchrone, distance de la grille | `lighting.tile_px`, `lighting.exact.*`, `lighting.tree.*`, `lighting.budget_ms`, `lighting.decals.grid.*`, `lighting.policy.*` |
| visualiser la grille, la complexité, les modèles, les tampons | `lighting.debug.view` (tous les modes, aussi sans éditeur) |
| activer chaque type de lumière, motifs, profils, ombres | composant `LightSource` (`enabled`), sous-modules, `024` pour les ombres |
| éclairage stochastique : activer, échantillons, méthode d'ombre, résolution | `lighting.exact.max_lights`, `lighting.tree.*` (sans rayons) |
| réinitialiser l'historique de l'éclairage stochastique | sans objet : aucun historique de choix |
| volume d'éclairage des translucides, translucidité séparée, tri, OIT | `024` |
| décalcomanies et leurs seuils | `ProjectedDecal`, `lighting.decals.*`, `lighting.decal.*` |
| régler et lire un paramètre de matière d'une instance | `material.param.set`, `material.param.get`, `MaterialParams` |
| régler une collection de paramètres | `material.globals.*` |
| propriétés d'une lumière précise | `component.set` sur `LightSource` ; `lighting.light.get` |
| compteurs de lumières, durées par passe, bacs | `lighting.cost.read`, `material.cost.read`, `lighting.tree.stats`, `lighting.decals.grid.stats` |
| forcer la réévaluation d'une matière, vider les caches | sans objet : aucune évaluation gardée ; `material.tables.rebuild` pour les tables |
| allumer le modèle en couches, son format, ses closures | sans objet : un seul modèle, classes déclarées |
| qualité d'éclairage du modèle en couches, diffus rugueux, conservation d'énergie | sans objet : une formule, énergie toujours conservée (EX-15) |
| débruiteur de l'éclairage stochastique | `lighting.resolve.*` |
| capacité de l'atlas des motifs, taille des cases | `lighting.patterns.*` |
| atlas des profils et des textures de rectangles | `lighting.profiles.*` ; textures par la table sans emplacement |
| ombrage de la géométrie virtualisée (binning, taux, bundles) | `material.pixel_order`, `material.dispatch_encoding`, `lighting.shading_rate.*` |
| choisir l'ordre des passes ou brancher ses extensions (code seulement) | sections de `014` et crochets ; ordre lisible par `render.view.get` |

## 3. Architecture

### 3.1 Ce qui existe déjà et que ce design réutilise

Rien ici ne se redéfinit. Une ligne par chose réutilisée.

| Chose réutilisée | Où elle est écrite | Ce que ce design en fait |
|------------------|--------------------|--------------------------|
| Le tampon de visibilité : contrat de 64 bits (profondeur 32 bits, charge de 32 bits = indice du paquet visible et numéro du triangle), stocké en deux plans | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.14 | lu tel quel ; l'objet vient de la liste des paquets visibles (`014` §3.10), donc DEC-331 « triangle et objet » est tenu sans un bit de plus |
| La bibliothèque de reconstruction `R/shaders/surface.slang` : positions relatives à la caméra, barycentriques, dérivées exactes | `014` §3.14 | seule voie de reconstruction ; ce design ne l'écrit pas, il l'importe |
| Les sections d'une vue et `SectionHook` | `014` §3.9, §4 | ce design déclare ses passes dans `Scene`, `AfterGeometry` et `Lighting` par ses crochets |
| `ViewResources` (visibilité, profondeur, paquets visibles, instances visibles et placements à τ, vitesse, couleur de la vue, constantes) | `014` §3.9, §4 | entrées de toutes nos passes |
| La fiche fixe d'instance (`InstanceRecord`, champ « jeu de matières » de 32 bits) et l'emplacement de matière de 16 bits de l'en-tête de paquet | `014` §3.5, §3.7 (R1.1) | l'identifiant de matière d'un pixel = la table du jeu à cet emplacement (§3.17) |
| La lumière simple `shade_plain` et sa vue de diagnostic | `014` §3.16 | non déclarée quand le module `lighting` est pris ; repli quand une section échoue |
| Les faits du processeur et les interrupteurs de vue | `014` §3.17 | nos passes de vue prennent l'interrupteur de la vue ; nos faits s'y ajoutent (§3.13) |
| La passe `velocity` et son octet de masques | `014` §3.15 ; conventions de `032` §3.5 | `material_classify` écrit les bits 0 à 4 dans cet octet, après `velocity` (§3.8) ; format inchangé |
| L'interpolation à l'instant τ d'une vue | `014` §3.6, `R/shaders/placement.slang` | les lumières qui bougent s'interpolent par la même fonction, importée |
| L'enregistrement de placement (`TransformRecord`) et le consommateur des emplacements | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 ; `014` F-R3 | les lumières et décalcomanies lisent les mêmes voies, par notre table entité → place |
| Les historiques possédés par le graphe, les passes facultatives, `async_candidate`, `splittable`, `local_read`, `tile_dispatch`, `MeasuredPolicy` | `012-graphe-de-rendu/005-api-publique.md` | liste de vue et grille des décalcomanies en historique ; construction de l'arbre candidate à l'asynchrone ; chemin en mémoire de tuile |
| Recettes, axes, porte de chargement, variante à branchements, matière neutre, `VariantTable::fill_list` | `013-shaders-et-pipelines/005-api-publique.md`, `002-architecture.md` §3.5 | toutes nos variantes sont des recettes ; `fill_list` donne la liste des pipelines choisis par la carte (§3.9) |
| Noyaux communs : somme préfixe, tri par base, compaction | `gpu.md` §3.15 (`t3dd_gpu_kernels`, lot `noyaux-L1`) | tri des codes de Morton de l'arbre, grille des décalcomanies, listes de tuiles, commandes de pixels |
| Table des liaisons sans emplacement, indices de textures | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (`010-carte-graphique`) | textures des matières, profils, atlas |
| Les mesures d'image (FLIP en Rust) | `mires` (P2, module `measure`) | juges du banc B4 |
| Le mode de référence de `014` (accumulation sans historique) | `014` §3.19 | vérité du banc de l'arbre (B-lum-2) |
| Le contrôle des capacités et `gpu.path_blocked` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | chaque chemin bloqué est dit |
| Les crates vides `t3dd_material` et `t3dd_lighting` | `crates/` | crates de ce design ; le premier lot de chacune repointe son champ `design` vers la tête de ce design |

**L'accord avec `014`, point par point (DEC-331).** `014` donne un tampon de 64 bits dont la charge
nomme le paquet visible et le triangle ; le paquet visible nomme l'instance ; l'instance porte son jeu
de matières ; l'en-tête du paquet porte l'emplacement de matière. L'identifiant de matière de 32 bits
d'un pixel se **déduit** donc en trois lectures, sans être écrit par pixel. « Une classe de matière par
tuile » est l'objet du §3.8 : `014` ne la définit pas, aucune précision n'est demandée à son texte sur
ce point. Les seules précisions demandées au texte de `014` sont au §13.6 (E-R2, E-R3, E-R5) ; la place
de `Shadows` est `R-OCI-2` de `024`, et les masques s'écrivent sans changer le format de `014` §3.15.

### 3.2 Qui possède quoi

Une ligne par chose ; une seule colonne « possède ».

| Chose | Possédée par | Ce que ce design en fait |
|-------|--------------|--------------------------|
| Tampon de visibilité, reconstruction, vitesse, sections, lumière simple | `014` | lit |
| Modèle de surface, table des matières, jeux de matières, classes, programmes de matière | **ce design** (`t3dd_material`) | §3.14 à §3.21 |
| Classement des tuiles, commandes de pixels, lancements de l'ombrage | **ce design** (`t3dd_material`) | §3.8, §3.9 |
| Lumières (composant, table, unités), arbre, éclairage direct, LTC, reconstruction | **ce design** (`t3dd_lighting`) | §3.22 à §3.28 |
| Décalcomanies (composant, table, leur grille, application) | **ce design** (`t3dd_lighting`, sous-module `lighting_decals`) | §3.30 |
| Profils de lumière, textures et motifs de lumière | **ce design** (`lighting_profiles`) | §3.31, §3.32 |
| Ombres (cartes, pages, masques, contact, budget), fonction de visibilité, demande d'ombre d'une lumière (`LightShadow`), nom de l'indice de lumière (`LightId`) | `024` (DEC-349 ; et `P10-rendu-avance/025-ombres-detaillees`) | lit sa fonction (§3.29) ; emploie `LightId` sous son nom |
| Ciel, soleil et astres (direction, diamètre, éclairement hors atmosphère, nombre ; `CelestialLight`), transmittance de l'air par pixel, lumière du ciel (`024` §3.30), atmosphère, champ météo | `024` (DEC-334, DEC-349) | lit `CelestialLight` et le placement de l'entité (§3.22) ; n'applique jamais la transmittance ; lit l'humidité (`wetness_at`) ; la lumière du ciel arrive par `lumiere-indirecte` |
| Brouillard et volume de cases (froxels), transparence, ordre de la transparence | `024` | lui donne l'arbre et `lighting_sample.slang` (§3.29) |
| Exposition, pré-exposition dans l'image | `024` (EX-15 de sa spec) ; forme de l'état : `032` §3.5 | lit l'état (§3.29) |
| Agrandissement, historique, gigue, biais de détail | `032` | donne les masques par matière et un fait ; lit le biais par les dérivées de `014` |
| Lumière indirecte de premier niveau (sondes, passes à l'écran, occlusion ambiante, reflets d'écran) | `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (chantier de l'image complète, `t3dd_indirect`) | lit son terme indirect par `AmbientProvider` (§3.29) |
| Illumination globale par rayons, reflets tracés | `P10-rendu-avance/022-eclairage-global` | la même interface, plus tard |
| Arbre de lumières pour l'indirect et les rayons | `P10/022` le **réutilise** | l'arbre est écrit ici (§3.28), une seule fois |
| Peau, cheveux, yeux, tissu | chantier des personnages | réserve leurs classes et leur interface (§3.8, §3.20) |
| Import, cuisson, compression des textures, textures virtuelles | P4 (`017`, `018`) | fixe le contrat des canaux et des formats (§3.19, §3.21) |
| Éditeur de graphe de matière | P8 | fixe l'interface d'un programme (§3.20) |
| Valeurs par niveau de rendu | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | déclare une valeur par niveau pour chaque réglage concerné (partie 022) |

### 3.3 Module au choix ou socle (DEC-101)

Deux modules et cinq sous-modules. Aucun n'est du socle : un outil qui rend une vignette, un projet
sans lumière (configurateur en lumière simple) s'en passent.

| Module (crate) | Rôle | Actif par défaut dans un projet neuf ? | Requiert | Pourquoi ce défaut |
|----------------|------|:---:|----------|---------------------|
| `material` (`t3dd_material`) | modèle, table, jeux, classes, commandes de pixels, lancements de l'ombrage, image intermédiaire | oui (hôtes « jeu » et « éditeur ») | `render`, `shader` | sans lui, une surface n'a que la teinte de `RenderedMesh` |
| `lighting` (`t3dd_lighting`) | lumières, arbre, éclairage direct, LTC, reconstruction | oui (hôtes « jeu » et « éditeur ») | `material` | sans lui, la lumière simple de `014` |
| `lighting_decals` | décalcomanies et leur grille | oui | `lighting` | aucune passe quand la vue n'a pas de décalcomanie |
| `lighting_profiles` | profils de lumière, textures et motifs de lumière | oui | `lighting` | coût nul sans profil ; un projet d'architecture les veut |
| `material_thin_film` | classe `thin_film`, Fresnel à film mince (§3.20 ter) | oui | `material` | coût nul sans tuile de la classe ; l'import OpenPBR rend `thin_film_*` |
| `material_subsurface` | classe `subsurface`, profil tabulé, `subsurface_scatter` (§3.20 bis) | oui, **éteint** (`material.subsurface.enabled = false`) jusqu'à l'avis du conseil (DEC-166) | `material`, `lighting` | le code est prêt ; l'allumage attend l'avis |
| `lighting_diag` | vues de débogage, coûts par matière à la demande | oui dans l'éditeur et les builds de développement ; non dans un jeu livré | `lighting` | coût nul éteint |

**Module non pris.** Sans `material`, aucune passe de ce design n'est déclarée ; la section `Lighting`
garde la lumière simple (`014` §3.16) ; ses composants (`MaterialParams`) et ses commandes n'existent
pas ; une scène qui nomme `material.*` les garde dans son réceptacle (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). Sans `lighting`,
`material` écrit la couleur de base dans l'image et la lumière simple éclaire. Une scène qui nomme
`lighting.light_source` garde le composant, listé, jamais perdu ; l'éditeur dit « module de lumière
non choisi ».

**Pris mais éteint pendant le jeu** (`module.disable lighting`) : `014` refait la contribution hors de
l'image (§3.9 de `014`) ; aucune passe, aucune mémoire de carte (tables rendues après les images en
vol), aucun système ordonnancé. Essais `material_off_costs_nothing`, `lighting_off_costs_nothing`.

**Ce qu'il pèse dans un jeu livré.** Mesuré par chaque lot : taille du binaire avec et sans chaque
module, pipelines ajoutés à l'inventaire, mémoire de carte par vue (§6).

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé ; tout se lit au démarrage.

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Mémoire de la carte | carte intégrée de 2 Gio : table des matières (128 o par matière), table des lumières (64 o par lumière), arbre de 64 o par lumière environ ; image intermédiaire seulement sur les tuiles non fusionnées | carte de 48 Gio : la règle est la même ; capacités plus hautes | capacités déduites du budget lu (`gpu.memory.budget_bytes`) |
| Mémoire de tuile | GPU à tuiles (Apple, Adreno, Mali) : l'image intermédiaire (le défaut) reste dans la tuile quand la capacité `tile_memory` est lue | carte séparée : image intermédiaire en mémoire vidéo, aliasée avec les transitoires (`012`) | chemin choisi par capacité, puis par la table mesurée |
| Opérations de groupe | absentes : réductions en mémoire partagée de groupe | présentes : réductions par vague, lecture uniforme des lumières en mode exact (`subgroup`, G-R1 de `014`) | capacité lue |
| Arithmétique 16 bits | absente : 32 bits | présente : évaluation des lobes en 16 bits là où l'erreur reste sous le seuil de B4 | capacité `float16` (G-U1 de `032`) |
| Encodage des lancements par la carte | absent : un lancement indirect par classe et programme, comptes à zéro pour les vides | présent : seuls les lancements non vides sont encodés | capacité lue, table mesurée (§3.9) |
| Nombre de lumières | téléphone d'entrée : seuil exact bas (4), un tirage | PC haut : seuil 32, huit tirages | réglages par niveau de rendu, budgets en millisecondes |
| Cœurs du processeur | un worker : l'extraction des lumières tient en un bloc | cent workers : extraction et écriture par blocs | `PlanInput::participants` |
| Plusieurs GPU | un appareil | une table des matières et des lumières par appareil, nourrie des mêmes différences (`014` §3.3) | aucun objet entre deux appareils dans ce chantier |
| Écran à haute cadence | 60 Hz | 480 Hz : le coût processeur, constant, reste sous 1 % de la période | aucun travail par image ne dépend de la cadence |

### 3.5 Table des chemins (DEC-142, DEC-148)

Une colonne par plateforme ; aucun chemin remis à plus tard. Un chemin sans son matériel est écrit,
bloqué et dit (`gpu.path_blocked`, `lighting.status`).

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|-------------------------|-----------------|------|
| calcul ordinaire, atomiques 32 bits en mémoire partagée | modèle 6.6 | Vulkan 1.3 | Metal 3 et 4 | kit | WebGPU | — (plancher) | mesuré ici |
| lancements indirects à compte écrit par la carte (niveau 1) | `ExecuteIndirect` | `vkCmdDispatchIndirect` | `dispatchThreadgroups(indirectBuffer:)` | kit | `dispatchWorkgroupsIndirect` | — (plancher) | mesuré ici |
| encodage des lancements par la carte, pipeline par commande (niveau 2) | non : `ExecuteIndirect` ne change pas de pipeline ; graphes de travail en module éteint seulement (T-NON-8) | `VK_EXT_device_generated_commands`, ensemble d'exécution indirect, si `supportedIndirectCommandsShaderStagesPipelineBinding` porte le calcul | `MTLIndirectComputeCommand.setComputePipelineState` (macOS 11, iOS 13) | kit | non | niveau 1 | Metal : à mesurer ici ; Vulkan : conçu sans être mesuré |
| image intermédiaire en mémoire de tuile | non (pas de GPU à tuiles exposé) | `VK_KHR_dynamic_rendering_local_read`, si lu | blocs d'image et lecture de tuile (`tile_memory`, Apple4 et plus) | kit | non | image en mémoire vidéo | Metal : à mesurer ici (B2) ; Vulkan : conçu sans être mesuré |
| opérations de groupe (vote, diffusion) | modèle 6.0 et plus | `subgroup` | `simdgroup` | kit | `subgroups` | mémoire partagée de groupe | demande G-R1 de `014` |
| arithmétique 16 bits | modèle 6.2 | `shaderFloat16` | `half` | kit | `shader-f16` | 32 bits | demande G-U1 de `032` |
| test de bornes de profondeur | — | — | — | — | — | **jamais demandé** : le rejet hors portée se fait par pixel dans le calcul (EX-17) | sans objet |
| conversion de type à la lecture d'un tampon (index 16 bits) | — | — | — | — | — | **jamais demandée** : index des décalcomanies empaquetés à la main | sans objet |
| textures compressées | BC7, BC5, BC4 | BC ou ASTC selon le pilote | ASTC ; BC sur Mac | kit | Basis à l'export (DEC-214) | non compressé | P4 ; lu ici |
| tables LTC et d'énergie (textures 2D flottantes filtrées) | oui | oui | oui | kit | oui | — | mesuré ici |
| arbre de lumières (calcul, tri par base, descente sans pile) | calcul | calcul | calcul | kit | calcul | mode exact seul (lent au-delà du seuil, dit) | à mesurer ici (B-lum-2) |
| calcul asynchrone (construction de l'arbre pendant l'ombrage de l'image d'avant) | `compute_queue` | `compute_family` | `second_queue` | kit | non | file principale | jamais présumé (`012`) |

### 3.6 Face à Unreal

Chaque choix : ce qu'Unreal fait (constat de la spec `001` ou des sources des études), ce que nous
faisons, le gain attendu, et le banc qui le montrera. Unreal est mesuré à son meilleur réglage
raisonnable, jamais bridé (`docs/regles/05`).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| une passe de tramage par lumière non groupée, géométrie englobante sphérique même pour un rectangle, relecture du G-buffer par lumière (spec §4.2 point 4, SHG-F1, CL-17) | une évaluation par pixel (mode exact) ou S descentes de l'arbre, dans un seul calcul par classe de tuile | temps processeur constant en lumières ; lectures de surface : une fois ; cible C-10 : **au plus la moitié du temps d'éclairage direct d'Unreal** sur `cmp-eclairage` (risque dit au §13.2) | `bench/cmp-eclairage` ; B-lum-2 |
| éclairage stochastique qui exige les rayons matériels (spec §4.4, étude `013` §2.1), absents du M2 Max | sous le seuil : mode exact, sans bruit ; au-delà : descente de l'arbre, sans rayons | tourne partout ; aucun bruit dans le cas courant | B-lum-2, captures |
| liste, tri, empaquetage et grille refaits chaque image (SHG-F3) | table persistante par différences ; arbre refait seulement quand une lumière change | zéro envoi et zéro construction quand rien ne bouge | `lights_still_send_nothing` ; C-5 |
| une grille de lumières par case, index de 32 bits sur Metal (spec §17.2) | aucune liste de lumières ; un arbre de 32 o par nœud, indépendant de l'écran | mémoire de l'éclairage indépendante de la définition | `lighting.tree.stats` (octets) |
| budget de liens global, avertissement unique, lumières perdues (CL-4) | l'arbre tient toute la table ; budget de temps sur les tirages, dit | aucune lumière perdue | `tree_holds_every_light` |
| G-buffer de 20 octets (format « blendable ») ou 80 (adaptatif), écrit puis relu (spec §7) | 16 octets par défaut, relus une fois pour toutes les lumières ; 0 sur les tuiles où la fusion gagne au banc | bande passante ; mémoire | B-fusion |
| un lancement processeur par bac de matière visible, enregistré à chaque image (SHG-F6) | lancements fixes par classe et programme, remplis par la carte, gardés | processeur indépendant du nombre de matières | B-cmd |
| treize formules fixes dépréciées et un modèle en couches éteint par défaut ; énergie conservée selon le réglage (SHG-F15) | un seul modèle, énergie toujours conservée, F82-tint, EON | image plus juste, un seul chemin à tester | B4 ; C-11 |
| un cube par décalcomanie, DBuffer qui force la prépasse complète (SHG-F9, CL-1) | décalcomanies dans leur grille, appliquées pendant la matière | zéro dessin ; aucune prépasse | B9 |
| atlas de motifs de lumière redessiné chaque image, 16 cases (SHG-F16) | case redessinée seulement à son changement ; capacité réglable | zéro coût pour une fonction fixe | `light_pattern_redraws_only_on_change` |
| une commande de rendu par paramètre de matière modifié, attente de la tâche globale (SHG-F7) | un mot et un bit sale, un envoi par image | aucune attente ; latence d'une image | `material_storm_keeps_frame_time` |
| lumières rectangulaires par LTC (spec §18.1) | LTC aussi, tables refaites par nous, volets et texture dans la découpe | parité sur la formule, mieux sur la découpe (EX-17) | B4 ; B-lum-2 |
| intensité « sans unité » par défaut (5000) | unités physiques seulement | un éclairage qui se transpose d'un outil à l'autre | `light_units_round_trip` |
