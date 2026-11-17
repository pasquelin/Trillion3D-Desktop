# Spec — Monde ouvert : World Partition, streaming de cellules, grandes coordonnées

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | Engine (World Partition, HLOD, Level Instance, Actor Partition, streaming de niveaux, ajout de niveaux au monde, enregistrement des composants), Core (mathématiques, positions de rendu en grand monde), Renderer et shaders (survol de la conversion vers l'espace de rendu), Net Core (quantification), ChaosCore (type de réel) |
| **Design associé** | `docs/design/monde.md` |

## 1. Périmètre

Cette spec décrit le comportement du monde ouvert d'Unreal :

- le découpage du monde en cellules et leur choix au runtime à partir de sources de streaming ;
- l'automate d'états d'une cellule, les budgets, les priorités, le blocage du jeu et l'hystérésis ;
- le contenu d'une cellule et sa génération au cook, les couches de données, les HLOD, les instances de niveau, le principe d'un fichier par acteur, le contenu toujours chargé, le streaming côté serveur ;
- le coût d'activation d'une cellule (ajout au monde par tranches, enregistrement des composants, états de physique et de rendu) ;
- les coordonnées de grand monde : double précision côté jeu, conversion vers le rendu, physique, réplication, coût, recentrage d'origine hérité ;
- le streaming de niveaux classique, uniquement comme socle sur lequel les cellules sont construites.

Elle laisse à d'autres specs : le chargement d'assets et ses internes (`assets-chargement-et-streaming`), la réplication et le transport réseau (`reseau`), les outils de l'éditeur (`editeur`), la simulation physique (`physique`). Le rendu du grand monde n'est abordé que par la frontière : ce que le jeu fournit au rendu et sous quelle forme.

## 2. Rôle du système

Le système rend possible un monde plus grand que la mémoire et que le temps de chargement ne le permettent, tout en gardant une édition collaborative. Responsabilités :

1. découper le contenu d'un monde en cellules au moment de la préparation (cook), selon une ou plusieurs partitions spatiales nommées ;
2. recevoir des sources de streaming (joueur, caméra, objets scriptés) et en déduire à chaque mise à jour l'ensemble des cellules à charger et à activer ;
3. faire passer chaque cellule par les états déchargée, chargée, activée, en respectant des budgets, des priorités et une limite de chargements simultanés ;
4. activer une cellule en l'ajoutant au monde : enregistrer ses composants, créer ses états de physique et de rendu, initialiser ses acteurs ;
5. détecter le retard du streaming et, selon le réglage, suspendre le jeu jusqu'au rattrapage ;
6. filtrer les cellules selon des couches de données dont l'état est piloté par le jeu et répliqué ;
7. remplacer le contenu lointain par des représentations simplifiées (HLOD) et basculer proprement entre les deux ;
8. composer des sous-mondes (instances de niveau) dans un monde partitionné ;
9. fournir des positions en double précision au jeu et les convertir vers l'espace de rendu sans perte visible ;
10. permettre, côté serveur, soit de tout garder actif, soit de streamer comme un client.

Dépendent de lui : la physique (état créé à l'activation), le rendu (état de rendu créé à l'activation), la réplication (visibilité des niveaux, couches de données), la navigation, l'IA, l'éditeur (chargement par régions).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| World Partition | monde découpé en cellules streamées | remplace le découpage manuel en sous-niveaux |
| Cellule (cell) | unité de chargement : un paquet cuit contenant des acteurs | possède bornes, priorité, drapeaux, couches de données |
| Partition runtime / grille | règle de découpage spatial nommée, avec portée de chargement | un acteur est affecté à une grille par son nom |
| (pas de terme public) | deux organisations de la grille de cellules, historique et récente : deux implémentations du découpage du monde en cellules et du choix des cellules ; la seconde est la plus récente | la première subsiste pour compatibilité |
| Niveau hiérarchique | un acteur plus grand que la cellule de base est placé dans une cellule d'un niveau supérieur, de taille double | sert à ne pas agrandir les petites cellules |
| Source de streaming | point d'observation avec formes de chargement, priorité, état cible | fournie par le contrôleur du joueur ou par un composant |
| Portée de chargement | rayon associé à une grille ; la forme d'une source peut l'utiliser ou imposer le sien | |
| État cible d'une source | chargé ou activé | permet de préchauffer sans afficher |
| Always loaded | cellule non spatiale sans couche de données | traitée comme partie du niveau persistant |
| Data Layer | couche logique d'acteurs dont l'état runtime est déchargé, chargé ou activé | état effectif répliqué aux clients |
| External Data Layer / Content Bundle | contenu injecté dynamiquement avec son propre flux de cellules | injection et retrait à chaud |
| HLOD | représentation simplifiée d'un groupe de cellules | construite en éditeur, streamée comme des cellules |
| Level Instance | sous-monde placé comme un acteur | deux comportements runtime : intégré à la partition, ou streamé à part |
| One File Per Actor | un acteur = un fichier ; un descripteur léger permet de planifier sans charger l'acteur | |
| Streaming de niveaux | chargement, ajout et retrait de niveaux par un automate d'états | socle des cellules |
| Large World Coordinates (LWC) | positions et mathématiques de jeu en double précision | le GPU reste en simple précision |
| Rebasing d'origine | décalage de l'origine du monde quand la caméra s'éloigne | hérité, lié à World Composition |

## 4. Flux de bout en bout

### 4.1 Flux principal : un joueur avance dans le monde

Préparation (hors ligne) :

1. Les acteurs sont stockés un par fichier. La génération du streaming lit des descripteurs légers (limites, grille, couches de données, couche HLOD, transformation, références) sans charger les acteurs.
2. Les conteneurs imbriqués (instances de niveau) transmettent leurs propriétés aux acteurs enfants : l'état spatial est un ET logique, la grille est héritée si l'acteur n'en nomme pas, les couches de données s'accumulent.
3. Les références entre acteurs sont validées et corrigées par passes successives jusqu'à stabilité : des acteurs qui se référencent doivent partager grille, couches et mode de chargement, sinon l'un est corrigé. Les acteurs liés forment des grappes indivisibles, placées dans la même cellule.
4. Chaque grappe est placée dans une cellule : le niveau hiérarchique dépend de la plus grande dimension de la boîte par rapport à la cellule de base (avec une tolérance d'un quart de cellule), puis les coordonnées entières de la cellule viennent du centre de la boîte.
5. Les cellules sont scindées par combinaison de couches de données et par content bundle. Une cellule non spatiale, sans couche ni bundle, devient la cellule toujours chargée.
6. Les HLOD sont construits en éditeur par niveaux : le premier niveau à partir des cellules sources, chaque niveau suivant à partir du précédent. Ils sont eux-mêmes des acteurs dans la partition.
7. Au cook, un paquet générateur et un paquet par cellule sont produits. Pour chaque cellule, les acteurs sont chargés, déplacés dans un niveau neuf, les références logicielles remappées, et les dépendances de cuisson déclarées pour le cook incrémental.

Runtime (chaque frame de jeu, thread de jeu) :

1. Au début du jeu, des index spatiaux statiques (arbres R statiques dont les nœuds sont triés selon une courbe de Hilbert, variantes 3D, 2D et 2D forcée) sont construits pour chaque grille.
2. Les fournisseurs de sources sont interrogés ; chaque source reçoit sa vitesse moyenne et un hash. Les sources sont ramenées dans l'espace local de la partition si celle-ci est instanciée.
3. Un hash global de la situation (sources quantifiées, état des couches de données, époque de contenu) est comparé à celui de la mise à jour précédente. Identique et rien en attente : la mise à jour est sautée tout de suite dans la variante synchrone (celle par défaut ; la variante asynchrone est désactivée par défaut dans le code, sans surcharge dans la configuration livrée) ; dans la variante asynchrone, il faut deux situations identiques consécutives (voir section 6). Le saut n'est de toute façon permis que si l'optimisation est active (par défaut oui), si le dernier passage a fini tous ses chargements et activations, si aucune cellule n'attend d'être ajoutée au monde et si un blocage jusqu'à fin de streaming n'est pas en cours ; sinon le hash n'est même pas calculé.
4. Sinon, pour chaque source et chaque grille visée, les cellules dont les bornes croisent les formes de la source sont retrouvées. Les cellules non spatiales sont toujours candidates. L'état voulu d'une cellule avec couches de données se déduit de l'état effectif des couches (opérateur OU ou ET, plafonné par la couche externe) ; une cellule sans couche est voulue activée. Une source dont l'état cible est chargé ne fait que charger.
5. Chaque cellule reçoit des informations de tri : meilleure priorité de source, distance, angle par rapport à l'axe de la source, ratio distance sur portée. Activer l'emporte sur charger.
6. Par différence avec l'état courant, quatre listes sortent : à charger, à activer, à décharger, et côté serveur à désactiver.
7. Le sous-système fusionne les listes de toutes les partitions et les trie : priorité de source, niveau hiérarchique décroissant (les grosses cellules et les HLOD d'abord), priorité propre de la cellule, puis distance et angle.
8. Les cellules à activer puis à charger sont traitées dans l'ordre jusqu'à épuisement d'un quota de demandes simultanées (4 par défaut sur client ; pas de limite sur serveur ni pendant un blocage). Les cellules toujours chargées ne consomment pas de quota.
9. Chaque cellule traitée devient un niveau streamé dont l'automate est piloté (charger, rendre visible) ; la priorité de tri est recopiée comme priorité de chargement de niveau.
10. Le chargement du paquet de cellule est asynchrone (voir la spec assets). Une fois chargé, le niveau est ajouté au monde par tranches de temps (section 4.3).
11. À la fin de l'ajout, la cellule est « montrée » : les HLOD qui la représentent sont masqués. Inversement, au retrait, ils sont réaffichés.
12. Déchargement : une cellule plus voulue est retirée du monde (budget de 1 ms par frame, 5 composants à la fois), son niveau est libéré, et un ramasse-miettes est forcé au tick suivant.

### 4.2 Flux secondaire : streaming en retard

1. Pour chaque cellule à activer pas encore visible, un ratio distance sur portée est comparé à des seuils (0,25 par défaut, avertissement à deux fois ce seuil). Quatre niveaux : bon, lent, critique, immédiat. Un seuil distinct s'applique aux cellules marquées bloquantes et demandées par une source bloquante.
2. Au niveau critique avec cellule bloquante, le jeu demande un blocage : à la fin du tick, le monde boucle sur mise à jour du streaming et vidange des chargements asynchrones jusqu'à ce qu'il n'y ait plus de visibilité en attente. Côté client, le monde est en pause pendant ce temps.
3. Pendant un blocage causé par la lenteur, les cellules non bloquantes ne sont ni demandées ni ajoutées au monde : seul le nécessaire passe.
4. Le blocage n'est pas permis sur un serveur qui ne streame pas.

### 4.3 Flux d'ajout d'un niveau au monde (le coût d'activation)

Sur le thread de jeu, étape par étape, avec un budget global de 5 ms par frame (5 ms de plus en chargement prioritaire ou voyage fluide), consommé aussi par les autres niveaux traités dans la même frame :

1. un seul niveau peut être en cours de rendu visible à la fois par défaut ; le sous-système de partition peut refuser de commencer (mode bloquant ciblé) ;
2. le niveau est ajouté à la liste des niveaux du monde ; sa transformation d'instance est appliquée aux acteurs ;
3. les composants de tous les acteurs sont enregistrés, acteur par acteur, dix composants à la fois ; les acteurs parents d'abord ; chaque enregistrement crée l'état de rendu (proxy de scène), de physique, et inscrit les fonctions de tick ;
4. les primitives sont ajoutées à la scène de rendu en lots de 120, avec création de proxies en parallèle sur le pool de tâches mais attente par le thread de jeu ;
5. les acteurs répliqués sont initialisés, puis les fonctions d'initialisation sont routées sur dix acteurs à la fois ;
6. la liste d'acteurs est triée ;
7. à la fin seulement, le niveau devient visible, ses ressources de rendu sont initialisées, les gestionnaires de streaming de textures sont informés et des événements sont émis ;
8. côté client en jeu en réseau, le serveur est informé que la visibilité est effective.

La création de physique différée et le pré-enregistrement incrémental de composants existent mais sont désactivés par défaut. Un mode adaptatif ajuste le budget (entre 1 et 6 ms) selon le travail restant ; il est désactivé par défaut.

### 4.4 Ce que les grandes coordonnées imposent au stockage des positions (lecture ciblée pour le modèle de données, P1)

1. **Précision, par arithmétique du format.** Un réel simple a 24 bits de mantisse : l'écart entre deux valeurs voisines vaut l'unité divisée par 2 puissance 23, multipliée par la plus grande puissance de deux qui ne dépasse pas la valeur. À un million d'unités (entre 2 puissance 19 et 2 puissance 20), cet écart est d'un seizième d'unité (un huitième à partir de 2 puissance 20, soit environ 1,05 million) ; à 8 millions (entre 2 puissance 22 et 2 puissance 23), d'une demi-unité (une unité entière à partir de 2 puissance 23). Un réel double a 53 bits : la largeur du monde est bornée par une constante du code égale à 2 puissance 43 unités (environ 8,8 millions de millions), d'un bord à l'autre, soit 2 puissance 42 depuis l'origine ; à cette distance, l'écart est de 2 puissance moins 10, soit un peu moins d'un millième d'unité. La double précision tient donc la plage entière avec un pas inférieur au centième d'unité ; la simple précision ne la tient que près de l'origine. [Calcul sur le format ; l'unité de monde d'Unreal est le centimètre.]
2. **Ce que le jeu stocke.** La position et la transformation d'un acteur ou d'un composant sont en double précision dans la mémoire du jeu ; le type de réel de la physique est aussi un double. Les valeurs de jeu en double sont la seule source de vérité (INV-11) ; le rendu n'en garde que des dérivés.
3. **Ce que le rendu en dérive, par primitive.** À chaque changement de transformation d'une primitive, le jeu calcule, en double, la matrice qui place la primitive par rapport à une position de référence, elle-même arrondie à une tuile de 2 097 152 unités centrée sur l'origine, puis la convertit en simple précision. Il garde cette position de référence (trois réels simples) et, selon un réglage lu au démarrage, soit des couples tuile et décalage (valeur par défaut du code), soit des doubles-flottants (haut et bas) pour le GPU ; le réglage ne se modifie plus ensuite. Il calcule aussi l'inverse en double, et la matrice de l'image précédente en la bridant à la plage valable (au prix d'une vitesse fausse pour une position au bord). La vue, de son côté, prend son origine en double, la soustrait au monde avant de construire ses matrices, et sert d'origine de culling ; les valeurs qui parviennent au GPU sont donc petites. Le code vérifie, en développement, que la tuile et le décalage reproduisent la valeur d'entrée à un huitième d'unité près en simple précision, à 2 puissance moins 32 près en double.
4. **Origine déplacée.** Le monde porte une origine entière sur trois axes (32 bits chacun). Déplacer l'origine : la scène de rendu, les maillages de navigation, tous les niveaux visibles (donc tous leurs acteurs et composants), les composants sans propriétaire et les accumulateurs de lignes de debug reçoivent le décalage ; la scène de physique, elle, n'est pas décalée en bloc : le moteur de physique par défaut déclare ne pas savoir décaler son origine, et chaque corps est replacé par la mise à jour de transformation de son composant, qui ne saute pas la mise à jour physique pendant un décalage. Le coût du déplacement croît donc aussi avec le nombre de corps, réécrits un par un sur le thread de jeu ; les niveaux cachés le reçoivent à leur ajout au monde. Les positions stockées en mémoire sont donc **relatives à l'origine courante** et changent à chaque déplacement ; la position absolue est « valeur stockée plus origine ». Le déplacement est refusé tant qu'une visibilité est en attente, il s'exécute en entier sur le thread de jeu, son coût croît avec le nombre d'objets visibles, et il est journalisé avec sa durée. Il est désactivé par défaut ; le déplacement automatique vient de la composition de mondes historique, et la partition du monde n'y fait aucune référence (le jeu peut aussi le demander par code). Les modules qui retiennent des positions (scripts de niveau, IA) sont prévenus par événement.
5. **Navigation.** Le type de réel du maillage de navigation est un double (un interrupteur de compilation le ramènerait en simple précision, désactivé). Les sommets sont stockés en simple précision **relativement au coin minimal de leur tuile**, avec une vérification que l'écart reste sous un million d'unités : même schéma que le rendu (tuile plus décalage), ce qui garde le coût mémoire.
6. **Réseau.** Les positions répliquées sont exprimées dans le repère de l'origine zéro commune à toutes les machines, et converties de et vers l'origine locale (voir spec `reseau`, flux 6). Le format de message n'a plus de plafond fixe.
7. **Coût de stockage, par arithmétique.** Une position en double occupe 24 octets au lieu de 12 ; une matrice 4 sur 4 en double, 128 octets au lieu de 64. Le rendu paie en plus, par primitive dynamique, une conversion et une inversion en double à chaque changement de transformation.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | positions, rotations, vitesses, formes, priorités, état cible des sources | contrôleurs de joueur, composants de source, caméra d'éditeur, rejeu | chaque frame | quantifiées pour détecter un changement : 400 unités et 10 degrés par défaut |
| entrée | état runtime des couches de données | scripts de jeu, réplication | à la demande | un changement incrémente une époque qui force la mise à jour |
| entrée | ajout ou retrait de contenu externe (bundle, couche externe) | jeu, modules | à la demande | injecte un flux de cellules à chaud |
| entrée | requête de complétion du streaming (par source, zone, état) | jeu, écrans de chargement | à la demande | lit les cellules concernées sans modifier d'état |
| entrée | chargement et déchargement d'une instance de niveau | jeu, éditeur | à la demande | appliqués à la prochaine mise à jour de streaming |
| sortie | création et destruction des états de physique, de rendu, de tick | physique, rendu, ordonnanceur | à l'activation et à la désactivation | sur le thread de jeu |
| sortie | état de performance du streaming (bon, lent, critique, immédiat) | interface de debug, boucle de blocage | chaque mise à jour | message à l'écran hors build final |
| sortie | visibilité de chaque niveau pour chaque client | réplication | au changement | optionnellement avec accusé de réception du serveur (expérimental) |
| sortie | masquage ou affichage des HLOD | rendu | à l'événement montré ou caché | visibilité simple |
| sortie | positions de jeu en double | tout le jeu | continu | le contrat de précision |
| sortie | matrices relatives, positions en tuile plus décalage ou en double-flottant | rendu | par primitive et par vue | côté GPU, tout est en simple précision |

## 6. Modèle d'exécution

**Thread de jeu.** La mise à jour de streaming, le tri global, la demande de chargement, l'ajout au monde, l'enregistrement des composants, la création de physique et de rendu (initiation), le retrait du monde, le ramasse-miettes forcé, tout s'exécute là. C'est le goulot structurel du système.

**Mise à jour asynchrone (désactivée par défaut).** Un travail du pool de tâches calcule les listes d'une copie de l'état courant. Le thread de jeu attend sa fin à la mise à jour suivante (donc un retard d'une frame), puis filtre le résultat par rapport à l'état réel. Pour sauter une mise à jour par hash, deux frames consécutives sans changement sont exigées **dans cette variante seulement** (le travail asynchrone se fait sur une copie de l'état de la frame précédente) ; la variante synchrone saute dès la première frame identique. Le travail modifie des informations mises en cache dans les cellules (tri, état voulu). Une section critique en lecture-écriture protège le cache d'état voulu ; toute modification du contenu streamé doit d'abord attendre la fin du travail. Inactif sur serveur dédié.

**Mise à jour incrémentale (désactivée par défaut).** Quand plusieurs partitions sont inscrites, un budget en ms par frame permet d'étaler leur mise à jour, jamais sur un serveur non streamant, ni en blocage, ni au démarrage de match.

**Chargement des cellules.** Asynchrone sur les threads d'I/O et de désérialisation du chargeur d'assets ; l'achèvement est observé par l'automate d'états de niveau sur le thread de jeu.

**Rendu.** Les proxies de scène sont construits sur le pool de tâches en parallèle (attente par le thread de jeu), la scène reçoit des commandes sur le thread de rendu.

**Ordre dans la frame.** Sources, mise à jour des partitions, tri, quotas de demandes, mise à jour des niveaux (états, ajout au monde, retrait), ramasse-miettes éventuel, rendu. Un blocage demandé est exécuté en fin de tick de moteur.

**Parallélisme possible vs impossible.** Possible : le choix des cellules (calcul pur sur des données stables), la désérialisation, la création des proxies. Impossible dans l'état actuel : toute étape qui modifie des objets du monde partagés, car ces objets appartiennent au thread de jeu.

## 7. Mémoire

- **Cellules.** Chaque cellule est un objet géré par le ramasse-miettes, avec données de tri en cache, bornes, liste de couches (noms), et un objet de streaming de niveau lié. Les cellules sont créées au chargement du monde et persistent tant que la partition vit, même déchargées.
- **Index spatiaux.** Un par grille et par variante (3D, 2D, 2D forcée), construits en mémoire au début du jeu, détruits en fin. Sur client cuit, les cellules non pertinentes pour ce rôle sont retirées avant construction.
- **Niveau d'une cellule.** Un monde minimal plus un niveau avec tous ses acteurs, composants, tables de références : le coût mémoire et d'objets de la cellule est celui d'un niveau classique, sans mutualisation entre acteurs de même type.
- **Cellule chargée mais non visible.** Tous ses objets existent déjà ; l'activation ne charge plus rien, elle crée les états dérivés (physique, rendu, ticks).
- **Après déchargement.** Les niveaux sont comptés comme « à purger » ; leur libération dépend d'un ramasse-miettes global.
- **Par frame.** Ensembles temporaires de cellules candidates (réutilisés sans réallocation), listes triées, tableaux de priorités, copies de l'état courant pour le travail asynchrone, tables d'état de couches copiées pour le travail asynchrone.
- **Données de rendu.** Une primitive a sa position de référence (3 flottants), des matrices relatives (courante, précédente, inverses) et, selon un réglage de démarrage, soit des tuiles plus décalages, soit des doubles-flottants.
- **Disposition.** Cellules par pointeurs et ensembles associatifs ; le chemin chaud de la mise à jour traverse des tables de hachage de pointeurs de cellules et des cellules dispersées en mémoire (indirections multiples).

## 8. Invariants

- **INV-1** Les états d'une cellule sont totalement ordonnés : déchargée < chargée < activée. Les requêtes de complétion reposent sur cet ordre.
- **INV-2** Une cellule est activée seulement après avoir été chargée ; elle ne saute jamais l'ajout au monde.
- **INV-3** L'activation l'emporte sur le chargement : une cellule voulue activée par une source n'est jamais traitée comme simplement chargée.
- **INV-4** Une cellule toujours chargée ne compte pas dans le quota de chargement.
- **INV-5** Un seul niveau est rendu visible à la fois par défaut ; son ajout est repris là où il s'est arrêté à la frame suivante.
- **INV-6** Les acteurs liés par une référence fonctionnelle sont dans la même cellule, la même grille et le même jeu de couches.
- **INV-7** L'état de couche voulu pour une cellule est identique pour toutes les mises à jour d'une même époque ; la mise à jour est idempotente si rien n'a changé.
- **INV-8** Une source de serveur voit toujours un peu plus loin qu'un client équivalent (marge au moins égale au double de la quantification), pour ne pas faire attendre indéfiniment le client sur une cellule que le serveur n'aurait pas demandée.
- **INV-9** Un HLOD est visible exactement quand sa cellule source n'est pas visible, sauf désactivation globale des HLOD.
- **INV-10** L'origine de décalage d'une primitive en rendu est toujours à moins de la demi-tuile de sa position réelle ; au-delà, le rendu est invalide.
- **INV-11** La position de jeu est la seule source de vérité absolue ; toute valeur de rendu ou de GPU en est dérivée.

## 9. Cas limites et pièges

- **CL-1** Source immobile au milieu d'un seuil. Quantifier la position évite de recalculer à chaque frame, mais un déplacement inférieur à la quantification ne déclenche aucune mise à jour : l'hystérésis est donc spatiale et grossière, pas temporelle. Les cellules lointaines sont déchargées dès que la source sort de leur forme, sans délai de grâce (hors le délai HLOD ci-dessous).
- **CL-2** Chargement trop lent. Le quota de quatre demandes simultanées protège la fluidité mais retarde l'arrivée des cellules proches ; seule la priorité de tri corrige, et seulement à l'admission.
- **CL-3** Cellules non bloquantes en retard : elles sont écartées pendant un blocage, puis apparaissent après. Le joueur voit le contenu arriver après la reprise.
- **CL-4** Les HLOD retardent le retrait de visibilité d'une cellule de cinq frames pour préchauffer leurs ressources (textures virtuelles, géométrie Nanite), et peuvent retarder l'affichage d'une cellule HLOD. Le délai est annulé si l'ajout est déjà en cours ou si un blocage est actif.
- **CL-5** Un acteur très grand est promu à un niveau supérieur : sa cellule est grande et se charge avec lui tout ce qui est dans la même cellule. Une tolérance d'un quart de cellule limite la promotion.
- **CL-6** Une référence cyclique ou en chaîne entre acteurs de grilles ou de couches différentes force des corrections en cascade à la génération ; le résultat est déterministe mais peut surprendre.
- **CL-7** Une instance de niveau intégrée dans la partition dissout son contenu dans les cellules du monde parent : les cellules perdent la notion d'instance, d'où le recours à l'identifiant d'instance dérivé de la chaîne des ancêtres. Une instance streamée à part garde sa propre partition, avec une seconde série de cellules, de sources transformées, et un coût mémoire par instance.
- **CL-8** Plusieurs instances du même niveau doivent avoir des noms de monde distincts, sinon les chemins de cellules se heurtent.
- **CL-9** Serveur : par défaut, il active toutes les cellules sans couche au démarrage et ne les retire jamais ; seules les cellules avec couches changent d'état. Avec le streaming serveur actif, il suit les sources des joueurs, et attend que tout client ait fini de rendre une cellule visible avant de la décharger.
- **CL-10** Le choix serveur (streamer ou non, décharger ou non) est résolu une fois au démarrage et ne peut plus changer.
- **CL-11** Aller-retour des couches de données : déclarer une couche activée alors qu'elle est en cours de déchargement relance la même cellule à travers tout l'automate (retrait, libération, chargement).
- **CL-12** Les ramasse-miettes forcés après déchargement peuvent tomber pendant un chargement ; un niveau tout juste déchargé peut être réutilisé sans rechargement si son objet existe encore.
- **CL-13** Ajout au monde pendant une demande de rebasing d'origine : le rebasing est refusé tant qu'une visibilité est en cours.
- **CL-14** Précision. Une position proche d'un bord de tuile (au-delà d'un million d'unités de décalage) échoue à la validation ; le chemin « précédent » de vitesse est bridé pour éviter l'erreur au prix d'une vitesse fausse. Les valeurs relatives en simple précision ont, au bord de la plage, une résolution d'environ un huitième d'unité.
- **CL-15** Un acteur de physique très éloigné de l'origine est en double précision, mais tout export vers un composant en simple précision (audio, scripts) peut reperdre le gain. La navigation a été lue (voir 4.4, étape 5) : elle est en double, avec sommets locaux à la tuile. Pour l'audio, `[à vérifier]` : non lu.
- **CL-16** HLOD obsolète : un HLOD référençant une cellule qui n'existe plus est masqué et signalé hors build final ; en livraison, il reste invisible sans avertissement.
- **CL-17** Une cellule sans acteur, qui n'existe que pour piloter un HLOD personnalisé, est traitée comme cellule fantôme : elle est « montrée » sans niveau.

## 10. Coûts observés

Constats de lecture, pas mesures. Valeurs lues comme défauts.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Choix des cellules par source | travail inutile si rien ne change (évité par hash), sinon calcul sur thread de jeu | chaque frame de changement, borné par la quantification | nombre de sources, de grilles, de cellules croisées |
| Hash de situation recalculé | travail à chaque frame même sans changement | chaque frame | nombre de sources |
| Tri global des cellules | allocation de tableaux, tri | chaque mise à jour avec changement, et tri des cellules en attente chaque frame | cellules en attente |
| Mise à jour de la priorité des niveaux en attente | travail refait à chaque frame | chaque frame tant que des chargements sont en attente | cellules en attente |
| Ajout au monde | thread de jeu, 5 ms de budget | à chaque cellule activée | acteurs et composants de la cellule |
| Enregistrement d'un composant | création de proxy, de physique, de tick sur le thread de jeu | à chaque composant | composants par cellule |
| Création des proxies de scène | parallèle, mais le thread de jeu attend | par lots de 120 | primitives |
| Initialisation de l'acteur | exécutions de code de jeu | dix acteurs à la fois | acteurs |
| Retrait du monde | thread de jeu, 1 ms de budget, 5 composants à la fois | à chaque cellule retirée | composants par cellule |
| Libération mémoire | ramasse-miettes global forcé | après tout déchargement | objets vivants dans tout le monde |
| Index spatiaux | thread de jeu, une fois | au début du jeu | cellules |
| Blocage | attente synchrone, boucle de vidange de chargements | quand le streaming est critique | cellules bloquantes en retard |
| Validation de position pour le rendu | contrôle par primitive | à chaque conversion | primitives modifiées |
| Inverse de matrice en double | calcul par primitive | à chaque changement de transformation | primitives dynamiques |
| Rebasing d'origine | décalage de tous les acteurs visibles, de la scène de rendu, de la physique, de la navigation | à chaque rebasing | acteurs visibles |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `WLD-F1` | L'activation d'une cellule est entièrement séquentielle sur le thread de jeu | ajout au monde par tranches de 5 ms ; enregistrement des composants dix par dix ; création de physique et de proxies initiée depuis ce thread ; un seul niveau à la fois | saccades à l'arrivée de chaque cellule, latence d'apparition proportionnelle au nombre de composants ; le budget est un compromis fluidité/latence, pas une solution | D2, D15 | haute |
| `WLD-F2` | Le déchargement déclenche un ramasse-miettes global | niveaux comptés à purger puis ramasse-miettes forcé au tick suivant ; la cellule est un graphe d'objets gérés | pic périodique sur le thread de jeu, dépendant de la taille de tout le monde d'objets, pas de la cellule | D1, D15 | haute |
| `WLD-F3` | Le rattrapage du streaming gèle le jeu | boucle bloquante de mise à jour et de vidange des chargements asynchrones, monde en pause côté client | écran figé de durée imprévisible, impossible à étaler | D13, D15 | haute |
| `WLD-F4` | La mise à jour de streaming est surtout synchrone et fragile quand elle est asynchrone | version asynchrone désactivée par défaut ; elle modifie des caches dans les cellules, protégés par un verrou, avec attente avant tout changement de contenu, et retard d'une frame | coût du choix des cellules sur le thread de jeu ; peu de confiance dans la variante parallèle | D2 | moyenne |
| `WLD-F5` | La cellule est un niveau complet d'objets gérés, avec un objet de streaming par cellule | monde minimal par cellule, acteurs désérialisés individuellement, rattachement du streaming à l'objet monde à l'exécution | coût mémoire et de création par cellule, indirections nombreuses, réutilisation entre cellules impossible | D1, D13 | moyenne |
| `WLD-F6` | Le quota de chargement compte des cellules, pas des octets ni du temps | limite fixe de quatre demandes simultanées côté client ; la priorité n'agit qu'à l'admission | une grosse cellule bloque la place d'une petite ; une cellule urgente n'interrompt pas une demande déjà lancée | D13 | moyenne |
| `WLD-F7` | Travail refait chaque frame même sans changement | tri et recopie des priorités de toutes les cellules en attente ; hash de situation recalculé à chaque frame | consommation CPU non nulle pour un monde stable avec des chargements lents | D16 | basse |
| `WLD-F8` | Le grand monde est hybride : double en jeu, mais plusieurs chemins en simple précision | position de référence en 3 flottants par primitive, matrices relatives en simple précision, mode double-flottant alternatif sélectionné au démarrage, validation par assertion, matrice précédente bridée | erreurs possibles de vitesse et de position au bord de plage ; deux formats de données de primitive coexistent | D12 | moyenne |
| `WLD-F9` | Le recentrage d'origine est un héritage non intégré à World Partition | origine en entier 32 bits, décalage de tous les niveaux visibles, de la scène de rendu et de la navigation, chaque corps de physique étant replacé un par un (la scène de physique n'est pas décalée en bloc) ; piloté par World Composition ; aucune trace dans le code de la partition | fonctionnalité non fiable pour un monde partitionné ; le grand monde repose seulement sur la double précision | D12 | moyenne |
| `WLD-F10` | Le streaming serveur est optionnel, résolu une fois, et le mode par défaut garde tout actif | serveur actif sur toutes les cellules sans couche ; décharge conditionnée à l'accusé de tous les clients ; transactions de visibilité marquées expérimentales | mémoire serveur proportionnelle au monde entier par défaut ; couplage délicat client-serveur | D12 | haute |
| `WLD-F11` | Les HLOD sont un second monde en mémoire en plus de la cellule | HLOD gardés chargés et masqués quand la source est visible ; retard de déchargement de cinq frames pour préchauffer ; reconstruction en éditeur par hash et politiques ; obsolescence signalée hors build final seulement | mémoire et traitement supplémentaires, empilement visuel de deux représentations lors des transitions ; HLOD périmés silencieux en production | hors liste | moyenne |
| `WLD-F12` | Deux organisations de la grille de cellules coexistent, avec trois variantes d'index par grille | organisation historique et organisation récente ; index 3D, 2D, 2D forcé ; construction au démarrage sur le thread de jeu | maintenance double ; coût au chargement du monde proportionnel au nombre de cellules | hors liste | basse |
| `WLD-F13` | L'état voulu d'une cellule est un cache mutable partagé | cache avec époque et verrou lecture-écriture dans chaque cellule, également écrit par le travail asynchrone | contention possible, raisonnement difficile sur la validité | D2 | basse |
| `WLD-F14` | La cuisson charge chaque acteur de chaque cellule pour la produire | chargement asynchrone des acteurs, création d'un niveau, déplacement, remappage de chemins | coût du cook proportionnel au contenu total ; l'incrémentalité repose sur des dépendances par paquet | D10 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Cellule = niveau d'objets gérés.** Conséquence de l'histoire du moteur (le niveau est l'unité de streaming). Un moteur neuf n'a aucune raison de coupler l'unité de chargement à un graphe d'objets collecté.
- **Ramasse-miettes forcé après déchargement.** Contrainte de l'architecture objet, pas du besoin.
- **Une cellule à la fois dans l'ajout au monde.** Imposé parce que l'ajout touche des structures partagées du thread de jeu.
- **Rebasing d'origine par entier 32 bits.** Palliatif de l'époque simple précision ; la double précision le rend inutile côté jeu.
- **Serveur qui, par défaut, garde tout actif.** Choix de simplicité ; masque le coût mémoire du monde ouvert.
- **Deux formats de données de primitive (tuile plus décalage ou double-flottant).** Compromis de portage ; un seul suffit.
- **Blocage par vidange synchrone de tout le chargement asynchrone.** Fait attendre aussi ce qui n'est pas nécessaire.
- **Retard de déchargement basé sur un nombre de frames pour préchauffer.** Un nombre magique remplace une condition « ressources prêtes ».
- **Hystérésis par quantification de position.** Ce n'est pas une hystérésis : aucune différence entre rayon de chargement et rayon de déchargement n'est lue.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Le monde découpé en cellules est décrit par des descripteurs légers.** La planification ne charge pas les acteurs ; c'est la base de l'édition collaborative et du chargement partiel.
- **La génération est déterministe et validée.** Références, couches et grilles sont vérifiées et corrigées ; les grappes restent ensemble.
- **Les niveaux hiérarchiques de cellules.** Petits objets dans de petites cellules, gros objets dans de grosses, sans élargir les petites.
- **Les sources multiples et typées.** Priorité, forme (sphère ou secteur), état cible, grilles ciblées, mode 2D : un modèle riche, sans cas particulier pour la caméra ou le joueur.
- **L'ordre de tri.** Priorité de source, hiérarchie, priorité propre, distance et angle : lisible et utile.
- **L'état cible « chargé » d'une source pour le préchauffage.**
- **L'indicateur de performance du streaming à quatre niveaux** et le caractère bloquant par cellule.
- **La détection « rien n'a changé ».** Elle évite le travail ; elle doit être conservée avec une meilleure mesure.
- **Les couches de données.** Un état runtime à trois valeurs, répliqué, avec opérateur ET ou OU, plafonné par la couche externe.
- **Le contenu externe injecté à chaud**, avec ses propres cellules.
- **La bascule HLOD par événement « cellule montrée / cachée »** et l'idée d'un préchauffage avant la bascule.
- **Les HLOD hiérarchiques construits par niveaux** avec hash de contenu pour ne reconstruire que ce qui a changé.
- **La marge de sécurité serveur sur le rayon des sources.**
- **Les budgets en temps et les granularités**, réglables par chemin, comme garde-fou.
- **Le rendu relatif à la caméra, avec calcul en double des matrices avant conversion.** Les inverses et les matrices précédentes en double résolvent l'essentiel des artefacts.
- **La physique en double précision.**
- **La quantification de réplication à nombre de bits variable avec repli en pleine précision.**

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** Le monde est découpé en cellules selon une ou plusieurs partitions nommées, chacune avec sa taille de base et sa portée de chargement, et des niveaux hiérarchiques ; la partition d'un acteur est une donnée de l'acteur.
- **EX-2** Un descripteur léger par acteur existe sans charger l'acteur : limites, partition, couches, couche HLOD, transformation, références.
- **EX-3** Les acteurs liés par référence fonctionnelle sont placés dans la même cellule ; les incompatibilités sont détectées et rapportées à la génération, avec correction déterministe.
- **EX-4** Les sources de streaming sont des données typées : position, rotation, vitesse, formes, priorité, état cible, partitions ciblées ou exclues ; plusieurs sources sont possibles.
- **EX-5** Le calcul des cellules voulues est pur et ne touche pas aux objets du monde ; il peut s'exécuter hors du thread qui possède ces objets.
- **EX-6** Un changement de source en dessous d'un seuil ne déclenche aucun recalcul ; scène et sources immobiles : coût quasi nul.
- **EX-7** Les cellules ont les états déchargée, chargée, activée, ordonnés ; les transitions ont des conditions explicites et un chemin pour le retour en arrière.
- **EX-8** Les décisions de charger et d'activer sont triées par priorité de source, niveau hiérarchique, priorité de cellule, distance et angle, de façon reproductible.
- **EX-9** Le coût d'activation d'une cellule est borné par frame, et le jeu ne dépasse pas le budget même si une cellule est volumineuse ; l'activation est reprenable.
- **EX-10** Les cellules de même nature (statiques, sans code de jeu) doivent pouvoir être activées sans exécuter de code de jeu par acteur.
- **EX-11** La libération d'une cellule ne dépend pas d'un parcours global de la mémoire du monde.
- **EX-12** Le retard du streaming est mesuré et exposé en quatre niveaux ; le blocage est un choix par cellule et par source, avec une durée bornée et un rapport de ce qui a manqué.
- **EX-13** Les couches de données ont un état runtime déchargé, chargé ou activé, un état initial, un état effectif calculé par opérateur ET ou OU et plafonné par la couche externe ; l'état effectif est répliqué.
- **EX-14** Du contenu externe (bundle ou couche externe) peut être injecté et retiré à chaud avec son propre flux de cellules.
- **EX-15** Les HLOD sont construits hors ligne par niveaux, avec hash de contenu et politiques de reconstruction ; la bascule se fait sur l'événement de visibilité de la cellule source ; un préchauffage conditionné par la disponibilité réelle des ressources précède la bascule.
- **EX-16** Une instance de niveau a deux modes : intégrée à la partition parente (ses acteurs passent dans les cellules du monde parent), ou streamée à part avec sa propre partition ; les propriétés (grille, couches, caractère spatial) sont héritées de façon déterministe.
- **EX-17** La cuisson produit un paquet par cellule, avec dépendances déclarées pour le cook incrémental adressé par contenu.
- **EX-18** Côté serveur, deux modes sont possibles : tout actif, ou streamé avec marge de sécurité par rapport aux clients ; la visibilité du client est prise en compte avant de retirer une cellule ; le mode est choisi à la configuration.
- **EX-19** Les positions de jeu et de physique sont en double précision sur toute la plage d'un monde de l'ordre de 8,8e12 unités de large.
- **EX-20** La conversion vers le rendu est relative à la caméra : les matrices sont calculées en double avant réduction, les valeurs de GPU restent dans une plage où la précision est garantie, et un dépassement est signalé sans corrompre l'image.
- **EX-21** La réplication de positions garde une précision uniforme sur toute la plage sans repasser par un recentrage ; les valeurs hors plage quantifiée ont un repli.
- **EX-22** Aucune dépendance fonctionnelle au recentrage d'origine : si un décalage global est prévu, il est un cas explicite, non requis par la partition.
- **EX-23** L'état complet du streaming est lisible et modifiable depuis le terminal (voir section 16) : sources, cellules, états, priorités, indicateur de performance, budgets, couches de données.
- **EX-24** L'erreur sur la position canonique d'une entité reste sous un seuil réglable sur toute la plage du monde. Ce que le rendu, la physique ou la navigation gardent en précision réduite se déduit de la position canonique et n'en devient jamais la vérité ; leur erreur reste elle aussi sous le seuil, quelle que soit la distance à l'origine.
- **EX-25** Une position dit sans ambiguïté si elle est absolue ou relative à une origine. Si un déplacement d'origine existe, son coût est borné et mesuré, et le streaming de cellules n'en dépend jamais.
- **EX-26** Aucune position n'est lue ou écrite sans que son repère soit connu de qui la manipule : une conversion de repère ne se fait jamais par erreur.

### Questions pour le design

- **Q-1** Quelle est l'unité de cellule : un lot de données lisible sans désérialisation, ou un ensemble d'entités créé à l'activation ? Que gagne-t-on, que perd-on pour l'identité et la mise à jour d'une entité ?
- **Q-2** Que signifie « activer » quand l'état de physique, de rendu et d'exécution ne sont plus créés par objet : quelles étapes peuvent être parallèles, lesquelles doivent attendre une frontière de frame ?
- **Q-3** Comment étaler l'activation sans la découper arbitrairement par acteur ou par composant : par tranches de temps, par lots d'entités, par étapes de pipeline ?
- **Q-4** Comment concilier priorité de tri et admission des demandes : file avec préemption, budget en octets, budget en temps ?
- **Q-5** Quelle hystérésis pour éviter les oscillations de chargement et de déchargement : rayon différent, délai, ou les deux ?
- **Q-6** Quel mécanisme de rattrapage quand le streaming est en retard, sans geler tout le jeu : ralentir, interdire un déplacement, afficher la représentation simplifiée, un rideau ?
- **Q-7** Quelle forme pour une bascule HLOD sans double mémoire : en retirer la source dès que le HLOD est prêt, ou garder les deux ?
- **Q-8** Une source de streaming est-elle une entité comme les autres ? Comment des sources distantes (clients, rejeu) sont-elles introduites ?
- **Q-9** Comment les couches de données et la réplication interagissent-elles quand la réplication est intégrée dès la conception de l'ECS ?
- **Q-10** Quelle partition fait la planification du serveur : mêmes cellules et mêmes sources, ou unité différente ?
- **Q-11** Quelle représentation relative pour le rendu : tuile plus décalage, double-flottant, ou origine mobile côté rendu seulement ? Quel coût en bande passante et en calcul par primitive ?
- **Q-12** La plage d'un monde cible dépasse-t-elle ce dont un jeu a besoin ? Quelle plage minimale doit être garantie sur Metal ?
- **Q-13** Comment garantir qu'aucune étape en simple précision (navigation, audio, scripts, animations) ne retire le bénéfice de la double précision ?
- **Q-14** Faut-il conserver deux modes d'instance de niveau (intégrée et à part) ou un seul modèle de composition suffit-il ?
- **Q-15** Comment rendre le cook de cellules incrémental sans charger chaque acteur : sur quelle empreinte de contenu ?
- **Q-16** Comment tenir le seuil d'erreur d'EX-24 : positions absolues en double, ou positions relatives à une origine locale avec un décalage en double ? Quel coût par lecture et par écriture, quel gain pour la compacité et le SIMD ?
- **Q-17** Qui recalcule les dérivés de rendu à un changement de transformation : un système en fin de frame sur les seules entités modifiées, ou à l'écriture ? Comment éviter que le coût croisse avec les primitives immobiles ?

## 15. Limites de cette spec

- Le comportement détaillé des constructeurs de HLOD (fusion, simplification, approximation, instances) n'a pas été lu : ils vivent dans un greffon d'utilitaires, seule leur interface est connue. **[à vérifier] — décisif pour le design** : la plus grande partie de ce que les HLOD apportent (simplification, fusion, instances, imposteurs) se joue là, et la qualité visible à distance en dépend.
- L'édition d'un monde plus grand que ce qui est chargé n'est décrite par aucune spec (modification d'un acteur dans une cellule non chargée, vue d'ensemble de l'éditeur, enregistrement par acteur) ; la spec `editeur` l'exclut aussi. Le design de P6 qui vise l'édition de tels mondes doit la faire lire d'abord.
- L'organisation historique de la grille de cellules n'a été lue qu'en survol ; seule l'organisation récente a été suivie de bout en bout.
- La réplication des couches de données et de la visibilité des niveaux est décrite par ses effets ; son protocole relève de la spec `reseau`.
- Le paysage en streaming et la construction de la navigation n'ont pas été lus ; la précision de la navigation en grande distance est levée par la relecture P1 (4.4, étape 5 : double, sommets locaux à la tuile).
- La conversion côté rendu est lue pour ce qui touche le stockage (4.4, étape 3 : matrices relatives par primitive calculées en double, origine de vue en double soustraite au monde, vérifications de tuile). Reste `[à vérifier]` : l'utilisation de ces valeurs dans le culling sur le GPU, Nanite et Lumen face au grand monde, car elles ne changent pas ce que le stockage doit porter.
- L'effet du grand monde sur la physique n'est connu que par le type de réel ; le traitement de grandes distances dans les structures d'accélération n'a pas été lu. [à vérifier] : ne touche pas le stockage des positions (qui reste double), relève de P5.
- Relecture P1 (2026-11-17) : ajouts 4.4, EX-24 à EX-26, Q-16 et Q-17 ; déplacement d'origine lu en entier (ce qui est décalé, refus, journal) ; audio non lu.
- Aucune mesure : les coûts sont des constats de lecture ; les budgets cités sont des valeurs par défaut lues.
- Le chargement asynchrone du paquet d'une cellule (désérialisation, priorités d'I/O) est renvoyé à la spec `assets-chargement-et-streaming`.
- La question « un blocage peut-il être évité par conception ? » relève du design, pas de cette spec.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les canaux sont ceux d'UE ; les actions sont décrites par leur effet.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou désactiver une source de streaming portée par un composant | action | script de jeu, code | partiel | pas de commande générique ; dépend du jeu |
| Interroger si le streaming est terminé pour une source, une zone ou un état | lecture | script de jeu, code | partiel | aucune commande console, aucune sortie structurée |
| Lire les sources de streaming courantes | lecture | console (vidage, hors build final), affichage de debug | partiel | texte pour humains, pas de format machine |
| Lire la liste des partitions du monde | lecture | console (vidage, hors build final) | partiel | idem |
| Lire l'état d'une cellule (déchargée, chargée, activée, visible) | lecture | affichage de debug 2D et 3D, code | non | pas de requête textuelle de l'état des cellules |
| Lire l'indicateur de performance du streaming | lecture | message à l'écran, code | partiel | hors build final pour l'affichage ; aucun événement |
| Afficher la grille, les sources, les couches, les détails de cellules, les performances, la légende | action | console (bascules, hors build final) | non | rendu à l'écran seulement |
| Changer la portée de chargement d'une grille à chaud | réglage | console (hors build final) | oui | pas de persistance |
| Régler le quota de chargement simultané | réglage | console, configuration | oui | |
| Régler le budget temps de la mise à jour de streaming | réglage | console, configuration | oui | |
| Régler les budgets d'ajout au monde (temps, granularités, adaptatif) | réglage | console, configuration | oui | |
| Régler la quantification de la position et de la rotation des sources | réglage | console, configuration | oui | |
| Régler les ratios et les facteurs d'avertissement du retard | réglage | console, configuration | oui | |
| Autoriser ou interdire le blocage sur streaming lent | réglage | console, configuration | oui | |
| Activer la mise à jour de streaming asynchrone ou l'optimisation de saut | réglage | console, configuration | oui | |
| Forcer une mise à jour toutes les N frames | réglage | console, configuration | oui | |
| Activer le streaming serveur et le déchargement serveur | réglage | configuration, réglage de monde, lecture seule au runtime | partiel | non modifiable en jeu |
| Régler la marge de sécurité du rayon de source côté serveur | réglage | console, configuration | oui | |
| Activer ou désactiver les transactions de visibilité client | réglage | configuration (expérimental) | partiel | |
| Changer l'état runtime d'une couche de données | action | console, script de jeu, API distante via script, code | oui | état effectif répliqué |
| Lire l'état d'une couche de données | lecture | console, script de jeu, code | oui | |
| Afficher les couches de données et leur temps de chargement | lecture | console (bascules) | non | écran seulement |
| Charger, décharger une instance de niveau | action | script de jeu, code, éditeur | partiel | pas de commande générique |
| Activer ou désactiver globalement les HLOD à l'exécution | réglage | console | oui | |
| Régler le préchauffage HLOD (activation, Nanite, texture virtuelle, nombre de frames) | réglage | console | oui | |
| Construire, reconstruire, obsolètes de HLOD | action | éditeur, ligne de commande de préparation | partiel | l'interface de l'éditeur reste le chemin principal |
| Convertir un monde en partitionné | action | ligne de commande de conversion, éditeur | partiel | |
| Générer le streaming (cellules) et cuire | action | ligne de commande de cook, éditeur | partiel | pas de commande fine par cellule |
| Charger une région en éditeur, épingler des acteurs | action | éditeur | non | interface graphique |
| Journal de génération du streaming | lecture | console, fichier | oui | texte, non structuré |
| Demander un recentrage d'origine | action | code, script de jeu | partiel | hérité, lié à World Composition ; refusé pendant une visibilité en attente |
| Lire l'origine courante du monde | lecture | code, script de jeu | partiel | |
| Régler le mode de données de primitive en grand monde | réglage | configuration au démarrage, lecture seule | non | impose un redémarrage ; défaut du code : tuile et décalage |
| Lire le dépassement de plage de précision | événement | assertion en développement | non | aucun événement exposé |
| Enregistrement et rejeu des sources de streaming | action | outil de rejeu de session, console | partiel | |

À corriger par le design : l'état des cellules, l'indicateur de performance, le résultat d'une requête de complétion et le dépassement de plage de précision ne sont accessibles que par un affichage ou par du code ; l'ajout d'un événement « cellule activée », « cellule déchargée », « streaming en retard » n'existe pas.
