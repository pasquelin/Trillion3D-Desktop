# Trillion3D : la lumière, les ombres, l'illumination globale et les reflets — partie 3/3
Index : [trillion3d-lumiere-et-reflets.md](009-etudes-trillion3d-lumiere-et-reflets.md)

## 12. Propositions pour Trillion3D Desktop

Trillion3D est une cible d'export (DEC-060) : ses noms et ses valeurs n'engagent pas Trillion3D
Desktop, dont les noms l'emportent ; la correspondance se fait à l'export. Les `EX-#` sont des
propositions de l'agent lecteur, que les designs pèsent. Les valeurs de Trillion3D sont des constats et
des indices, à mesurer en natif (T3D-9). Ce que Trillion3D tient de l'app de référence ne se reprend pas (T3D-10).

### 12.0 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

La « référence » dont parle le source de Trillion3D est le moteur de bureau de l'app de référence ; les
fonctionnalités publiques correspondantes sont les ombres virtuelles (Virtual Shadow Maps), l'éclairage global de l'app de référence
(cache de surface, cache de radiance, sondes écran) et le post-traitement du moteur. Le tableau dit,
élément par élément, ce que le source de Trillion3D déclare et **la classe** qui en résulte (celles de
l'en-tête) : **1** établi repris de l'app de référence, jamais repris ; **2** origine à établir, indice permis à
mesurer ; **3** du mainteneur, notion à peser. Aucun nom interne de l'app de référence n'est cité ici. Quand le source
ne dit rien, la valeur est de classe 2 : une coïncidence avec les réglages publics de l'app de référence n'en fait pas
une classe 1. L'étude des niveaux de rendu (10.0) fait foi pour les niveaux et l'anticrénelage temporel.

| Élément | Ce que dit le source de Trillion3D | Classe |
|---------|------------------------------------|--------|
| Ombres virtuelles par pages : architecture, nom, table de pages sur pool physique, marquage des pages par les pixels | commits `02eaa06541` et `d8d0ae4c05` : « les cartes d'ombre suivent le montage, le cache, le marquage et la coupe de la référence », « les étapes de la référence dans son ordre » ; le contrôle de noms du mainteneur refuse « carte d'ombre virtuelle » | **1** : repris |
| Réglages d'ombre : pool de **4 096** pages, qualité, portes des lumières locales, fondus (64 / 32, exposant 0,25), texels par pixel, lumière lointaine, seuil statique de 100 images, biais, cascades du repli classique | le commentaire de la table des réglages d'ombre : chacun porte « le nombre de la référence » et les rangées de ses niveaux ; le défaut est la quatrième rangée (étude des niveaux de rendu, 10.0) | **1** : repris, 4 096 compris |
| Structure de page : 128×128 texels, niveau 0 de 128×128 pages, 8 mips | aucun commentaire lu ne les nomme | **2** : indices permis |
| Clipmaps du soleil, niveaux 3 à 22, clipmap de première personne | l'architecture suit la référence (commits ci-dessus) ; le premier niveau de 16 cm est un **écart déclaré** : « 3, plus fin que 6 de la référence » ; D-5 | **1** : architecture et niveaux ; **3** : le premier niveau de 16 cm |
| Plan classique en repli : 4 cascades, biais 10 / 3 / 0,9 | réglages de la table d'ombre ; la distance de 400 m n'y est pas lue `[à vérifier]` | **1** : réglages de la table ; **2** : 400 m |
| Cache de surface (cartes par maillage, 6 axes, atlas en pages, mise à jour sous budget) | nom refusé par le contrôle de noms ; les réglages ont « le défaut de la référence » sauf écarts déclarés (cartes minces, tracé de triangles) | **1** : nom, architecture, budgets et seuils ; **3** : les écarts déclarés du 1er novembre |
| Cache de radiance (sondes monde en cascades) | nom refusé par le contrôle de noms (« cache de radiance ») ; aucun commentaire lu ne nomme les valeurs | **1** : nom et architecture ; **2** : les 4 × 48 cellules et le pool de 16 384 sondes |
| Sondes écran : tuile de 16 px, 8 adaptatives, octaèdre 8×8, harmoniques d'ordre 3 ; niveau par défaut `ultra` | nom refusé par le contrôle de noms ; commentaires : « les rangées d'échelonnement de la référence », les réglages ayant par défaut la rangée `ultra` | **1** : nom, architecture, valeurs, `ultra` par défaut comprise ; **2** : les étiquettes `high`, `ultra`, `cinematic` (étude des niveaux de rendu, 10.0, qui fait foi) ; **3** : les corrections D-12 à D-32 |
| Champ de distance par maillage (briques 8³, ±4 voxels, 3 mips) et champ global (4 clipmaps de 128 voxels) | commentaires : chaque réglage est « le réglage de la référence de même nom, avec son défaut » ; le défaut du champ de maillage est « celui de la référence » | **1** : repris |
| Noms des niveaux de rendu `smooth`, `balanced`, `fine`, `max`, `cinematic` et leurs échelles de distance | l'étude des niveaux de rendu (10.0) fait foi : rangs et échelles repris, étiquettes sans origine établie | **1** : rangs et échelles ; **2** : les étiquettes |
| Niveaux de réflexions `off`, `medium`, `high`, `ultra`, `cinematic` ; rugosité tracée 0,4 | commentaire : « chaque défaut est celui de la référence, sauf ceux déclarés ÉCART » ; `balanced` et `fine` en `high` sont « un cran au-dessus de la rangée `medium` de la référence » | **1** : rangées et défauts, 0,4 compris ; **3** : tous les écarts déclarés de la section 9 ; **2** : les étiquettes |
| Grille de lumières : architecture ; cellules de 64 px, 32 tranches | commentaires et tests : « comme la grille de la référence », « la référence n'élargit ni la profondeur ni la portée » ; les valeurs de cellule et de tranches ne sont pas nommées | **1** : architecture ; **2** : 64 px et 32 tranches |
| Types et unités de lumière, mobilité par défaut, F0 diélectrique 0,08 × spéculaire | commentaires : « chaque défaut est celui de la référence » pour les lumières simples et leurs formes ; F0 : aucun commentaire | **1** : défauts de types, de formes et de mobilité ; **2** : le reste (GGX, Schlick et le diffus rugueux sont des modèles publiés) |
| Bloom (six flous : tailles, teintes, intensité 0,675) et ses niveaux | commentaires : « chaque réglage a le défaut de la référence », « les rangées d'échelonnement de la référence : 3 / 3 / 4 / 5 / 6 flous » | **1** : repris |
| Courbe filmique (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04) et désaturations ; étalonnage | commentaire du film : « chaque réglage a le défaut de la référence, de sorte qu'avec rien d'écrit l'image est celle de la référence » | **1** : repris |
| Exposition par histogramme (10e à 90e percentile, montée 3, descente 1), exposition locale, mode manuel | commentaires : « l'exposition par défaut, celle de la référence », « chaque réglage a le défaut de la référence » | **1** : repris |
| Suréchantillonnage temporel à niveaux `off` à `max` | l'étude des niveaux de rendu (2.2, 10.0) fait foi : le message du commit `81a7a3f50b` dit que la passe suit les passes de la référence avec ses niveaux ; l'implémentation en compute et ses corrections sont de Trillion3D | **1** : niveaux et réglages ; **2** : les étiquettes `low` à `max` ; **3** : les corrections (D-25, D-35) |
| Modes de résolution dynamique, fraction par défaut | l'étude des niveaux de rendu (3.4, 10.0) fait foi : mécanisme comparé à la référence ; la garde de 30 images par seconde, le visé, la cadence sont du mainteneur | **1** : mécanisme ; **3** : garde, visé, cadence ; **2** : défauts des dix réglages autres que le budget |
| Eau à couche unique, peau à diffusion sous la surface, cheveux, translucidité par volume | commentaires : « chaque défaut est celui de la référence » ; niveaux de diffusion et de volume : « ses propres rangées » | **1** : réglages et niveaux, cheveux compris (leurs commentaires parlent de l'unité de pixel de la référence) |
| Brouillard de hauteur, volume de brouillard par niveau, atmosphère par tables, nuages | aucun commentaire lu pour le brouillard ; les niveaux du ciel sont « les rangées 0, 1, 2 et la cinquième de la référence » | **2** : brouillard ; **1** : les onze réglages d'atmosphère écrits par les niveaux |

**Ce que le mainteneur a mesuré, corrigé ou réglé lui-même** (classe 3) : tous les écarts déclarés de la
section 9 (biais de lissage des reflets 0,1, couleur de scène non échantillonnée, distance maximale de tracé
des reflets 2 000 m, impacts d'écran confiés au tracé de scène, tracé d'écran lointain pour tout rayon,
cache de radiance dans les reflets, rayons matériels coupés, niveaux `balanced` et `fine` en réflexions
`high`, aucun rayon d'ombre par défaut avec filtre doux, premier clipmap à 16 cm, probabilité minimale de
rayon de sonde 0,005, cartes éclairées par le soleil via le champ global, ordre de fusion des cascades par
bruit bleu) ; les corrections du journal D-1 à D-38 (les sondes écran, le jitter, les historiques, les
fuites, les reflets : D-8 à D-32) ; les tests GPU nommés ; les budgets du banc d'audit ; la règle « aucune
lumière ambiante en dur » ; la pré-exposition à valeur unique ; le biais en mètres. **L'architecture
actuelle de la lumière indirecte n'est pas dans cette liste** : elle est de classe 1 (ligne des sondes
écran, du cache de surface et du champ de distance) ; seul le fait de l'avoir mise à la place du proxy de
septembre est de l'histoire du mainteneur (journal, D-8 à D-10). Les chiffres de coût sont mesurés dans
Dawn sur M2 Max seulement.

### 12.1 Propositions

Lecture : « dans Trillion3D : X ; indice, à mesurer en natif (T3D-9) » est un constat, jamais une
exigence. « À l'export web » désigne une règle qui ne vaut que pour la cible web (T3D-3).

**renderer.md**

- **EX-1** Proposition : une image immobile ne coûte aucun travail (aucune page d'ombre, aucune passe d'indirect, aucune passe de suréchantillonnage une fois l'historique plein). Dans Trillion3D : l'historique est plein à 16 échantillons à l'affichage ; valeur de classe 1, défaut de la référence (12.0) : elle ne se reprend pas, la valeur native se mesure.
- **EX-2** Proposition : écrire toute lumière pré-multipliée par une exposition connue sans attendre le GPU, recaler tout historique par le rapport des pré-expositions, et borner l'écriture finale à ce que le format de stockage supporte. Dans Trillion3D : coupure à 32 256 par canal parce que les cibles sont en demi-flottants, ciel capturé à `2^-4`. Les demi-flottants sont un choix de format ; le natif peut stocker plus large (Q-8) : valeurs de Trillion3D, indices.
- **EX-3** Proposition : résoudre la matière par classes de matériaux, en classant d'abord les pixels. Dans Trillion3D : un dispatch par classe, trois couches `rgba16float` (base + métal ; normale + rugosité ; émission + occlusion) et un mot de drapeaux `u32`. Disposition propre à Trillion3D, indice ; le design choisit la sienne.
- **EX-4** Proposition : prévoir qu'une image très longue puisse être coupée en plusieurs buffers de commandes soumis dans l'ordre, parce que le chien de garde de macOS interrompt un buffer trop long et perd le device (D-34). Cette contrainte est celle de la plateforme native macOS, pas du navigateur : elle vaut pour Trillion3D Desktop comme pour l'export ; le nombre de morceaux (4 au plus dans Trillion3D) est un indice, à mesurer.
- **EX-5** Proposition : prouver chaque changement de lumière par des tests GPU nommés, du genre de ceux de Trillion3D : rebond et reflet identiques sous jitter à 1 % sur 64 images (D-25), miroir sans escalier (D-19), verre rencontré comme un mur, traînée d'une lampe animée nulle, ombre de contact absente sous une vitre.
- **EX-6** Proposition : un banc « fantômes » qui compare à une référence faite de la moyenne d'images jitterées, avec une métrique perceptuelle, un masque de désocclusion, un scintillement de vue fixe et un plancher A/A, et dont les seuils ne font que baisser. Dans Trillion3D : référence par moyenne de `facteur²` images (Hammersley) sommées en 32 bits, LDR-FLIP, fenêtre de 8 images, scintillement par différence seconde (> 3, 10, 25 niveaux), marge 5 % + 0,002 ; indices (Q-10).

**eclairage.md**

- **EX-7** Proposition : n'éclairer que par des lumières déclarées (aucune ambiance fixe) et offrir une vue sans éclairage de diagnostic (nommée `unlit` dans Trillion3D). Règle du mainteneur (D-18).
- **EX-8** Dans Trillion3D : soleil, point, spot, rectangle, tube et sphère ; unités candela, lumen, nit, EV, « sans unité » (5 000 = 8 cd) ; carré inverse + 1 cm², fenêtre à la portée, cône par carré de rampe, disque solaire de 0,5357° ; défauts de types, de formes et de mobilité de classe 1, repris de la référence (12.0) ; conventions d'unité et de sans-unité : classe 2, indices. Proposition : un jeu de types et d'unités physiques de lumière, conventions à fixer par le design.
- **EX-9** Dans Trillion3D : grille de cellules de 64 px et 32 tranches logarithmiques (4,05 par doublement), au plus 64 lumières par cellule avant un parcours complet, tuiles 8×8 classées en trois classes avec des programmes taillés par classe. Architecture de la grille de classe 1 (« comme la grille de la référence », 12.0), qui ne se reprend pas ; cellules de 64 px et 32 tranches de classe 2 : indices permis, à mesurer en natif. Proposition : découper les lumières par une structure spatiale et classer les tuiles par complexité de matériau.
- **EX-10** Proposition : une distribution GGX calculée sans anneau à la rugosité plancher (Trillion3D la calcule avec le sinus par produit vectoriel, en section 2), un Fresnel sans `pow`, un diffus rugueux conservatif d'énergie et une compensation d'énergie. Dans Trillion3D : part de rugosité 0,4, tables de compensation ; indices. Les modèles sont publiés ; la forme numérique robuste est un enseignement du mainteneur.
- **EX-11** Proposition : calculer par lumière une ombre de surface, une ombre de transmission et un terme de contact.
- **EX-12** Proposition : une ombre de contact en rayon écran court, jitteré. Dans Trillion3D : 8 pas, épaisseur relative 0,005, 8 lumières au plus par pixel ; indices.
- **EX-13** Proposition : éclairer les translucides par un volume autour de la caméra et par une boucle directe, avec un terme de lumière commun, et tracer l'eau à couche unique avec une copie de scène. Les quatre modes de translucidité de Trillion3D ont leurs réglages de classe 1 (12.0) : nos noms, nos modes.
- **EX-14** Dans Trillion3D : brouillard de hauteur (loi `2^(−falloff·(y − h))`, 0,002 et 0,02), volume de brouillard de cellules 8 px × 128 tranches avec historique 0,9, atmosphère par tables ; valeurs par défaut, indices. Proposition : brouillard de hauteur, volume de brouillard et atmosphère, valeurs réglables.

**ombres-virtuelles.md**

- **EX-15** Dans Trillion3D : pages marquées depuis la profondeur (pas 2×2), seules les pages marquées sont allouées et dessinées, pool fixe de pages de 128×128 en deux couches (statique, dynamique), 4 096 pages par défaut, jamais de refus, biais global relevé à 85 % de remplissage. L'architecture et les valeurs des réglages (4 096 pages compris) sont de classe 1, reprises du moteur de bureau (12.0) : ne se reprennent pas ; la structure de page est de classe 2. Proposition : des ombres à résolution virtuelle allouées à la demande des pixels, jamais en refus sous pression ; architecture et tailles à concevoir et à mesurer en natif.
- **EX-16** Proposition : invalider les pages par les boîtes des casseurs qui bougent, et traiter comme statique ce qui est immobile depuis un nombre d'images réglable (100 dans Trillion3D : réglage d'ombre de classe 1, 12.0 ; ne se reprend pas) ; les lumières locales sans mouvement ne redessinent rien.
- **EX-17** Dans Trillion3D : clipmaps pour le soleil (niveaux 3 à 22, texel du premier niveau 16 cm, écart déclaré), clipmap de première personne séparé, repli classique à 4 cascades sur 400 m. Architecture des clipmaps et niveaux 3 à 22 de classe 1, repris du moteur de bureau (12.0) : ne se reprennent pas ; le premier niveau de 16 cm est un écart du mainteneur (classe 3). Proposition : une couverture du soleil par niveaux emboîtés et un repli simple.
- **EX-18** Dans Trillion3D : quatre portes avant qu'une lumière locale reçoive une carte (résolution en pixels × 1,27324 ou 2,54648 ; entière au-dessus de 64, éteinte sous 32 ; exposant 0,25), lumières lointaines dessinées une fois ; ces seuils sont des réglages d'ombre de classe 1 (12.0) : ils ne se reprennent pas. Proposition : ne donner une carte à une lumière locale que si sa résolution à l'écran le justifie, seuils réglables.
- **EX-19** Proposition : filtrer sans rayon par défaut, par un filtre doux. Dans Trillion3D : 4×4 texels, plan du récepteur reporté et relevé de la moitié de la montée, pénombre du soleil recherchée à l'écran, rayons jitterés optionnels avec débruitage ; choix du mainteneur (écart déclaré), indice. Voir Q-4.
- **EX-20** Proposition : exprimer les biais en mètres ou en texels, jamais en profondeur normalisée (D-2) ; dans Trillion3D, un demi-texel le long de la normale, indice.
- **EX-21** Proposition : une mesure en millisecondes du coût d'ombre, et une ombre indépendante de la distance de la caméra (cas `crate-self-shadow` de D-7, resté ouvert).

**illumination-globale.md**

- **EX-22** Dans Trillion3D : champ de distance par maillage (briques 8³, ±4 voxels, 3 mips), champ global à 4 clipmaps de 128 voxels, cache de surface en atlas 4096² de pages de 128, sondes monde en cascades 4 × 48³, sondes écran (tuile 16 px, 8 adaptatives, octaèdre 8×8, harmoniques d'ordre 3), niveau `ultra` par défaut. C'est l'architecture du moteur de bureau (classe 1, 12.0) : elle ne se reprend pas, niveau `ultra` par défaut compris. Proposition : le design d'illumination globale choisit ses représentations de la scène et ses niveaux par la mesure, et nomme ses notions ; les chiffres de Trillion3D (2,3 à 5,2 ms de sondes écran sur M2 Max) servent de point de comparaison (Q-2, Q-12).
- **EX-23** À peser : mettre à jour la représentation de surface sous un budget par image et par ancienneté. Dans Trillion3D : direct = atlas/32 texels par image, radiosité = atlas/64, 8 lumières par tuile, 16 rayons par sonde de radiosité tous les 4 texels, biais 10 cm, 300 captures par image, page non lue retirée après 256 images ; budgets de classe 1, défauts de la référence (12.0) : ils ne se reprennent pas.
- **EX-24** À peser : n'allouer une sonde monde que là où l'image lit. Dans Trillion3D : pool 16 384, 100 à 350 sondes par image, rendue après 8 images sans lecture, refaite d'un coup quand la couleur du soleil ou du ciel change de plus de 4× ; pool et délais de classe 2 (indices permis), sondes par image de classe 1 (rangées des niveaux, 12.0).
- **EX-25** Dans Trillion3D : historique des sondes écran à quatre mots par pixel (10 images, compteur long à 127 images au repos), filtre spatial en 3 passes pondéré par profondeur et angle ; indices. Proposition : accumuler dans le temps avec un compteur long au repos et filtrer dans l'espace avec des poids de profondeur et d'angle.
- **EX-26** Proposition : réagir au mouvement : l'impact prend la vitesse du placement qui l'éclaire, mise à jour rapide, maintien, pré-flou sur la surface du pixel, filtre d'historique jeune, mémoire courte de luminance, rejet par la normale (D-26, D-27). Dans Trillion3D : maintien 7 images, coupures à 3 bruits sur 2 images et 6 sur 1 ; indices.
- **EX-27** Proposition : n'utiliser que les sondes du côté de la surface, rejeter un rayon qui retrouve sa propre surface dans le fondu, estimer un pixel orphelin par les sondes voisines, ne jamais rendre noir un impact sans carte, traiter un rayon épuisé à poids zéro (D-13, D-28 à D-31).
- **EX-28** Proposition : toute lumière, tout ciel et toute surface émissive arment l'éclairage indirect (D-32).
- **EX-29** Proposition : retirer le changement de jitter de toute lecture d'historique et d'impact d'écran (D-25).
- **EX-30** Dans Trillion3D : chaîne de reflets à sept replis (écran 50 pas épaisseur 4 pixels ; champs par maillage 1,8 m ; champ global 2 000 m ; triangles pour miroirs rugosité ≤ 0,1, 512 boîtes ; écran lointain ; cache de radiance rugosité 0,2 à 0,35 ; environnement). Les valeurs par défaut de la chaîne sont de classe 1 hors écarts déclarés (classe 3, 12.0). Les limites de 512 boîtes et de 256 pas sont des limites du compute web (section 11) : à l'export web. Proposition : un ordre de replis de la plus précise à la moins coûteuse, sans trou, valeurs mesurées en natif ; les rayons matériels sont à peser (Q-2).
- **EX-31** Proposition : un seul chemin de reflet pour tous les lobes (le miroir est la limite à écart nul), sans anneau à la bascule (D-22). Dans Trillion3D : rugosité tracée jusqu'à 0,4, fondu 0,1, biais de lissage 0,1 (écart déclaré, classe 3) ; rugosité et fondu de classe 1 (12.0).
- **EX-32** Dans Trillion3D : 12 images d'historique de reflets, étendues à 96 pour un miroir au repos (8 tours de bruit), écrêtage de voisinage d'échelle 1, filtre bilatéral réservé aux pixels jeunes ou bruyants ; indices. Proposition : débruiter les reflets par accumulation et écrêtage, avec un historique étendu au repos (D-24).
- **EX-33** Proposition : tracer la face avant des transparents, supporter captures de réflexion, cube ambiant et ciel capturé en temps réel. Dans Trillion3D : neuf harmoniques, 2 faces par image ; la capture par tranches vient d'une limite du web (section 11), à l'export web.
- **EX-34** Proposition : occlusion à courte portée dans les sondes (normale cassée aux niveaux hauts) ; l'occlusion ambiante classique seulement quand le rebond est coupé.

**upscaling.md**

- **EX-35** Dans Trillion3D : suréchantillonneur à cinq niveaux (`low` à `max`) aux réglages cités en 6, historique 16 échantillons à l'affichage, 4 en mouvement, résurrection 2 images toutes les 31, remise à zéro sur coupure (100 m ou 75°). Niveaux et réglages : classe 1, repris de la référence (12.0, étude des niveaux de rendu 10.0) ; étiquettes : classe 2. Proposition : un suréchantillonnage temporel à niveaux réglables ; nos noms (DEC-060).
- **EX-36** Proposition : une résolution dynamique sur budget de frame, avec plancher de cadence et retour mesuré. Dans Trillion3D : modes 1, 1/1,5, 1/1,7, 1/2, 1/3, marge 10 %, plancher 30 images par seconde, baisse par seizièmes, retour après 4 s ; la garde et son plancher de 30 images par seconde sont du mainteneur (classe 3) pour une page web : DEC-069 vise bien plus haut pour Desktop (étude des niveaux de rendu, 9.3 et EX-14) ; le mécanisme est de classe 1, les défauts de dix réglages de classe 2 (étude des niveaux de rendu, 10.0).
- **EX-37** Dans Trillion3D : exposition par histogramme de 64 cases (10 % à 90 %, montée 3, descente 1, transition 1,5, plage −10 à +20) sur demi-image, courbe de compensation de 64 échantillons, exposition locale, mode manuel physique ; valeurs de classe 1, reprises du moteur de bureau (12.0) : elles ne se reprennent pas. Proposition : une exposition automatique par histogramme, locale en option, et un mode manuel physique.
- **EX-38** Dans Trillion3D : tonalité filmique cuite en table, bloom à six flous (intensité 0,675), vignette, grain, dither sur indice d'image ; la courbe et le bloom sont de classe 1, défauts de la référence selon les commentaires (12.0). Proposition : une finition (tonalité, bloom, vignette, grain, dither) dont les courbes et teintes sont les nôtres, à régler et à mesurer ; ne pas reprendre les teintes ni la courbe.

**Questions pour les designs**

- **Q-1** (tous) Les noms hérités (cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles) viennent d'un moteur tiers. La règle est tranchée : ce que Trillion3D tient de l'app de référence ne se reprend pas (T3D-10, DEC-037), et nos noms l'emportent (DEC-060). Reste à nommer nos propres notions ; la correspondance se fait à l'export.
- **Q-2** (illumination-globale) La marche de champ global et le parcours de triangles tiendront-ils les 2,3 à 5,2 ms des sondes écran sur M2 Max sans rayons matériels, ou faut-il viser les rayons matériels en premier ?
- **Q-3** (illumination-globale) Les atomiques 64 bits permettent une rastérisation en une passe ; modifient-ils la chaîne d'impact (pages et cache de surface) ?
- **Q-4** (ombres-virtuelles) Quelle valeur de `shadowRayCountDirectional` faut-il par défaut : 0 (filtre doux) ou ≥ 1 ? Le choix de Trillion3D est 0 pour supprimer les dents et le bruit.
- **Q-5** (ombres-virtuelles) La dépendance de l'ombre à la distance caméra (D-7, ouvert) a-t-elle une cause connue côté clipmap, dans le biais ou dans l'invalidation ?
- **Q-6** (renderer) Les 8 buffers de stockage et 16 textures ne s'appliquent plus : quel agencement de liaisons remplace les astuces (proxy dans un seul buffer, front layer en deux passes) ?
- **Q-7** (renderer) Faut-il garder le mécanisme de modules à code différé (famille de code récupérée à la première image) ? Il vient du web ; en natif tout est précompilé.
- **Q-8** (illumination-globale) Quelle précision pour la pré-exposition (demi-flottant) ? Trillion3D Desktop peut-il stocker plus large et garder le clip à 32 256 ?
- **Q-9** (upscaling) Le redémarrage de l'historique des sondes à chaque pas de résolution dynamique (D-37) est-il acceptable ?
- **Q-10** (illumination-globale) Quel oracle de vérité : la moyenne de `facteur²` images (Trillion3D), un traceur de chemins (module `pathTracing`, 2 048 échantillons, 32 rebonds par défaut), ou les deux ?
- **Q-11** (eclairage) Les lumières échantillonnées sont-elles dans le périmètre de P3 ou de P10 ?
- **Q-12** (illumination-globale) **Close** par T3D-5 et DEC-071 : les valeurs à `ultra` sont de classe 1 (repris de l'app de référence, 12.0) ; elles ne sont ni un niveau retenu ni un point de départ, et le design choisit ses niveaux par la mesure sur la machine de référence. Numéro conservé.
- **Q-13** (renderer) Ordre de livraison : Trillion3D a mesuré écran, puis champ de distance et cache, puis sondes (étapes L0 à L6 de sa stratégie : une leçon du mainteneur, classe 3). Le plan de Trillion3D Desktop (P3, P10) a-t-il un ordre propre, et que gagne-t-il à mesurer l'écran d'abord ?

## 13. Limites de l'étude

- [à vérifier] non lus : shaders détaillés des sondes écran, du cache de radiance, de la marche de champ et de la reconstruction des reflets ; résolutions exactes des passes 12 à 14 ; cheveux, nuages, atmosphère, particules ; valeurs des seuils du banc fantôme ; corps de la plupart des 17 772 commits ; historique du dépôt de l'éditeur (417 commits) hors audits ; `bench/dawn/runs` (scénarios, pas de résultats).
- L'historique n'a que deux mois (12 septembre au 16 novembre 2026) ; le premier état du rebond (proxy) a disparu du code et n'est connu que par le journal.
- Le journal d'orchestration (`orchestration/JOURNAL.md`, 6 302 lignes) a été lu par sondage de sections ; ceux des chiffres du rebond qui viennent de machine non calme (charge 21 à 68) ne sont pas des mesures de performance.
- Les noms de la filiation (« référence ») ne sont pas résolus ici : cette fiche ne cite aucun nom interne du moteur tiers.
- **Tests des difficultés.** 30 des 38 difficultés du journal n'ont aucun test relevé (début de la section 9). T3D-4 les exige pour celles qui concernent le natif : ils sont à définir par les designs. D-7 reste ouverte.

**Sources lues** (chemins sous `Trillion3D-Motor/` sauf mention)

- `README.md` : objectifs, budgets fixes, aucune lumière ambiante.
- `AGENTS.md` : règles de travail, machine, mesures isolées.
- `docs/AUDIT-PERF.md` : mesures par passe, pistes sans perte rejetées, compromis visuels.
- `docs/TESTS.md` : organisation des tests, golden de frame.
- `docs/SHADOWS.md` : index des ombres.
- `docs/shadows/one-frame.md` : ordre d'une frame d'ombres.
- `docs/shadows/reading-the-shadow.md` : filtre, pénombre, biais.
- `docs/shadows/pages-and-the-pool.md` : pool de pages.
- `docs/shadows/local-lights-shadow-gates-and-distant-lights.md` : portes, lumières lointaines.
- `docs/shadows/classic-shadow-maps.md` : cascades de repli, biais.
- `docs/shadows/memory.md` : tailles et règles du pool.
- `docs/engine/the-frame-in-order.md` : ordre des passes.
- `docs/engine/direct-lighting.md` : passes éclairées, grille, ombres de contact.
- `docs/engine/surface-cache.md` : cache de surface.
- `docs/engine/light-that-bounces.md` : sondes, rayons, historiques, difficultés.
- `docs/engine/distance-fields.md` : champs de distance.
- `docs/engine/ambient-occlusion.md` : AO.
- `docs/engine/exposure-and-the-display-curve.md` : exposition, pré-exposition, courbe.
- `docs/engine/the-display-finishing.md` : bloom, exposition locale, grain, dither.
- `docs/engine/effect-chain.md` : chaîne d'effets.
- `docs/engine/temporal-antialiasing.md` : suréchantillonneur.
- `docs/engine/fog.md` : brouillard.
- `docs/engine/atmosphere-and-sky-light.md` et sous-dossier (`sky-light.md`, `sky-light-captured-scene.md`) : ciel.
- `docs/engine/transparent-surfaces.md`, `subsurface-scattering.md`, `material-surfaces.md`, `volumetric-lightmap.md` : translucides, peau, matière, lightmap.
- `docs/engine/modules.md` : lu par grep (modules de lumière).
- `docs/format/raytracingbin.md` : fichier de rayons.
- `docs/sdk/lights.md`, `lights/declared-lights.md`, `lights/a-lamps-cone-fall-off-and-share-of-light.md`, `light-shapes.md` : lumières et unités.
- `docs/sdk/reservoir-gather-of-the-indirect-light.md`, `ray-traced-sky-light.md`, `path-tracer-and-its-denoiser.md` : variantes et oracle.
- `docs/sdk/lights/translucency-global-illumination-volume.md`, `a-see-through-surface-lit-from-the-translucency-lighting-vol.md`, `single-layer-water.md`, `sorted-translucency.md`, `sampled-lighting-guide-filter.md` : translucides, eau, lumières échantillonnées.
- `docs/sdk/captures-and-image-checks.md` : mode de référence.
- `docs/sdk/canvas-camera-and-teardown/ambient-cubemap-and-reflection-captures.md`, `render-scale-and-frame-rate.md` : cube ambiant, captures, résolution dynamique.
- `packages/sdk-core/src/runtime/settingFamilies.ts`, `renderSettings.ts`, `qualityLevels.ts`, `qualityNames.ts` : registre et niveaux.
- `packages/sdk-core/src/contracts/reflectionLevels.ts`, `reflectionOptions.ts`, `volumetricFogOptions.ts`, `materialAbi.ts` : réflexions, brouillard, niveau d'anticrénelage.
- `packages/sdk-core/src/bounce/screenProbeLevels.ts`, `screenProbeOptions.ts` : niveaux et réglages des sondes.
- `packages/sdk-core/src/scene/light/contracts.ts` : grille de lumières, disque solaire.
- `packages/sdk-browser/src/session/world/settings.ts` : registre du monde.
- `packages/sdk-browser/src/diagnostic/time/stage/passLabels.ts` : étiquettes de passes.
- `packages/sdk-browser/src/lighting/standardLighting.ts`, `lighting/deferred/indirectPassWgsl.ts`, `lighting/reflections/constants.ts`, `lighting/shadows/vsm/constants.ts` : shaders et constantes.
- `packages/sdk-browser/src/post/taa/levels.ts` : niveaux de suréchantillonnage.
- `bench/dawn/ghost/thresholds.ts`, `flicker.ts`, `disocclusion.ts` : banc fantôme.
- `bench/dawn/parity/metrics.ts`, `bench/dawn/model/lightingPasses.ts`, `passConstants.ts` : parité et modèle de coût.
- `tests/gpu/bounce/bounce-under-jitter.gpu.ts`, `still-bounce-under-jitter.gpu.ts`, `mesh-probes.gpu.ts` : preuves du rebond.
- `tests/gpu/reflections/reflection-under-jitter.gpu.ts`, `sphere-staircase.gpu.ts`, `coverage.gpu.ts`, `glass.gpu.ts`, `body.gpu.ts` : preuves des reflets.
- `tests/gpu/vsm/glass-contact.gpu.ts`, `animated-caster-trails.gpu.ts`, `crate-self-shadow.gpu.ts` : preuves d'ombres.
- `git log` et `git show` (lecture seule) : messages et corps de commits, `orchestration/JOURNAL.md` (état du 15 sept.), `docs/LIGHTING_STRATEGY.md` (commit 861769bed4).
- `Trillion3D-Editor/docs/fr/audit-performances.md`, `audit-materiaux.md`, `ecarts-moteur.md` : audits de l'éditeur, constat d'ombre ouverte.
- `Trillion3D-Site/site/examples/chase/look.ts` : exemple de scène (soleil à 7° d'élévation, brouillard et ombres du soleil).
- `AGENTS.md` et `docs/specs/P10-rendu-avance/000-presentation-du-chantier/001-chantier-rendu-avance.md` (début) de Trillion3D Desktop : contexte. `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/001-chantier-renderer.md` n'a pas été lu en détail.
