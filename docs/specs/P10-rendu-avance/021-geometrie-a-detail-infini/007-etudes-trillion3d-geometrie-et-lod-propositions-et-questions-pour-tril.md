# trillion3d-geometrie-et-lod — 12. Propositions et questions pour Trillion3D Desktop … 12.2 Questions pour les designs
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

## 12. Propositions et questions pour Trillion3D Desktop

Designs concernés : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3), `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4), `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (P6), `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` (P10).
Pas d'architecture ici : des propositions et des questions. Trillion3D est une cible d'export
(DEC-060) : ses noms et ses constantes n'engagent pas Trillion3D Desktop, dont les noms l'emportent ; la
correspondance se fait à l'export. Les valeurs de Trillion3D sont des indices, à mesurer en natif (T3D-9).

### 12.0 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

Trillion3D dit lui-même, dans ses commentaires et ses messages de commit, qu'il suit « la référence » (le
moteur de bureau de l'app de référence, dont la géométrie virtualisée de l'app de référence est la fonctionnalité de géométrie virtualisée) sur certains points ;
l'étude le signale ici élément par élément, avec la classe de chacun (celles de l'en-tête : **1** établi
repris de l'app de référence ; **2** origine à établir, indice permis ; **3** du mainteneur). Rien de la classe 1 ne se
reprend, ni le nom, ni la valeur par défaut, ni l'architecture : le design en tire ce qui est du
**principe**, et le justifie par une mesure native. Trillion3D est d'ailleurs en train de renommer ce
vocabulaire (DEC-037).

| Élément | Ce que dit le source de Trillion3D | Classe |
|---------|------------------------------------|--------|
| Simplificateur (effondrement quadrique à attributs, file d'erreur, quadriques d'arête, placement du point fusionné, poids d'attributs) | le journal (D-3, 20 octobre) dit « réécrit pas à pas sur celui d'un moteur de bureau » ; commits `fcb6979bef` et `9adf26636b` : « l'ordre et les coûts d'effondrement de la référence » | **1** : repris. Le modèle d'erreur v1, v2 et v3 qui le précède est, lui, **3** |
| Partition en clusters par le graphe des triangles (bisection) ; HLOD cuit | commit `fcb6979bef` : « le simplificateur, la partition en clusters et la cuisson du HLOD suivent la référence pas à pas » | **1** : l'algorithme. Les poids de liens (260, 1, 5 voisins) en font partie `[à vérifier : le message ne les nomme pas]` |
| Forme de la hiérarchie : graphe de groupes simplifiés à bords verrouillés, racines sans arête externe | commentaires de la construction des assemblages : « comme la référence les construit » ; DEC-071 le range ainsi | **1** : la forme ne se reprend pas ; les propriétés (couverture exacte, monotonie vérifiée à la cuisson) restent à garantir |
| Arbre de culling à 4 enfants, nœuds sur les parties de groupes | commentaire : « l'arbre sur les parties de groupes, tel que la référence le construit » | **1** : repris, arité de 4 comprise |
| Clusters de 128 triangles au plus (124 à 128) ; 256 sommets | le commentaire de la constante dit seulement qu'elle « correspond au budget de page du chemin exact » ; aucun commentaire ne la rattache à l'app de référence | **2** : indice permis, à mesurer pour Metal (Q-3) |
| Groupes de 8 à 32 clusters | aucun commentaire | **2** : indice permis, à mesurer |
| Pages de streaming de 128 Kio de 256 clusters au plus ; pages racines de 32 Kio de 64 clusters au plus ; couverture racine épinglée ; dépendances fermées | aucun commentaire ne les rattache à l'app de référence ; la page d'une case de pool est justifiée par le compilateur lui-même (« une case du pool ») | **2** : indices permis, à mesurer en natif (Q-10) |
| Seuil d'erreur de 1 pixel par défaut ; coupe sur l'erreur projetée d'une sphère de LOD | le seuil est justifié par le mainteneur dans son commentaire (« un niveau grossier s'écarte d'un pixel au plus ») ; les réglages de coupe voisins ont, eux, le défaut de la référence | **2** : indice permis. La correction par le plus grand axe (D-5) est **3** |
| Occlusion Hi-Z en deux passes ; réglages de coupe par champ (frustum, distance, feuille trop grossière) | le commentaire des réglages de coupe : chacun a « le défaut de la référence : deux passes, tous les rejets actifs » | **1** : repris |
| Raster mixte matériel / logiciel, seuil d'un bord de 32 pixels | le commentaire du réglage : « 32 pixels : celui de la référence » ; la documentation du raster dresse la liste de ses différences avec la référence | **1** : repris, seuil de 32 compris |
| Visibility buffer, classement des clusters, shading par classe de matériau | aucun commentaire | **2** : indice permis (technique publiée) |
| Pool de pages à ordre d'éviction par dernier usage (LRU), demandes de pages par feuille, priorités, installations limitées par image | aucun commentaire | **2** : indices permis, à mesurer |
| **Pression du pool** : lecture des demandes en pourcentage des emplacements que le budget paie ; × 0,97 après 2 mises à jour au-dessus de 85 % ; × 1,01 après 30 sous 70 % ; plancher 0,3 | message du commit `5e3284d815` (6 novembre) : « la qualité sous pression du pool est celle de la référence » ; les valeurs y sont écrites. **L'étude des niveaux de rendu (10.0) fait foi** | **1** : mécanisme et valeurs ; ce n'est pas un indice |
| Noms de réglages de maillage (précision de position, de normale, de tangente, part de triangles gardés, erreur de rognage, préservation de forme, borne de longueur d'arête, rayons de voxel, assemblages, cartes de déplacement, nombre de cartes de maillage) et leurs défauts | commentaires des constantes partagées : les réglages de construction d'un maillage « et leurs défauts, ceux de la référence » ; pour la préservation de la forme, « leurs défauts, ceux de la référence » | **1** : noms et défauts |
| Noms et valeurs du HLOD : couches, constructeurs `instanced`, `merge`, `approximate`, `voxel`, `simplify`, partition `hashSet` / `spatialHash`, grille par défaut 128 m chargée à 256 m, chargement spatial, distance de dessin, grilles d'exécution | commit `fcb6979bef` (cuisson du HLOD) ; documentation : « les réglages par défaut de la référence » pour les couches fusionnées, « les grilles par défaut de la référence » pour la partition | **1** : repris. Le doublement de la cellule par niveau de la forme simple (`2 << i`) : **2** |
| Échelles de distance de dessin 0,4 ; 0,6 ; 0,8 ; 1 ; 10 | un commentaire parle des « groupes de réglage de la référence » et de « la dernière ligne de la référence, 10 » | **1** : repris. **Les noms de niveaux `smooth`, `balanced`, `fine`, `max`, `cinematic` : classe 2** (étude des niveaux de rendu, 10.0, qui fait foi) |

La pression du pool n'est donc pas rangée parmi ce que le mainteneur a réglé seul : le message du commit
`5e3284d815` la dit de la référence, avec la lecture des emplacements et l'hystérésis. Rien de cette ligne
ne se reprend, et elle n'est pas un indice.

**Ce que le mainteneur a mesuré, corrigé ou réglé lui-même** (classe 3, qui garde donc sa valeur
d'enseignement, à confirmer en natif) : le bord de coupe verrouillé (D-1), la soudure sur tous les
jeux de texture (D-2), les modèles d'erreur v2 et v3 et la distance de Hausdorff (D-3 : le v4 est le
simplificateur réécrit sur celui de la référence, classe 1), les opt-in
de préservation de forme (D-4), le plus grand axe pour l'échelle d'erreur (D-5), le `clusterDag` des
HLOD fusionnés (D-6), les triangles sans aire (D-7), les budgets de RAM (D-8), le lot d'installation
(D-10), la résidence fermée par groupe (D-11), les listes croissantes à hystérésis (D-13), la bascule
HLOD atomique avec échauffement (D-19), le cache adressé par contenu, le déterminisme sur cinq
plateformes, le codec de pages
(bandes, références, plans d'octets) et ses douze versions, et la cuisson d'atlas HLOD sur GPU. Les
valeurs numériques de ces mécanismes sont mesurées dans Dawn et Chrome seulement (section 9).

### 12.1 Propositions

> **Avertissement (DEC-071, T3D-10).** Les EX-1 à 8, 12, 14, 21 et leurs voisines décrivent
> l'architecture de Trillion3D : clusters de 128 triangles, groupes de 8 à 32, arbre de culling à
> 4 enfants, pages de 128 Kio, hiérarchie à bords verrouillés. Chaque élément porte sa classe en 12.0 :
> la forme de la hiérarchie, la partition en clusters, le simplificateur, l'arbre de culling à 4 enfants,
> l'occlusion en deux passes, le seuil de 32 pixels, la pression du pool, les noms et défauts de maillage
> et de HLOD sont de **classe 1** (établis repris de l'app de référence) : ils ne se reprennent pas, et ne sont pas des
> indices. Les tailles de cluster, de groupe et de page, le seuil de 1 pixel et le LRU sont de
> **classe 2** (origine à établir) : des indices permis, à mesurer en natif (T3D-9), sans être tenus pour
> venus de l'app de référence. Dans ces exigences, ce qui est une leçon se garde dans tous les cas : un cas de test,
> une difficulté du journal, une propriété à garantir (couverture exacte de la surface, absence de trou,
> erreur monotone vérifiée à la cuisson).

Chaque `EX-#` est une proposition de l'agent lecteur, que le design pèse. Les constantes de
Trillion3D sont des constats et des indices (T3D-9), jamais des obligations. Un nom de Trillion3D
cité ici ne vaut que pour la correspondance à l'export.

| N° | Proposition ou à-peser | Design |
|----|------------------------|--------|
| EX-1 | Proposition : garantir qu'une coupe à seuil couvre la surface exactement une fois, sans trou ni recouvrement, et que l'erreur est monotone d'un niveau à son remplaçant, vérifiée à la cuisson avec refus d'un modèle qui ne l'est pas (Trillion3D la vérifie ainsi : D-3). C'est la propriété à garantir, une leçon ; la forme de la hiérarchie qui la porte est de classe 1 (12.0) : le design choisit la sienne, et ses noms | geometrie-virtualisee |
| EX-2 | Dans Trillion3D : partition du niveau 0 par le graphe des triangles (arête partagée 260, lien de localité 1, 5 voisins), clusters de 128 triangles au plus (124 à 128) ; l'algorithme de partition est de classe 1 (commit `fcb6979bef`), la taille de 128 est de classe 2 (12.0) : indice permis, à mesurer en natif (T3D-9) ; la taille est aussi la question Q-3. Proposition : partitionner le niveau 0 par le graphe d'adjacence des triangles, taille et poids des liens réglables | geometrie-virtualisee |
| EX-3 | Dans Trillion3D : regroupement de 8 à 32 clusters (arête 16, sœurs 12, paire 4, localité 1), un seul groupe sous 32 clusters. Bornes de classe 2 : indices permis, à mesurer en natif (T3D-9) ; la forme du regroupement fait partie de la hiérarchie (classe 1, 12.0). À peser : regrouper des clusters voisins pour les simplifier ensemble, bornes et poids réglables | geometrie-virtualisee |
| EX-4 | Dans Trillion3D : effondrement quadrique à attributs, bords verrouillés, volume gardé, cadre normalisé (triangle moyen 1/4 à 1/2 d'unité), poids normale 1, tangente 1/16 (signe 1/2), couleur 1/16, UV `1/(128·taille)` min 1/1024, os 0 ; le simplificateur est de classe 1, repris de la référence (D-3, 12.0), poids compris : ils ne se reprennent pas et ne sont pas des indices. Proposition : simplifier chaque groupe en gardant ses bords, avec des attributs pesés dans l'erreur ; le design choisit l'algorithme et ses poids par la mesure | geometrie-virtualisee |
| EX-5 | Dans Trillion3D : cible de la moitié des triangles par niveau, taille de cluster 126 puis −2 jusqu'à 64 exclu, puis calage du groupe, qui n'est pas gardé. Constat d'implémentation de Trillion3D, non une exigence. Proposition : prévoir qu'un groupe peut ne pas se réduire, le détecter, le compter et passer ses enfants au niveau suivant sans les perdre | geometrie-virtualisee |
| EX-6 | Proposition : verrouiller à tous les niveaux le bord de coupe d'un maillage découpé dans une surface plus grande (arêtes ouvertes posées sur les faces de la boîte, pièces et boîte de cellule), et terminer le graphe quand ce bord remplit les clusters du niveau. Seuils de Trillion3D (1e-6 du plus grand côté, profondeur 1/8) : indices | geometrie-virtualisee, monde |
| EX-7 | Proposition : ne pas souder les copies de sommets d'une couture de texture ou d'une arête dure, et tenir la clef de soudure sur tous les jeux de texture portés (D-2) | geometrie-virtualisee |
| EX-8 | Proposition : compter et nommer chaque groupe calé (niveau, triangles, sommets de couture, sommets verrouillés, îles) dans le rapport de cuisson | geometrie-virtualisee, assets |
| EX-9 | Proposition : versionner le modèle d'erreur et chaque famille de fichier, refuser un cache d'un modèle ancien et un fichier de version inconnue avant de lire un champ | assets |
| EX-10 | Proposition : projeter l'erreur par le plus grand axe de l'échelle du placement, jamais le plus petit (D-5, correction du mainteneur) | renderer, geometrie-virtualisee |
| EX-11 | Dans Trillion3D : seuil d'erreur de 1 pixel par défaut (préréglages 0 et 4), indépendant des niveaux de qualité, dont seul le facteur de distance de dessin dépend (0,4 ; 0,6 ; 0,8 ; 1 ; 10 pour `cinematic`). Les échelles de distance sont de classe 1 (12.0) : elles ne se reprennent pas ; les noms de niveaux sont de classe 2 (étude des niveaux de rendu, 10.0) ; le seuil de 1 pixel est de classe 2 : un indice permis. Proposition : un seuil en pixels réglable, défaut à mesurer en natif ; la relation entre niveaux de rendu et distance de dessin est à concevoir (voir l'étude des niveaux de rendu) | renderer |
| EX-12 | Proposition : une règle de coupe sur une résidence fermée par groupe (un groupe n'est résident que si tous ses clusters le sont) : une page absente garde le parent, aucun trou n'apparaît. La formule exacte de Trillion3D (résident, erreur de remplacement, erreur propre) en est une écriture | geometrie-virtualisee |
| EX-13 | À peser : comparer les erreurs en demi-flottants (arrondi au plus proche pour un cluster ou un groupe, par excès pour l'erreur minimale d'un nœud) ne vaut que si les tables GPU sont compactées ainsi ; le natif n'y est pas tenu | geometrie-virtualisee |
| EX-14 | Dans Trillion3D : un arbre de culling par niveau, 4 enfants par nœud, feuilles = parties de groupes d'une page, nœud portant boîte, boule de LOD, erreur de remplacement maximale, erreur propre minimale. L'arité de 4 et la construction de l'arbre sont de classe 1 (12.0) : elles ne se reprennent pas ; le contenu des nœuds (boîte, boule de LOD, erreurs) est de classe 2 : indice permis. Proposition : une hiérarchie de culling dont les nœuds portent assez pour décider d'y descendre | geometrie-virtualisee |
| EX-15 | Proposition : culler en frustum, en occlusion Hi-Z (image précédente, puis reteste après reconstruction de la pyramide), par distance de dessin et par feuille trop grossière ; le nombre de passes est à mesurer | renderer, geometrie-virtualisee |
| EX-16 | Dans Trillion3D : coupe, occlusion, demande de pages et ordre d'éviction sont décidés sur GPU, l'hôte ne tenant aucune horloge d'usage, parce que le navigateur relit tard le GPU et n'a pas d'indirect imbriqué (section 10). À l'export web : cette décision tout-GPU est la règle. Pour le natif : à peser, la mémoire unifiée et le dispatch indirect permettent peut-être de choisir le lieu de chaque décision (Q-11) | renderer, geometrie-virtualisee |
| EX-17 | Proposition : partager l'état de résidence entre tous les placements d'un même modèle | renderer |
| EX-18 | Dans Trillion3D : raster matériel si le bord le plus long dépasse 32 pixels (64 au plus) ou si la boîte coupe le plan proche ou lointain, logiciel sinon ; seuil de 32 pixels de classe 1, établi repris de la référence par le commentaire du réglage (12.0) : ne se reprend pas, n'est pas un indice ; la taille projetée comme critère se mesure en natif (Q-4). Proposition : choisir le raster par cluster selon sa taille projetée, seuil réglable. À l'export web : raster logiciel en deux phases, faute d'atomique 64 bits | renderer, geometrie-virtualisee |
| EX-19 | Proposition : ne jamais dégrader en silence : toute liste de la coupe grandit ou, à défaut, avertit avec son haut-fond, et la vue coarsifie son seuil avec hystérésis. Dans Trillion3D : capacités de départ de 2 Mi nœuds, 16 Mi candidats, 4 Mi visibles : ce sont des limites du web, à l'export web seulement ; en natif les capacités se déduisent de la mémoire et se règlent | geometrie-virtualisee |
| EX-20 | Proposition : coarsifier sous pression du pool plutôt que refuser. Dans Trillion3D : échelle ×0,97 au-dessus de 85 % deux mises à jour de suite, ×1,01 sous 70 % trente mises à jour de suite, plancher 0,3 ; la lecture des emplacements et l'hystérésis sont de classe 1, établis repris de la référence (commit `5e3284d815`, 12.0 ; étude des niveaux de rendu, 10.0) : ne se reprennent pas, ne sont pas des indices ; le design choisit ses seuils et ses pas par la mesure en natif | geometrie-virtualisee, assets |
| EX-21 | Dans Trillion3D : pages de streaming de 128 Kio (256 clusters au plus) et pages racines de 32 Kio (64 clusters), couverture racine épinglée, dépendances fermées, ordre de Morton ; tailles de pages de classe 2 (origine à établir, 12.0) : indices permis, à mesurer en natif (Q-10). Proposition : un découpage en unités de streaming, une couverture grossière toujours résidente et des dépendances fermées ; tailles réglables | assets, geometrie-virtualisee |
| EX-22 | Proposition : demander les pages par feuille de la hiérarchie (première page, nombre, priorité), fermer les dépendances (priorité +1 par saut), mettre à jour les demandes en différences | assets, geometrie-virtualisee |
| EX-23 | Dans Trillion3D : au plus 128 départs en attente et 128 installations par image, installations d'une tâche regroupées en une écriture et une passe. Les plafonds par image sont des limites du web : à l'export web seulement. Proposition pour le natif : regrouper les installations ; les plafonds éventuels sont des réglages à mesurer | assets, renderer |
| EX-24 | Proposition : ne jamais évincer une page demandée, ni dont dépend une page démarrée ou résidente, ni pendant qu'une coupe tenue la dessine | assets |
| EX-25 | Proposition : quantification réglable par primitive (position en cellules de `2^-n` cm, normale, tangente), avec refus nommé d'un cluster trop large. Défauts de Trillion3D (normale 8 bits, tangente 7 bits) : classe 2, indices permis ; noms de réglages de maillage : classe 1, repris de la référence selon les commentaires des constantes partagées (12.0), nos noms | assets |
| EX-26 | Proposition : une cuisson déterministe (mêmes octets sur toute plateforme, graines fixes, ordre par identité, pas de fusion multiply-add, libm pour les fonctions transcendantes) ; Trillion3D la tient en test de CI sur cinq plateformes | assets |
| EX-27 | Proposition : adresser le cache par contenu (clé = déclaré sans volatil + empreinte des ressources consommées), prouver un dossier existant en entier avant de le garder, inclure le compilateur dans la clé | assets |
| EX-28 | Proposition : cuire par vagues dans un budget de RAM, avec admission par estimation d'octets et pièce mesurée, sans prétendre à une limite RSS. Le plafond de 3 584 Mio est une limite du Wasm : il ne vaut qu'à l'export web | assets |
| EX-29 | Proposition : cuire le HLOD par cellule, chaque acteur construit depuis les objets d'origine de sa cellule, avec une clé de cellule incrémentale (format, réglages communs, options de couche, contenu des cellules en dessous) | assets, monde |
| EX-30 | Dans Trillion3D : cinq constructeurs de HLOD (`instanced`, `merge`, `approximate`, `voxel`, `simplify`), `clusterDag` vrai par défaut pour `merge` ; noms de notions, constructeurs et défauts de classe 1, établis repris de la référence (12.0), ne se reprennent pas. Proposition : plusieurs recettes d'acteur de HLOD (instances, fusion, coque, voxels, simplification) ; nos noms, la correspondance à l'export | monde, geometrie-virtualisee |
| EX-31 | Dans Trillion3D : cellule et portée doublées par niveau à partir de la grille principale (128 m, 256 m ; HLOD 0 à 3 : 256, 512, 1 024, 2 048 m chargés à 512, 1 024, 2 048, 4 096 m). Valeurs de la grille par défaut (128 m, 256 m) de classe 1, reprises de la référence (12.0) ; doublement par niveau de classe 2 : indice permis, à mesurer en natif. Proposition : une grille de HLOD hiérarchique dont cellules et portées sont des réglages | monde |
| EX-32 | Proposition : basculer un acteur HLOD de manière atomique en une image pour les deux côtés, avec échauffement de la géométrie et des textures, sans paire coplanaire (D-19). Les 5 images d'échauffement sont un indice | monde, renderer |
| EX-33 | Proposition : ne présenter aucune image tant que chaque cellule voulue visible n'a pas ses racines résidentes, sauf saut de caméra (100 m dans Trillion3D : indice) | monde |
| EX-34 | Proposition : ordonner le chargement de cellules par priorité de source, niveau, priorité de grille, puis rapport de distance. Dans Trillion3D : au plus 4 cellules à la fois, indice lié au navigateur, à mesurer en natif | monde |
| EX-35 | Proposition : publier pour chaque réglage de géométrie nom, plage, défaut et effet, et l'exposer par commande (règles 3 et 4). Les noms de réglages de Trillion3D n'engagent pas Desktop ; la correspondance se fait à l'export | renderer, assets |
| EX-36 | Proposition : porter la suite de tests de cas dégénérés (corpus généré, tuiles à bord de coupe, vitres, feuillage, sommets soupe, grille à un point, stalls) ; ces cas sont des enseignements du mainteneur, indépendants du navigateur | geometrie-virtualisee |
| EX-37 | À peser : laisser à l'artiste, par maillage, des réglages de préservation de la forme (aire, borne de longueur d'arête, UV tenues) ; opt-in dans Trillion3D (D-4, Q-6). Les noms et défauts sont de classe 1, établis repris de la référence (12.0) : nos noms, nos défauts | geometrie-virtualisee, assets |
| EX-38 | À peser : rogner les niveaux les plus fins (part de triangles gardés, erreur de rognage) sans toucher à la grille de quantification déjà fixée ; noms et défauts de classe 1, établis repris de la référence (12.0) : nos noms | geometrie-virtualisee, assets |

### 12.2 Questions pour les designs

| N° | Question | Design |
|----|----------|--------|
| Q-1 | Le seuil se calcule-t-il comme Trillion3D (échelles d'arête projetées, majorant certifié en test) ou autrement ? Quelle borne de pire cas accepter ? | geometrie-virtualisee |
| Q-2 | Faut-il garder le cône de normales par cluster (abandonné par Trillion3D le 20 octobre, raison non lue) ou rejeter les faces arrière au raster seulement ? | geometrie-virtualisee |
| Q-3 | Clusters de 128 triangles : la taille convient-elle à Metal (largeur de wave, mesh shaders) et à un meshlet commun avec le renderer de P3 ? | renderer, geometrie-virtualisee |
| Q-4 | Les atomiques 64 bits de la machine de référence suppriment-ils les deux phases du raster logiciel ? Que devient le plancher « apple-m1+ » ? | renderer, geometrie-virtualisee |
| Q-5 | Le fondu entre niveaux est-il utile en natif, où Trillion3D n'en a aucun ? | geometrie-virtualisee |
| Q-6 | Les réglages `shapePreservation`, `edgeLengthBound` et voisins doivent-ils rester opt-in ou devenir des défauts pour le feuillage ? Quelle mesure de couverture les justifie ? | geometrie-virtualisee |
| Q-7 | Le HLOD bascule sur une distance fixe (portée de grille). Une bascule sur erreur projetée serait-elle meilleure, ou la distance est-elle plus prévisible pour le streaming ? | monde |
| Q-8 | Le HLOD par cuisson d'atlas sur GPU sans tête est-il admissible dans la chaîne de cuisson de Trillion3D Desktop (un périphérique par processus, une seule liaison de stockage) ? | assets, monde |
| Q-9 | Le format de page disque (strip, références, plans d'octets, raw-deflate) convient-il à une lecture directe sans décodage sur CPU (D13), ou faut-il un format résident mappable ? | assets |
| Q-10 | La taille de page de streaming (128 Kio, 256 clusters) et le pool (512 Mio) sont-ils les bons pour la mémoire unifiée de la machine de référence ? | assets, geometrie-virtualisee |
| Q-11 | Le retour GPU arrive en retard de quelques images : en natif, la demande de pages peut-elle se passer de relecture ? | renderer, assets |
| Q-12 | Un seul matériau incompatible ne doit pas exclure tout l'objet de la géométrie virtualisée : Trillion3D le fait-il, et par quel mécanisme de matériau ? | geometrie-virtualisee |
| Q-13 | **Close par DEC-071** : `trillion3d-geometry` ne s'importe pas telle quelle ; le simplificateur et la forme de la hiérarchie se reconçoivent. Restent des notions : le journal des difficultés, les tests et ce que le mainteneur a mesuré et corrigé lui-même (11, 12.0). Numéro conservé. | assets, geometrie-virtualisee |
| Q-14 | L'ordre des sommets pour le cache GPU (aujourd'hui première utilisation le long des bandes) est-il à améliorer par une passe dédiée ? | assets |
| Q-15 | Le terrain a son propre LOD (niveaux `2^L`, marge 10 %) hors DAG : monde.md doit-il le garder séparé du DAG ? | monde |

---

