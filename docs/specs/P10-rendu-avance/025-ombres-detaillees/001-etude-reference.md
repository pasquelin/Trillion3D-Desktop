# Spec — Ombres virtuelles (Virtual Shadow Maps)

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules de l'app de référence parcourus** | Renderer, RenderCore, Engine (lumières, primitives, réglages projet), shaders du renderer |
| **Design associé** | `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit les Virtual Shadow Maps (VSM) : une carte d'ombre virtuelle de très grande résolution par lumière, découpée en pages allouées à la demande dans un pool physique, avec un cache de pages entre frames.

Elle couvre : le modèle de pages et de table de pages ; les niveaux emboîtés (clipmaps) des lumières directionnelles et les cartes à mips des lumières locales ; le marquage des pages à partir de ce que la caméra voit ; l'allocation et le dépassement du pool ; le cache et ses invalidations (séparation statique / dynamique) ; le rendu des pages (géométrie virtualisée en multi-vues, géométrie classique, HZB par page) ; la projection sur l'écran en une passe, le filtrage et les pénombres ; la régulation de charge ; les coûts et les défauts, en particulier le coût quand rien ne bouge.

Elle laisse à d'autres specs :
- les internes de la géométrie virtualisée (la géométrie virtualisée de l'app de référence : hiérarchie de grappes, rastérisation, streaming) : spec `geometrie-virtualisee`. Ici, la géométrie virtualisée de l'app de référence est vu comme un client qui reçoit des vues et écrit de la profondeur dans le pool ;
- l'éclairage clusterisé, la grille de lumières et le calcul de l'éclairage direct : spec `renderer-shading-et-eclairage`. Ici, la grille de lumières est une entrée ;
- le render graph (RDG), le RHI, le GPU Scene : specs `render-graph`, `rhi`. Ici, ils sont des fondations ;
- les autres méthodes d'ombre (cartes d'ombre classiques en cascades, champs de distance, lancer de rayons matériel) et leur choix par lumière.

Hors cible : consoles, mobiles, rendu direct (forward) où les VSM ne sont pas supportées, multi-GPU, VR. Le mode « distant préfiltré » est expérimental et désactivé par défaut ; il n'est cité que pour mémoire.

## 2. Rôle du système

Les VSM fournissent l'ombrage direct de toute la scène avec une résolution d'ombre quasi constante en espace écran, sans réglage de résolution ni de cascades par l'artiste. Le reste du moteur en dépend pour : le masque d'ombre des lumières directionnelles et locales, le brouillard volumétrique et les volumes de lumière translucides (qui consomment des pages grossières), les surfaces translucides et l'eau en couche simple, les cheveux, et l'éclairage à très grand nombre de lumières de l'app de référence quand il choisit les VSM comme méthode d'occultation.

Responsabilités, formulées comme des verbes :

1. Maintenir, par lumière, un espace d'adressage virtuel d'ombre de 16 384 × 16 384 texels, jamais alloué en entier.
2. Déterminer, chaque frame, quelles pages de cet espace sont nécessaires pour ombrer les pixels visibles.
3. Allouer ces pages dans un pool physique de taille fixe, en réutilisant celles déjà rendues.
4. Décider, par page, ce qui est encore valide : séparer le contenu statique du dynamique et invalider ce qui a changé.
5. Faire rendre les pages manquantes ou invalidées par la géométrie virtualisée de l'app de référence et par la géométrie classique, en multi-vues.
6. Maintenir une hiérarchie de profondeur (HZB) par page pour le culling d'occultation.
7. Projeter les ombres sur l'écran en une passe pour toutes les lumières locales, avec pénombre par lancer de rayons dans la carte d'ombre.
8. Réguler sa propre charge (mémoire et temps) en baissant la résolution quand le pool ou le budget est dépassé.
9. Exposer des statistiques, des alertes de dépassement et des modes de visualisation.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|---|---|---|
| Virtual Shadow Map | Carte d'ombre virtuelle | Espace d'adressage d'ombre 16k × 16k par lumière (par face pour les points), non résident |
| Page | Tuile de 128 × 128 texels | Unité d'allocation, de rendu, de cache, d'invalidation |
| Table de pages | Table d'indirection virtuel → physique | Une zone de 128 × 192 entrées par carte (niveau 0 et mips côte à côte) |
| Pool de pages physiques | Atlas de profondeur résident | Tableau de 2 couches : statique et dynamique ; format 32 bits par texel |
| Clipmap | Niveaux emboîtés pour lumière directionnelle | Chaque niveau double le rayon couvert ; centrés sur la caméra, calés sur la grille de pages |
| Niveau de mip (lumières locales) | Pyramide de résolutions d'une carte de lumière locale | 8 niveaux, choisis par pixel selon l'empreinte écran |
| Pages grossières | Pages basse résolution toujours demandées | Donnent une ombre partout, même sans pixel visible |
| Lumière distante | Lumière locale ne tenant que sur une page | Carte « une page par face », rendue une fois puis mise en cache |
| Cache de pages | Réutilisation du contenu d'une page d'une frame à l'autre | Statique et dynamique cachés séparément |
| Invalidation | Marquage d'une page comme périmée | Déclenchée par déplacement, ajout, retrait, déformation |
| HZB | Hiérarchie de profondeur | Ici par page ; sert au culling en deux passes et au test d'invalidation |
| Masque de récepteurs | Grille 8 × 8 par page indiquant où se trouvent des pixels récepteurs | Permet de ne rendre que ce qui sert |
| La géométrie virtualisée de l'app de référence | Géométrie virtualisée | Rend en multi-vues dans le pool |
| Lancer de rayons dans la carte d'ombre | Pénombre par rayons échantillonnant la carte | Rayons dirigés vers le disque de la source lumineuse |
| Projection en une passe | Calcul du masque de toutes les lumières locales dans une seule passe plein écran | Facteurs empaquetés par pixel |
| L'éclairage à très grand nombre de lumières de l'app de référence | Éclairage stochastique de nombreuses lumières | Peut piloter le marquage de pages |

## 4. Flux de bout en bout

### 4.1 Flux principal : une frame avec caméra mobile et scène partiellement animée

Toutes les étapes se passent dans le graphe de rendu de la frame ; les décisions sont prises sur le GPU, la préparation des lumières et des données de projection sur le thread de rendu.

1. **Mise à jour de la scène (thread de rendu, avant le rendu).** Les changements de primitives (déplacement, ajout, retrait) et de lumières sont collectés. Pour chaque primitive projetant une ombre dynamique, les instances touchées sont mises en file d'invalidation : une première fournée avant la mise à jour du GPU Scene (pour les retraits et les anciennes positions), une seconde après (ajouts et nouvelles positions). Les lumières retirées purgent leurs entrées de cache.
2. **Initialisation du tableau de VSM (début de rendu).** Si les VSM sont actives (réglage projet, support plateforme, ombres dynamiques actives, pas de superposition lancer de rayons), on fixe tous les paramètres globaux de la frame (rayons, biais, seuils) et la géométrie du pool : largeur en pages puissance de deux, hauteur selon le nombre maximal de pages demandé. Un pool de taille ou de réglage différent est recréé et le cache est jeté.
3. **Préparation par lumière (thread de rendu).** Pour chaque lumière dotée d'ombre : les lumières directionnelles reçoivent un clipmap par vue (niveaux 6 à 22 par défaut, soit 17 cartes) ; les lumières locales reçoivent une carte (projecteur) ou six (point, rect). Chaque lumière retrouve ou crée une entrée de cache. Le calcul de clé de cache (direction et premier niveau pour le clipmap ; transformation monde → lumière, translation et drapeau « distant » pour une locale) détecte un changement ; un changement invalide la lumière entière. Les identifiants de cartes sont attribués dans un ordre imposé : cartes mono-page (8192 emplacements réservés), puis directionnelles, puis locales complètes, puis lumières non référencées cette frame.
4. **Marquage des pages (GPU, après la préparation de profondeur).** Une passe par vue lit la profondeur (et les normales) un pixel sur quatre par défaut (pas de 2 × 2) ; pour chaque pixel valide elle demande, dans chaque lumière directionnelle, la page du niveau de clipmap qui correspond à sa distance, et, pour chaque lumière locale de sa cellule de la grille de lumières, la page du mip correspondant à l'empreinte du pixel. Une dilatation (fraction de page de 0,05) demande aussi la page voisine en diagonale, avec une alternance par pixel. Les pixels dos à la lumière, les pixels de premier personnage (pour son propre clipmap), les pixels flous en profondeur de champ (jusqu'à un mip de moins) sont filtrés ou rétrogradés. L'eau en couche simple, la couche avant des translucides (en haute qualité) et les cheveux ont leurs propres entrées. Une passe distincte marque les pages grossières. Les pages demandées sont écrites dans une texture de drapeaux de requêtes, jamais allouées à ce stade.
5. **Allocation (GPU).** Pour chaque page physique de la frame précédente : si elle a été redemandée, elle est conservée (avec son identité décalée si la carte a été panoramiquée) et ses drapeaux de cache sont mis à jour ; sinon elle reste dans l'ordre d'âge (LRU), jusqu'à 1000 frames sans demande. Les pages libres ou vidées sont empaquetées. Puis les pages demandées mais non mappées reçoivent une page libre prise en fin de liste (les pages vides passent avant les pages cachées valides). Une hiérarchie de drapeaux de pages (un OU binaire par mip) et une propagation des mips mappés permettent ensuite de retrouver en lecture constante le mip mappé le plus fin autour de n'importe quel texel.
6. **Initialisation des pages (GPU).** Les pages dont la couche statique est périmée sont effacées. Les pages dont seule la couche dynamique est périmée sont initialisées en recopiant la couche statique. Les pages entièrement valides, ou appartenant à une lumière non référencée, ne sont pas touchées.
7. **Culling et rendu (GPU).** Les vues de la géométrie virtualisée de l'app de référence (une par niveau de clipmap, par face, et un jeu de vues dérivées par mip pour les locales) sont regroupées, compactées (les vues sans page à rendre disparaissent), puis rendues par la géométrie virtualisée de l'app de référence en un ou plusieurs passes si le nombre de vues dépasse la limite par passe. La géométrie virtualisée de l'app de référence écrit la profondeur directement dans le pool. La géométrie non-la géométrie virtualisée de l'app de référence suit un chemin séparé : une passe de culling GPU par page (avec HZB de la frame précédente) émet des listes d'instances avec leur page cible, puis un dessin indirect groupé écrit dans le pool.
8. **Post-traitement des pages (GPU).** Les pages dont la couche statique a reçu de la géométrie sont fusionnées dans la couche dynamique. Les drapeaux « sale » sont consommés. La HZB est reconstruite uniquement pour les pages sales.
9. **Projection (GPU, en une passe).** Pour chaque pixel et chaque lumière locale de sa cellule (jusqu'à 16 par défaut), on lance plusieurs rayons vers la source dans la carte d'ombre ; le facteur d'ombre est empaqueté sur 4 bits par lumière dans une texture de masques. Les lumières directionnelles sont projetées séparément, une passe par lumière et par vue, puis composées. Le masque est lu par l'éclairage clusterisé.
10. **Fin de frame.** Les tables de pages, les drapeaux, les listes de pages physiques, les données de projection sont extraits comme état persistant de la frame suivante. Une petite tâche GPU renvoie au CPU un message de statut (pages libres, débordements) ; le CPU en tire un biais global de résolution appliqué à une frame ultérieure.

### 4.2 Flux « rien ne change » : caméra, lumière et objets immobiles

La couche statique et la couche dynamique de chaque page restent valides : la géométrie n'est ni culling ni rendue, les pages sont réutilisées telles quelles. Mais les étapes 2, 3, 4 et 5 sont rejouées en entier à chaque frame (voir sections 10 et 11) : tables effacées, requêtes recalculées depuis la profondeur, allocation rejouée, hiérarchie de drapeaux reconstruite, projection complète avec bruit changeant. Le cache évite le rendu des pages, pas la gestion des pages ni la projection.

### 4.3 Flux d'erreur : dépassement du pool

Si les requêtes dépassent le pool, les dernières demandes servies n'obtiennent pas de page physique. L'entrée de table reste vide ; à la lecture, on retombe sur un mip plus grossier s'il existe (c'est pourquoi les pages grossières sont toujours demandées), sinon la zone est considérée éclairée. Un indicateur de dépassement est renvoyé au CPU ; un avertissement est journalisé et affiché à l'écran en développement.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|---|---|---|---|---|
| entrée | Profondeur, normales, modèle de matériau du rendu opaque ; profondeur de l'eau, de la couche avant translucide, des cheveux | Préparation de profondeur, base pass | Chaque frame, par vue | Sert au marquage ; la frame courante est requise |
| entrée | Grille de lumières clusterisée par vue | Éclairage clusterisé | Chaque frame, par vue | Élaguée aux seules lumières dotées de VSM, lumières distantes triées en fin |
| entrée | Lumières : type, direction, rayon, rayon de source, mobilité, biais de résolution par lumière | Scène | Chaque frame | Les lumières stationnaires sont traitées comme mobiles quand les VSM sont actives |
| entrée | Primitives : transformation, limites, WPO, déformation, mode d'invalidation d'ombre, instances | GPU Scene | À chaque changement | Détermine statique / dynamique et les invalidations |
| entrée | Matrices de vue, résolution, profondeur de champ | Vues | Chaque frame | Influe sur niveau de clipmap, mip et biais |
| entrée | Réglages : pool, biais, rayons, seuils, activations | Réglage projet, scalabilité, console | Chaque frame | Lus chaque frame ; certains changements jettent le cache |
| entrée | HZB de la frame précédente, états de pages | Cache persistant | Chaque frame | Culling en deux passes |
| sortie | Pool de profondeur, table de pages, drapeaux de pages | Éclairage, brouillard volumétrique, translucides, eau | Chaque frame | Lisibles pour échantillonner en n'importe quel point |
| sortie | Masque d'ombre empaqueté (lumières locales) et masque par lumière directionnelle | Éclairage clusterisé | Chaque frame, par vue | 4 bits par lumière, jusqu'à 16 lumières par pixel par défaut |
| sortie | Demandes de rendu à la géométrie virtualisée de l'app de référence : vues, flags de cache | La géométrie virtualisée de l'app de référence | Chaque frame | Multi-vues, parfois multipasse |
| sortie | Demandes de rendu non-la géométrie virtualisée de l'app de référence : listes d'instances par page | Mesh drawing | Chaque frame | Culling GPU par page |
| sortie | Message de statut (pages libres, débordement) | CPU | Chaque frame, asynchrone | Pilote le biais global |
| sortie | Statistiques, visualisations, alertes | Outils | À la demande | Voir section 16 |

Contrat attendu par les autres systèmes : après l'étape de rendu des pages, n'importe quel shader peut, pour une position monde et une lumière, retrouver la page mappée de meilleure résolution et lire la profondeur ; une absence de page est un cas normal, à traiter (éclairé ou repli grossier).

## 6. Modèle d'exécution

**Threads.** Le thread de rendu prépare les lumières, les entrées de cache, les données de projection (téléversement groupé), les vues de la géométrie virtualisée de l'app de référence, le culling hiérarchique CPU des primitives non-la géométrie virtualisée de l'app de référence, et reçoit les messages de statut. Des tâches de préparation (setup tasks) construisent les tableaux de vues. Presque tout le reste est du travail GPU décrit en passes de calcul dans le render graph : marquage, allocation, initialisation, culling, rendu, fusion, HZB, projection.

**Propriété des données.** L'état persistant (pool, table de pages, drapeaux, listes de pages, données de projection, HZB, état par instance et par vue) appartient à une extension de scène qui survit aux frames ; le tableau de VSM, lui, est recréé chaque frame et importe des références. Les entrées de cache par lumière sont partagées entre le thread de rendu et le résultat des passes GPU via des identifiants remappés (un tableau « prochaine frame » traduit les anciens identifiants vers les nouveaux, ce qui permet de réallouer les identifiants chaque frame).

**Synchronisations.**
- Les accès à l'état d'activité des lumières (facteur de mobilité) attendent la tâche de mise à jour des lumières de la scène.
- Le marquage dépend de la profondeur de la frame ; le rendu des ombres dépend du marquage et de l'allocation ; la projection dépend du rendu. Dépendances strictes dans la frame, sans recouvrement possible entre marquage et rendu.
- Le culling hiérarchique CPU non-la géométrie virtualisée de l'app de référence attend la préparation de chaque contexte de culling avant l'émission.
- La boucle de régulation de charge est asynchrone : le résultat GPU (pages libres) revient au CPU avec retard et modifie le biais de résolution des frames suivantes.
- Plusieurs passes de mise à jour sont ordonnées par dépendance de ressources (marquage grossier avant marquage par pixel, car l'un surécrit l'autre sans atomique).

**Ordre dans une frame.** Mise à jour de scène et invalidations → initialisation → préparation des lumières et clipmaps → profondeur → marquage → allocation et initialisation → rendu de la géométrie virtualisée de l'app de référence et non-la géométrie virtualisée de l'app de référence → HZB et fusion → projection → éclairage → extraction de l'état persistant.

**Parallélisme.** Les passes de marquage de plusieurs vues et les passes de page management sont indépendantes en principe ; l'implémentation les sérialise partiellement par dépendances de barrières. L'allocation du pool elle-même (empaquetage des pages libres) est une passe à un seul groupe de threads.

## 7. Mémoire

**Pool physique.** Pages de 128 × 128 texels, 32 bits par texel, deux couches (statique, dynamique). Par défaut 2048 pages (valeurs de scalabilité lues : 512, 512, 2048, 4096, 8192 du plus bas au plus haut niveau). Par calcul de lecture : environ 128 Mio par couche à 2048 pages, soit environ 256 Mio avec les deux couches, plus une troisième couche en visualisation du recouvrement. Largeur limitée à la dimension maximale de texture ; hauteur ajustée au nombre de pages ; ligne de pages en puissance de deux pour des calculs par masque. Le pool est alloué, par défaut, comme ressource réservée (plusieurs petites allocations physiques, pour limiter la fragmentation de la mémoire vidéo) à condition que la RHI déclare cette capacité ; sinon, une seule grande allocation contiguë. Sur Metal, le backend lu ne déclare pas la capacité de ressources réservées et n'en contient aucune trace : le pool y est donc une allocation unique contiguë (environ 256 Mio au défaut). Conséquence : le gain de fragmentation visé n'existe pas sur la machine de référence, et tout changement de taille recrée la grande allocation d'un bloc (CL-3).

**HZB physique.** Moitié de la dimension du pool dans chaque axe (arrondie à la puissance de deux) ; une deuxième HZB pour le dynamique est facultative (désactivée par défaut).

**Tables par carte.** Chaque carte « complète » possède, par structure, environ 100 Kio : table de pages (32 bits par entrée), drapeaux de pages avec mips (6 bits par mip hiérarchique), drapeaux de requêtes ; soit de l'ordre de 300 Kio par carte complète (calcul de lecture). Un point lumineux compte six cartes. Les masques de récepteurs, quand ils sont actifs, ajoutent une texture quatre fois plus grande. Les tampons de rectangles de pages bornent, par carte et par mip, la zone occupée.

**Données de projection.** Environ 370 octets par carte (matrices, flags, biais, clipmap). Le tampon est créé chaque frame à la taille du nombre total d'emplacements, emplacements mono-page réservés inclus, et rempli par téléversement épars. Les tableaux CPU de préparation utilisent des arènes par frame.

**Tampons transitoires, dimensionnés au pire cas.** Pour le culling non-la géométrie virtualisée de l'app de référence : nombre d'instances × nombre de vues × nombre de mips, plafonné à 128 millions d'entrées (1,5 Gio de références à 12 octets). File d'invalidation GPU : nombre d'instances × nombre de vues. Tampon d'état par instance : 2 bits par instance et par vue persistante, remis à zéro à chaque frame pour la partie transitoire.

**Indirections sur le chemin chaud.** Lecture d'une ombre : position → clipmap ou mip → entrée de table (une texture) → adresse physique → texel. Les données de projection sont lues par identifiant dans un tampon d'octets.

## 8. Invariants

- **INV-1.** Une page physique appartient à au plus une page virtuelle à un instant ; une page virtuelle a au plus une page physique par couche.
- **INV-2.** L'ordre des identifiants de cartes est : mono-page, directionnelles, locales complètes, non référencées. Les directionnelles précèdent les locales (dépendance des masques de récepteurs).
- **INV-3.** Une page ne peut être lue pour l'ombre que si elle est marquée valide pour le rendu ; une page mappée mais en cours d'invalidation n'est pas lue.
- **INV-4.** Pour toute page valide d'un mip, la table permet de retrouver le mip mappé le plus fin en une lecture (propagation des mips).
- **INV-5.** Les pages demandées par le marquage la même frame sont soit servies, soit absentes de la table ; jamais à moitié mappées.
- **INV-6.** Une page entièrement valide (statique et dynamique) n'est ni effacée, ni rendue, ni fusionnée.
- **INV-7.** La couche dynamique d'une page contient toujours une copie de la couche statique plus la géométrie dynamique ; la lecture ne consulte que la couche dynamique.
- **INV-8.** Un déplacement d'objet invalide les pages qu'il recouvre avant son rendu dans le nouveau cadre, à la fois à l'ancienne et à la nouvelle position.
- **INV-9.** Le nombre de niveaux d'un clipmap ne change pas sans perte du cache de cette lumière.
- **INV-10.** Les pages d'une lumière non référencée cette frame ne sont ni rendues, ni fusionnées, ni effacées, mais restent allouées et invalidables.
- **INV-11.** La décision de WPO autorisé pour un niveau de clipmap doit rester constante dans le temps ; tout changement doit produire une invalidation, sinon des invalidations manquées apparaissent.

## 9. Cas limites et pièges

- **CL-1. Dépassement du pool.** Quand plus aucune page libre n'est disponible, les demandes restantes ne sont pas servies. L'ordre de service est celui de l'itération par carte et par mip dans la passe d'allocation, sans priorité d'importance visuelle. Piège : manque d'ombre arbitraire et instable ; seule la boucle de biais global atténue, avec retard (voir CL-2).
- **CL-2. Boucle de régulation retardée.** Un biais global de résolution se rapproche d'une cible par fractions de l'écart : vite quand le pool déborde, lentement et seulement après un délai quand il se vide. Un niveau de biais en plus divise en principe l'allocation par deux. La cible vient d'une occupation du pool rapportée par un message d'état du GPU, qui arrive donc avec retard. Valeurs : seuil d'occupation de 85 %, fraction de l'écart parcourue par message de 0,5 au-dessus du seuil et de 0,1 en dessous, délai de 10 frames depuis le dernier dépassement avant toute remontée de résolution, plafond du biais de 2 niveaux. Les deux fractions et le délai sont des constantes du code, sans réglage. Le seuil et le plafond sont des réglages dont le défaut est dans le code ; la configuration livrée ne les surcharge pas. Les fractions 0,5 et 0,1 ne sont pas des pas de biais par frame : le gain réel dépend aussi du retard du message. Piège : la cible est calculée sur un biais ancien alors que le biais courant a déjà bougé ; avec le retard, cela peut produire des oscillations de résolution visibles [latence exacte et stabilité réelle : à vérifier].
- **CL-3. Changement de taille de pool.** Toute modification de taille, de nombre de couches ou de mode de mémoire recrée le pool et jette tout le cache, y compris la HZB. Un réglage de scalabilité modifié en jeu provoque donc un pic de rendu.
- **CL-4. Clipmap : plage de profondeur.** Chaque niveau a une plage de profondeur large (1000 fois son rayon). Si la caméra se déplace de sorte que le décalage vertical plus le rayon dépasse 90 % de la plage, le niveau est invalidé en entier. Une plage trop petite provoque des invalidations ; trop grande, des artefacts de précision.
- **CL-5. Clipmap : panoramique.** Le centre de chaque niveau est calé sur une grille de la taille de son rayon ; le décalage en pages est répercuté sur l'identité des pages physiques afin de les garder. Seule la bande qui entre dans la zone demande de nouvelles pages.
- **CL-6. Lumière qui bouge.** Toute modification de la clé (direction du soleil, transformation d'une locale) invalide la lumière entière ; la frame suivante est rendue en mode « sans cache » (plus économique), puis, après une frame immobile, on revient au cache et on reconstruit la couche statique. Une lumière qui bouge une frame sur deux alterne donc deux modes. Le biais de résolution des lumières mobiles est plus grand (par défaut 1 pour les locales, 0 pour la directionnelle) et revient à la normale sur 10 frames.
- **CL-6bis. Lumière distante.** Une lumière locale dont la carte tient sur une page pour toutes les vues devient « distante » : une page par face, rendue une fois puis réputée entièrement en cache. Elle ignore les invalidations d'objets ; elle n'est rafraîchie que par roulement (par défaut une lumière distante par frame, la plus ancienne d'abord). Piège : un objet qui bouge près d'une lumière distante n'est pris en compte qu'au bout de N frames, N étant le nombre de lumières distantes.
- **CL-7. Objet qui devient statique.** Un objet qui a bougé est traité comme dynamique ; après 100 frames sans invalidation, il repasse en statique et provoque une invalidation de la couche statique de toutes les lumières. Piège : pic d'invalidations quand beaucoup d'objets s'arrêtent en même temps.
- **CL-8. Déformation.** Un objet déformable (peau animée, WPO) invalide ses pages même sans déplacement de transformation ; en mode « toujours » il invalide à chaque frame. Un objet passant du statique au dynamique côté GPU (WPO activé par distance) invalide sa couche dynamique seulement. Un objet révélé (non-la géométrie virtualisée de l'app de référence, passé du culling CPU au visible) invalide une fois.
- **CL-9. Géométrie en streaming.** Un changement de niveau de détail de la géométrie virtualisée peut marquer des pages comme à invalider avec un budget par frame (désactivé par défaut) ; le surplus est reporté.
- **CL-10. Pages grossières coûteuses.** Les pages grossières sont très grandes et s'invalident à chaque mouvement dans la scène. Rendre la géométrie classique dedans coûte cher ; des seuils de taille en pixels (16 pour le dynamique classique, 1 pour le statique, 4 pour le dynamique la géométrie virtualisée de l'app de référence) l'écartent. Un mode (par défaut) supprime l'invalidation des pages grossières de lumières locales provoquée par la géométrie dynamique.
- **CL-11. Lumières non référencées.** Une lumière hors champ garde ses pages jusqu'à 10 frames ; elle reçoit un nouvel identifiant à chaque frame, d'où la table de traduction.
- **CL-12. Dépassement du nombre de lumières par pixel.** Au-delà de 16 lumières par pixel, la projection en une passe n'a plus de place ; pour les lumières supplémentaires, un échantillon unique (ombre dure, biais statique fixe) est lu à la place. L'indicateur de dépassement est levé.
- **CL-13. Nombre de vues de la géométrie virtualisée de l'app de référence.** Chaque carte de lumière locale consomme 8 vues (une par mip) par face ; au-delà de la limite par passe, le rendu est coupé en plusieurs passes, ce qui multiplie les passes de culling.
- **CL-14. Masque de récepteurs.** Activé par défaut pour la lumière directionnelle : la couche dynamique de ses pages est alors toujours considérée périmée (la page peut être incomplète). Le contenu dynamique est donc recopié, redessiné et sa HZB reconstruite pour toute page qui en contient (voir VSM-F3).
- **CL-15. Support plateforme.** Les VSM exigent la prise en charge de la géométrie virtualisée, y compris des atomiques 64 bits, et ne sont pas disponibles en rendu direct. Sur Metal, elles sont donc disponibles exactement dans les conditions de la géométrie virtualisée : niveau de shader le plus récent, soit un GPU Apple de la génération du M2 ou plus récent et macOS 15 au minimum (voir la spec de la géométrie virtualisée) ; le niveau précédent de Metal les perd.
- **CL-16. Bruit de pénombre.** Les rayons utilisent un bruit bleu dont l'indice varie à chaque frame ; l'image brute est bruitée et converge par accumulation temporelle en aval. Les facteurs fractionnaires reçoivent un petit dither pour casser la quantification.
- **CL-17. Ce qui invalide le cache d'une lumière locale (lu le 2026-12-05).** La clé de cache ne contient que la matrice monde vers lumière issue de l'initialiseur d'ombre projetée, la translation de pré-ombre et le drapeau « distante ». Le rayon de la lumière n'y est pas : il est fourni à part, et ne sert qu'à décider quels objets mobiles peuvent invalider les pages de cette lumière (un objet hors du rayon plus son propre rayon est écarté, sauf si la lumière est d'étendue infinie). Un changement de rayon seul n'invalide donc pas le cache, sauf si le rayon entre dans la matrice de projection d'ombre, ce que la lecture n'a pas établi `[à vérifier]` ; le cas où une lumière grandit sur place est à tester. Un changement de couleur ou d'intensité n'invalide rien. La bascule entre cache et absence de cache (« transition ») force toujours une invalidation, et le basculement du masque de récepteurs aussi.
- **CL-18. Masque de récepteurs : ce qu'il fait réellement (lu le 2026-12-05).** Pendant le marquage des pages à partir des pixels visibles, chaque pixel dont le rectangle d'empreinte touche une page met à jour un masque de 8 sur 8 cases par page (stocké en sous-masques de 4 sur 4 dans des entiers de 32 bits, par une opération atomique de « ou ») ; une chaîne de réductions construit le masque pour tous les mips. À l'étape de **construction des commandes de dessin par page** (géométrie non virtualisée), un objet n'est retenu pour une page que si son rectangle recouvre au moins une page valide et, quand le masque est actif, au moins une case marquée : les casters dont l'empreinte tombe dans une case non vue sont écartés. C'est donc un filtre de dessin de la géométrie classique ; il est actif par défaut pour la lumière directionnelle et éteint pour les lumières locales, et le recouvrement des pages par la géométrie virtualisée (la géométrie virtualisée de l'app de référence) ne passe pas par ce masque dans le code lu `[à vérifier]`.

## 10. Coûts observés

Constats de lecture, pas mesures. « Passe » désigne un travail GPU de la frame, sauf mention.

| Coût | Nature | Quand | Passe à l'échelle avec |
|---|---|---|---|
| Effacement des tables (requêtes, table, drapeaux, masques) | travail inutile | Chaque frame | Nombre de cartes complètes (≈ 100 Kio chacune) |
| Passes par page (effacement, allocation, propagation des mips) | travail inutile | Chaque frame | Nombre d'entrées de tables de toutes les cartes : ≈ 21 800 par carte locale à 8 mips, ≈ 16 400 par niveau de clipmap (≈ 278 000 pour 17 niveaux), indépendamment de l'occupation |
| Marquage depuis la profondeur | travail inutile à caméra fixe | Chaque frame, par vue | Pixels / 4 × lumières par cellule de la grille |
| Marquage des pages grossières | travail inutile | Chaque frame | Nombre de cartes |
| Élagage de la grille de lumières | travail inutile | Chaque frame, par vue | Cellules de la grille |
| Passes d'allocation du pool (une passe à un seul groupe) | indirection / sérialisation | Chaque frame | Pages du pool |
| Recopie statique → dynamique et effacement | travail GPU | Page invalidée | Pages invalidées × 64 Kio lues et écrites par couche |
| Rendu la géométrie virtualisée de l'app de référence multi-vues | travail GPU | Pages invalides | Pages invalides × géométrie ; 8 vues par face de lumière locale |
| Rendu non-la géométrie virtualisée de l'app de référence : listes d'instances CPU et culling GPU par page | allocation, thread | Chaque frame, par lumière non distante | Primitives dans le rayon de chaque lumière × mips/niveaux ; sans culling CPU utile pour les clipmaps |
| Itération CPU sur la liste d'interactions de chaque lumière locale | thread | Chaque frame, lumières non entièrement en cache | Lumières × primitives en interaction |
| Invalidation par instance | travail GPU | Instances déplacées ou déformantes | Instances × cartes touchées ; un clipmap compte 17 cartes |
| Mise à jour de l'état par instance et par vue | travail GPU | Chaque frame | Instances / 32 par vue ; tampon de file en instances × vues |
| Scan des primitives dynamiques | thread | Chaque frame | Primitives classées dynamiques |
| Reconstruction de HZB | travail GPU | Pages sales | Pages sales ; sélection sur tout le pool |
| Projection avec rayons | travail GPU | Chaque frame, par vue | Pixels × lumières par pixel × rayons × échantillons ; 7 rayons de 8 échantillons par défaut |
| Fusion statique → dynamique | travail GPU | Pages dont le statique a changé | Pages touchées |
| Téléversement des données de projection | allocation, copie | Chaque frame | Nombre de cartes |
| Attente de la mise à jour des lumières | verrou / attente | Accès au facteur de mobilité | Nombre de lumières mobiles |
| Statistiques | travail inutile | Chaque frame même désactivées (effacement du tampon) | Constant |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| VSM-F1 | La gestion des pages ne dépend pas de l'occupation | Effacement des tables, dispatch par page sur toutes les entrées de tous les niveaux, allocation, hiérarchie de drapeaux, propagation des mips, refaits chaque frame | Coût de base proportionnel au nombre de cartes et à la taille des tables ; une scène totalement immobile continue de payer, et ce coût croît avec le nombre de lumières locales avant tout rendu de géométrie | D16 | haute |
| VSM-F2 | Marquage reconstruit chaque frame sans réutilisation | Lecture de la profondeur et boucle sur les lumières de la cellule, chaque frame, pour chaque vue, même caméra et scène identiques | Coût en pixels × lumières à image fixe ; ne peut pas être sauté pour une frame inchangée (éditeur, pause) | D16 | haute |
| VSM-F3 | Dynamique des pages directionnelles invalidé en permanence par défaut | Le masque de récepteurs, actif par défaut pour le soleil, force le dynamique à « périmé » chaque frame | Toute page contenant du dynamique est recopiée depuis le statique, redessinée, sa HZB reconstruite, chaque frame, même sans mouvement | D16 | moyenne |
| VSM-F4 | Machinerie d'invalidation active chaque frame | État par instance et par vue mis à jour sur tout le jeu d'instances ; tampon de file de taille pire cas ; double passe d'invalidation avant/après GPU Scene ; scan de tous les objets dynamiques | Coût ∝ instances et vues même sans déplacement ; mémoire transitoire pire cas chaque frame | D16, D4 | moyenne |
| VSM-F5 | Chemin non-la géométrie virtualisée de l'app de référence piloté par le CPU, par lumière | Parcours des listes d'interactions par lumière locale, construction de commandes de dessin par lumière, culling CPU quasi nul pour les clipmaps ; culling GPU par page seulement ensuite | Coût CPU et GPU ∝ lumières × casters ; pages grossières trop chères pour le non-la géométrie virtualisée de l'app de référence, d'où des seuils et options de contournement | D7 | haute |
| VSM-F6 | Tampons transitoires dimensionnés au pire cas | Instances × vues × mips (plafond 128 M entrées), file d'invalidation instances × vues, données de projection dimensionnées sur 8192 emplacements mono-page réservés | Pression mémoire et allocations de grande taille à chaque frame | D4 | moyenne |
| VSM-F7 | Dépassement du pool sans priorité | Allocation dans l'ordre d'itération ; régulation par biais global via message asynchrone | Manque d'ombre arbitraire à la saturation, oscillations de résolution, retard de plusieurs frames | hors liste | haute |
| VSM-F8 | Lumières distantes sourdes aux invalidations | Les lumières « entièrement en cache » ignorent les invalidations ; rafraîchissement par roulement d'une lumière par frame | Ombres périmées jusqu'à N frames près d'objets mobiles | hors liste | moyenne |
| VSM-F9 | Perte totale du cache sur changement de pool ou de réglage structurel | Pool, HZB et tables recréés ; clipmap recréé si le nombre de niveaux change | Pics de rendu lors de changements de scalabilité ou de réglages, y compris en jeu | hors liste | moyenne |
| VSM-F10 | Masque d'ombre quantifié à 4 bits par lumière, 16 lumières par pixel | Empaquetage sur 64 bits par pixel ; repli sur un échantillon unique avec biais statique | Banding de pénombre atténué par dither ; lumières au-delà de 16 sans pénombre | hors liste | basse |
| VSM-F11 | Résultat non déterministe et recalculé à chaque frame | Rayons stochastiques, bruit bleu dépendant de l'indice de frame | Une image seule est bruitée ; pas de réutilisation du masque d'une frame sur l'autre ; coût constant même à l'arrêt | D16 | moyenne |
| VSM-F12 | Régulation de charge non maîtrisée | Heuristique de coût à coefficients fixes sur le nombre de grappes de la géométrie virtualisée de l'app de référence, expérimentale et désactivée par défaut | Pas de garantie de budget de temps ; la mémoire seule est régulée | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Identifiants de cartes réalloués chaque frame** avec table de traduction « avant → après » : complexité et passes GPU ajoutées pour garder des pages au travers de la réallocation. La raison est l'ordre imposé des identifiants.
- **Éclatement des identifiants en trois familles** (mono-page, directionnelles, locales) avec une réservation fixe de 8192 emplacements : limite dure sur les lumières distantes.
- **Deux modes de cache pour une même lumière** (avec cache, sans cache) avec bascule coûteuse : un changement de mode invalide tout.
- **Classification statique / dynamique par hystérésis de 100 frames** : retard et pic d'invalidations au retour en statique.
- **Lumière distante qui ignore le monde** jusqu'au roulement.
- **Réglages lus par frame à de nombreux endroits**, y compris certains qui jettent le cache : pas de transaction de changement de réglage.
- **Masques de récepteurs activés par défaut pour le soleil** avec le coût F3 : un réglage de performance devenu un coût permanent.
- **Clipmaps dépendants de la vue** : un clipmap par vue et par lumière directionnelle ; en écran partagé le cache est dupliqué.
- **Limites matérielles de conception codées en dur** : 128 × 128 par page, 8 mips, 16 lumières par pixel, nombre de vues par passe de la géométrie virtualisée de l'app de référence.
- **Dépendance dure à la géométrie virtualisée de l'app de référence et aux atomiques 64 bits** : toute plateforme sans eux perd les VSM.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Pages à la demande** : les ombres de très haute résolution ne coûtent que ce qui est vu ; une résolution quasi constante en espace écran sans réglage artiste.
- **Séparation statique / dynamique** avec fusion : le coût du dynamique ne force pas à redessiner le statique.
- **Cache par page** avec invalidation fine par instance : boîte englobante → rectangles de pages par mip, test de HZB pour ignorer l'occulté, culling de distance pour les locales.
- **Hiérarchie de drapeaux et propagation des mips** : repli sur le mip mappé le plus fin en lecture constante ; pages grossières toujours demandées.
- **Allocation LRU** : réutilisation des pages les plus anciennes, pages vides prioritaires.
- **Clipmaps calés sur la grille** : le déplacement de la caméra décale l'identité des pages au lieu de les perdre ; garde en profondeur.
- **Mode lumière distante** : une page par face, rendue une fois.
- **Culling en deux passes par HZB de page** et HZB reconstruite uniquement pour les pages sales.
- **Pénombre physique par lancer de rayons dans la carte** : taille de source respectée, rayons adaptatifs (arrêt anticipé en ombre franche ou en lumière franche), extrapolation de pente derrière l'occulteur contre les fuites.
- **Projection en une passe** pour toutes les lumières locales d'un pixel, depuis la grille de lumières élaguée.
- **Réduction de la demande** : pixels dos à la lumière ignorés, pixels flous (profondeur de champ) rétrogradés, premier personnage traité à part.
- **Biais de résolution par lumière, par mobilité et global** : un seul concept de décalage de niveau, composable.
- **Observabilité** : statistiques par page (demandées, cachées, invalidées, vides, fusionnées, HZB), alertes de dépassement, modes de visualisation riches, accumulation de statistiques vers un fichier, canaux de profilage.
- **Modes d'invalidation par primitive** (automatique, toujours, rigide, statique) pour déclarer ce qu'on sait de l'objet.
- **Lumières non référencées** conservées 10 frames pour traverser un bref hors-champ.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Un coût quasi nul à l'arrêt (D16) : une frame dont ni la caméra, ni la scène, ni les lumières, ni les réglages n'ont changé ne doit déclencher ni marquage, ni allocation, ni rendu de page, ni projection recalculée. Le coût CPU doit lui aussi être nul.
- **EX-2.** Les coûts de gestion de pages doivent dépendre du nombre de pages occupées et de pages changées, pas de la taille de l'espace virtuel ni du nombre de cartes.
- **EX-3.** Aucune allocation dans le chemin chaud (D4) : pas de tampon transitoire dimensionné au pire cas à chaque frame ; capacités fixes et bornées, avec dépassement géré par échec explicite.
- **EX-4.** Rendu piloté par le GPU (D7) pour tous les casters ; pas de parcours CPU par lumière × primitive dans la frame ; un seul chemin de rendu d'ombre pour toute la géométrie.
- **EX-5.** Priorité de service en cas de dépassement du pool : les pages les plus utiles (proches, grandes à l'écran, grossières) sont servies d'abord, de façon déterministe et documentée.
- **EX-6.** La régulation de charge doit réagir sans dépendre d'un retour GPU retardé, ou bien rendre son retard borné et son comportement stable.
- **EX-7.** L'invalidation doit rester fine : par instance, par page, avec distinction statique / dynamique, sans invalider les lumières ou pages non touchées.
- **EX-8.** Toute invalidation doit être vérifiable : un mode de diagnostic doit permettre de comparer une page cachée à une page redessinée et de détecter une invalidation manquée.
- **EX-9.** Le cache doit survivre aux changements de réglages non structurels ; un changement structurel doit être explicite, annoncé et appliqué à une frontière de frame.
- **EX-10.** La lumière distante doit prendre en compte les objets qui bougent à proximité dans un délai borné et configurable.
- **EX-11.** Un résultat de projection doit pouvoir être réutilisé quand ses entrées n'ont pas changé, ou rendu déterministe.
- **EX-12.** Tout état et toute action de ce système doivent être observables et pilotables par commande (règle de pilotage ; section 16).
- **EX-13.** Les paramètres de qualité par défaut doivent être choisis pour la plateforme de référence (macOS / Metal) ; les limites matérielles (atomiques, tailles de textures, nombre de vues) doivent être détectées au démarrage et dégrader explicitement.

### Questions pour le design

- **Q-1.** Quelle granularité d'invalidation et de cache est compatible avec EX-1 : par page seulement, ou aussi par carte et par lumière ? Comment détecter « rien n'a changé » sans balayer la scène ?
- **Q-2.** Faut-il conserver les pages de 128 × 128 et les 8 mips, ou d'autres tailles sont-elles préférables sur Metal ? Quel compromis avec la limite de vues par passe de la géométrie virtualisée ?
- **Q-3.** La table de pages doit-elle être dimensionnée par carte (comme ici) ou être creuse / hachée pour que les passes de gestion ne dépendent plus du nombre de cartes ?
- **Q-4.** Comment le marquage peut-il être temporel (réutilisation entre frames, déclenché par changement de caméra ou de profondeur) tout en respectant les disocclusions ?
- **Q-5.** Quelle politique de priorité en cas de saturation (distance, taille à l'écran, type de lumière, mip) et quelle forme pour l'échec (repli grossier, ombre atténuée, rien) ?
- **Q-6.** Quel contrat pour la séparation statique / dynamique : par primitive, par instance, par vue ? Quelle hystérésis pour le retour au statique, et qui la détient ?
- **Q-7.** Comment rendre le non-la géométrie virtualisée de l'app de référence à la fois piloté par le GPU et économique sur les grandes pages grossières ? Faut-il l'exclure des pages grossières ?
- **Q-8.** Faut-il garder un chemin de projection par pixel avec rayons stochastiques, ou pré-calculer / filtrer ? Quel budget de rayons à l'arrêt ?
- **Q-9.** Comment organiser les clipmaps par vue (écran partagé, rendu vers texture, éditeur multi-viewports) sans dupliquer le cache ?
- **Q-10.** Comment faire coexister le chemin direct (une passe locale + passes directionnelles) avec l'éclairage à très grand nombre de lumières de l'app de référence et le marquage de pages par un autre système ?
- **Q-11.** Que faire sur une plateforme sans atomiques 64 bits ou sans géométrie virtualisée ? Existe-t-il un repli et à quel périmètre ?
- **Q-12.** Quelle surface de commande minimale pour piloter, mesurer et diagnostiquer (voir section 16) sans lire les tampons GPU ?

## 15. Limites de cette spec

Lu en profondeur : le cycle d'une frame (initialisation, préparation des lumières, marquage, allocation, initialisation, rendu, fusion, HZB, projection), le cache et les invalidations (CPU et GPU), les clipmaps, les lumières distantes, la régulation de charge, la boucle de biais global, le chemin de projection et de lancer de rayons, l'ordonnancement dans le renderer, la configuration par niveau de scalabilité.

Non lu, partiel ou incertain :
- Internes de la géométrie virtualisée de l'app de référence (multi-vues, rastérisation, streaming) : renvoi à `geometrie-virtualisee`.
- Comblé le 2026-12-05 : le recouvrement non-la géométrie virtualisée de l'app de référence par page et le masque de récepteurs (CL-18), et la composition de la clé de cache locale (CL-17).
- Latence réelle de la boucle de régulation de charge par message GPU : [à vérifier].
- Bascule entre les ombres virtuelles et les autres méthodes d'ombre : lue depuis, et décrite dans `ombres-ciel-et-image` (section 4.11) : le choix est global au projet et vaut pour toutes les lumières, lu à la création de chaque lumière, sans bascule par lumière ni par distance ; une plateforme sans support retombe sur les cascades et cartes classiques (un M1 entre dans ce cas). Reste non observé : ce que voit le joueur au moment d'un changement de méthode en cours d'exécution (aucun lancement de l'app de référence).
- Pool sur Metal : l'absence de ressources réservées est constatée par l'absence de toute déclaration dans le backend, pas par un essai ; l'effet à l'exécution n'est pas observé.
- Support des VSM sur Metal : levé par lecture ; les VSM exigent la géométrie virtualisée et les atomiques 64 bits, d'où les conditions du M2 et de macOS 15 ; seul l'effet réel à l'exécution n'est pas mesuré.
- Un changement de rayon de lumière seul invalide-t-il le cache ? Lu : le rayon n'est pas dans la clé (CL-17) ; reste à établir s'il agit via la matrice de projection d'ombre `[à vérifier]`.
- Détails du chemin haute qualité pour les translucides (couche avant), des cheveux, de la transmission sous-surfacique et du brouillard volumétrique : seulement le contrat d'entrée.
- Mode « distant préfiltré » (expérimental, désactivé) et marquage par froxels (expérimental) : non étudiés en détail.
- Ombres du premier personnage : seulement le principe.
- Aucune mesure : tous les coûts sont des constats de lecture.
- Dépend des specs `geometrie-virtualisee`, `renderer-shading-et-eclairage`, `render-graph`, `rhi`.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Décrit par ce que fait chaque élément ; aucun nom de commande ou de variable de l'app de référence.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Activer / désactiver les VSM pour le projet | réglage | éditeur (réglage projet « méthode d'ombre »), console, fichier de configuration | oui | Recrée l'état de rendu de tous les composants ; exige la prise en charge de la géométrie virtualisée de l'app de référence |
| Taille du pool de pages | réglage | console, scalabilité | oui | Un changement jette tout le cache |
| Activer / désactiver le cache de pages | réglage | console | oui | |
| Vider tout le cache | action | code seulement (pas de commande directe lue) ; indirectement par changement de pool | partiel | Trou : aucune action « tout invalider » exposée |
| Forcer l'invalidation permanente (directionnelle ou locales) | réglage | console | oui | Utile pour émuler un soleil mobile |
| Mode de comportement d'invalidation par primitive (automatique, toujours, rigide, statique) | réglage | éditeur (propriété du composant) | partiel | Propriété du composant uniquement |
| Seuil de retour au statique, âge max de page, âge max de lumière non référencée | réglage | console | oui | |
| Budget d'invalidation différée par frame | réglage | console, scalabilité | oui | |
| Niveaux du clipmap (premier, dernier, grossiers) | réglage | console, scalabilité | oui | Un changement du nombre de niveaux recrée le cache de la lumière |
| Biais de résolution (directionnel, local, moyens en mouvement, par lumière) | réglage | console, scalabilité ; par lumière : code seulement | partiel | Réglage par lumière non exposé dans l'éditeur dans la version lue |
| Régulation de charge : biais maximal, taux d'occupation visé, budget de temps, budget de charge | réglage | console | oui | Budgets expérimentaux, désactivés par défaut |
| Rayons de pénombre : nombre, échantillons, longueur, dither, pente, biais, adaptatif | réglage | console, scalabilité | oui | |
| Maximum de lumières par pixel en une passe | réglage | console | oui | |
| Activation de la projection en une passe | réglage | console | oui | Désactivée par la visualisation |
| Marquage : pas de pixels, dilatation, pages grossières, biais de profondeur de champ | réglage | console, scalabilité | oui | |
| Masques de récepteurs (directionnelle, locales) | réglage | console | oui | |
| Mode lumière distante, nombre de mises à jour par frame | réglage | console | oui | |
| HZB : activer le culling deux passes, HZB dynamique séparée, forcer la mise à jour complète | réglage | console | oui | |
| Tessellation la géométrie virtualisée de l'app de référence dans les ombres, biais de LOD des ombres | réglage | console | oui | |
| Afficher / masquer les statistiques ; choisir les sections | action et état | commande console, console | oui | Affichage à l'écran ; sortie texte pour commande |
| Lire les statistiques de pages (demandées, cachées, invalidées, vides, fusionnées, HZB, débordements) | lecture | statistiques à l'écran, profileur CSV, canal de traçage (Insights) | partiel | Aucune lecture structurée par commande |
| Accumuler les statistiques sur N frames vers un fichier | action | console | oui | Écrit un CSV dans le répertoire de profilage |
| Lister les lumières dotées de VSM | action | commande console | oui | Sortie dans le journal |
| Statistiques la géométrie virtualisée de l'app de référence par lumière | action | commande console | oui | |
| Visualiser (masque, mip/clipmap, page virtuelle, cache, surdessin, casters, nombre de rayons, sale, invalidé par GPU, fusionné) | état | indicateur de vue dans l'éditeur, console, mode de visualisation | partiel | Image à l'écran ; pas de lecture structurée |
| Choisir la lumière à visualiser (par nom ou sélection) | état | console, sélection dans l'éditeur | partiel | |
| Afficher les alertes de dépassement à l'écran | réglage | console | oui | Les dépassements sont aussi dans le journal |
| Débogage : désactiver la fusion, les invalidations dynamiques, la reprise des objets révélés | réglage | console | oui | Produit des artefacts voulus |
| Mode de libération dynamique des ressources quand aucune VSM n'est utilisée | réglage | console | oui | |
| Événements : dépassement du pool, recréation du pool, invalidation de cache | événement | journal, messages à l'écran | partiel | Pas d'abonnement par API |

Trous principaux : pas d'action « vider le cache » ; pas de lecture structurée des statistiques ni des états par lumière ; réglage de biais par lumière non exposé dans l'éditeur ; la visualisation n'est lisible que par l'image.
