# Spec — Animation de personnages (du clip aux sommets déformés)

| | |
|---|---|
| **Chantier** | P6b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; complétée le 2026-12-05 (cinématique inverse, reciblage, visages, recherche de mouvement, déformation de la racine, mélange par couches, os virtuels) |
| **Modules UE parcourus** | Engine (composants de mesh squelettique et skinné, animation, rendu de mesh squelettique, physique des squelettes), AnimGraphRuntime, AnimationCore, Renderer (extension de scène de skinning), greffons Animation (ACL, IK Rig et son reciblage, Full Body IK, Control Rig, RigLogic, PoseSearch, Motion Warping, Animation Warping, PhysicsControl, UAF en survol), AnimationBudgetAllocator, AnimationCore (solveurs), AnimGraphRuntime (contrôles squelettiques, mélange par couches, slots), outils de construction (activation d'ISPC par plateforme), configuration des plateformes (Nanite sur Metal) |
| **Design associé** | `docs/design/animation.md` |

## 1. Périmètre

Cette spec décrit comment Unreal 5.8 anime un personnage : les données (squelette, poses, clips, compression, courbes, événements), l'évaluation (mise à jour, mélange, machines d'état, synchronisation, threads), les économies (niveaux de détail, fréquence réduite, partage de pose, budget), la cinématique inverse et l'animation procédurale, le reciblage, le skinning et les morph targets, le couplage avec la physique (ragdoll), l'échange avec le rendu (matrices d'os, vecteurs de mouvement) et les foules. Elle recense aussi les **besoins** que couvre le graphe d'animation d'Unreal (le moteur Rust n'aura ni script visuel ni graphe de logique : seuls les besoins comptent, pas la forme). Complétée le 2026-12-05 : les solveurs de cinématique inverse et l'ensemble d'objectifs (IK Rig), le reciblage à l'exécution, les visages (évaluation d'un rig facial), la recherche de mouvement, les déformations de la racine, le mélange par couches et les créneaux de montage, les os virtuels, et les points de plateforme (vectorisation, Nanite sur Metal) font l'objet des flux D à G et des numéros qui les suivent.

Hors périmètre, couvert ailleurs : la physique en général (spec `physique`), la boucle de frame (`core-boucle-de-frame`), le modèle objet (`core-modele-objet`), le rendu en général (`renderer-*`, `geometrie-virtualisee`). Non couverts faute de lecture : les vêtements simulés (cloth), le mélangeur d'animations du séquenceur, l'audio, l'interface en jeu, les déformateurs graphiques et par apprentissage, la capture de mouvement en direct. Le chemin de skinning sur CPU n'est pas décrit (il existe comme repli).

## 2. Rôle du système

L'animation transforme un état de jeu (vitesse, intentions, événements, cibles) en une pose du squelette à chaque frame, puis en sommets déformés à l'écran. Ses responsabilités :

1. Stocker et compresser les clips, courbes et événements, et en extraire une pose à un instant donné pour les seuls os utiles.
2. Faire avancer le temps des lecteurs de clips, des montages et des machines d'état, et calculer des poids de mélange.
3. Mélanger les poses (par poids, par os, additif, par espace) et les courbes associées.
4. Appliquer des corrections procédurales : cinématique inverse, regard, ressorts, simulation légère.
5. Recibler une animation d'un squelette vers un autre de proportions différentes.
6. Émettre des événements d'animation (sons, effets, états de jeu) et le déplacement de racine (root motion).
7. Coupler l'animation à la physique : os cinématiques, ragdoll, mélange animation/simulation.
8. Calculer les matrices d'os, les morph targets, et fournir au rendu ce qu'il faut pour déformer, culler et produire les vecteurs de mouvement.
9. Décider à quelle fréquence et avec quelle précision chaque personnage est animé (LOD, fréquence réduite, budget).
10. Offrir un chemin allégé, entièrement sur GPU, pour animer des milliers d'instances.

Le reste du moteur en dépend : le mouvement de personnage (root motion), le gameplay (événements, courbes), la physique (corps cinématiques), le rendu (matrices, bornes, vecteurs de mouvement), le réseau (montages répliqués) et l'éditeur (aperçu, outils de reciblage et de compression).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Skeleton | Squelette partagé : hiérarchie d'os nommés, pose de référence, os virtuels, sockets, modes de reciblage par os | Un asset par famille de personnages ; plusieurs meshes peuvent le partager |
| Skeletal Mesh | Mesh déformable lié à un squelette, avec LODs, poids de peau, morph targets | Possède sa propre liste d'os (sous-ensemble ordonné du squelette) |
| Animation Sequence | Clip : pistes par os à cadence fixe, courbes, événements, marqueurs | Source brute en éditeur, données compressées au runtime |
| Animation Blueprint | Graphe d'animation : nœuds qui produisent une pose, machines d'état | Le moteur Rust n'aura pas cette forme ; on retient les besoins (section 14) |
| State Machine | Ensemble d'états (chacun produit une pose) et de règles de transition | Transitions par fondu, inertialisation ou graphe personnalisé |
| Montage | Séquence jouée sur demande du gameplay, avec sections, slots et fondus | Passe par un nœud « slot » dans le graphe |
| Blend Space | Échantillon de clips indexés par 1 ou 2 paramètres, interpolés | Variante « aim offset » additive |
| Sync Group / marqueurs | Synchronisation de plusieurs lecteurs par position relative ou marqueurs de phase | Un « chef » de groupe pilote les suiveurs |
| Animation Notify | Événement posé sur le temps d'un clip (instantané ou avec durée) | Objet avec callbacks, déclenché sur le thread de jeu |
| Root Motion | Déplacement de l'os racine extrait de l'animation et appliqué à l'acteur | Impose une mise à jour plus stricte |
| Inertialization | Transition qui extrapole un décalage de pose en le faisant décroître, sans mélanger deux graphes | Technique publiée (GDC 2018) |
| Control Rig | Rig procédural décrit par un graphe d'unités exécuté par une machine virtuelle | Autorisé en nœud de graphe d'animation |
| IK Rig / IK Retargeter | Définition de chaînes et d'objectifs IK ; reciblage par chaînes et pile d'opérations | Greffon |
| Physics Asset | Corps rigides et contraintes attachés aux os d'un squelette | Sert au ragdoll, aux collisions et aux bornes |
| Skin Cache | Passe de calcul GPU qui écrit une fois par frame les sommets déformés | Réutilisée par toutes les passes de rendu |
| Morph Target | Déformation de sommets pondérée par un poids | Utilisée pour les visages et les correctifs |
| Update Rate Optimization (URO) | Réduction de la fréquence de mise à jour et d'évaluation selon l'importance à l'écran | Opt-in par composant |
| Animation Budget Allocator | Greffon qui répartit un budget en millisecondes entre les personnages | Mesure le thread de jeu |
| RigLogic / MetaHuman | Évaluateur de rigs faciaux : contrôles vers joints, morphs et cartes animées | Bibliothèque SIMD |
| Anim Bank (et évaluateur de séquences GPU) | Fournisseurs de transformations d'os calculées sur GPU pour des instances nombreuses | Nouveautés de 5.8 |
| UAF (Unreal Animation Framework) | Cadre d'animation orienté flux de données, expérimental | Désactivé par défaut |
| Two Bone IK, FABRIK, CCD IK, Leg IK, Look At | solveurs de cinématique inverse : à deux os analytique, chaîne par aller-retour de positions, chaîne par rotations successives, plusieurs jambes avec charnière, orientation vers une cible | Contrôles squelettiques du graphe ; les trois premiers viennent d'une bibliothèque réutilisable hors graphe |
| IK Rig | ensemble nommé d'objectifs (buts de position et de rotation attachés à des os), de chaînes d'os et de solveurs ordonnés | Greffon ; utilisable dans le graphe, par le reciblage et par le rig procédural |
| Full Body IK | solveur du corps entier par contraintes de position, avec masses, limites et angles préférés | Greffon ; utilisé par l'ensemble d'objectifs comme un de ses solveurs |
| Retarget Pose | pose de départ propre au reciblage, stockée par squelette source et cible (jambes écartées, bras tendus…) | Comparée à la pose de référence pour calculer les décalages |
| Op (opération de reciblage) | étape ordonnée de la pile de reciblage : racine, bassin, chaînes FK, chaînes IK, contrainte au sol, plantage par vitesse, foulée, courbes… | Chaque opération a un seuil de LOD |
| DNA (RigLogic) | fichier de définition d'un rig facial : contrôles, joints, morphs, cartes animées, comportements appris | Lu à l'import ; partagé entre instances |
| Pose Search, Motion Matching | recherche, dans une base de clips indexés, de la pose la plus proche d'un état demandé (pose passée, trajectoire, vitesses) | Greffon ; nœud du graphe |
| Motion Warping | déformation du déplacement de racine d'un clip pour atteindre une cible | Greffon ; piloté par un état de notification |
| Animation Warping | nœuds de foulée, d'orientation, de pente, de placement des pieds, de direction | Greffon |
| Layered Blend per Bone, Slot | mélange d'une couche sur une branche du squelette ou un masque de poids par os ; point d'insertion d'un montage dans le graphe | Nœuds du graphe |
| Virtual Bone | os fictif défini par un lien entre deux os réels | Les clips stockent leurs pistes |

## 4. Flux de bout en bout

### Flux A — un personnage jouable évalué sur CPU, rendu en GPU skinning

1. **Début de frame, thread de jeu.** La tick du composant de mesh squelettique démarre en groupe pré-physique. Elle commence par calculer si le mesh a été « récemment rendu » (sa dernière date de rendu est dans la seconde écoulée), puis met à jour son LOD prédit : c'est le LOD minimal demandé par le renderer à la frame précédente. Si le composant utilise la réduction de fréquence, un suivi partagé entre tous les composants du même acteur décide une seule fois par frame du taux de mise à jour et du taux d'évaluation (voir section 6).
2. **Mise à jour de l'instance d'animation, thread de jeu.** Si la mise à jour est permise, le composant appelle la mise à jour de l'instance d'animation. Dans l'ordre : les montages avancent (toujours sur le thread de jeu), les groupes de synchro des montages sont testés, l'état des montages est copié dans la donnée d'évaluation ; puis le code « natif » et le code de script d'animation de l'instance lisent le monde de jeu (vitesse, direction, état) et écrivent des variables. Une seconde voie existe, déclarée sûre pour l'exécution parallèle : une mise à jour native et une mise à jour de script « sûre pour les workers », appelées sur le worker juste avant la mise à jour du graphe, seulement quand les nœuds concernés sont pertinents ; elles ne doivent pas lire le monde de jeu, seulement les données déjà copiées dans le proxy. Les deux voies coexistent ; la voie thread de jeu reste la voie documentée pour rassembler les données. Le proxy de l'instance copie ensuite ce dont le graphe a besoin (transformées du composant et de l'acteur, dilatation du temps, LOD).
3. **Mise à jour du graphe, worker ou thread de jeu.** La mise à jour de graphe (avance des temps des lecteurs de clips, poids des nœuds, évaluation des règles de transition, enregistrement des poids d'état) est normalement déportée sur un worker, dans la même tâche que l'évaluation. Elle s'exécute immédiatement sur le thread de jeu dès qu'une condition l'exige : root motion issu de « toute l'animation » demandé par le mouvement de personnage, delta de temps nul, instance qui interdit le travail parallèle, débogage.
4. **Décision d'évaluation, thread de jeu.** La phase de rafraîchissement des os recalcule la liste des os requis si le LOD a changé, puis décide : évaluer, sauter l'évaluation (réduction de fréquence), ou interpoler entre la dernière pose et la nouvelle. Les tampons de pose du composant sont échangés avec un contexte d'évaluation, puis **une tâche par composant** est lancée sur le TaskGraph, accompagnée d'une **tâche de complétion épinglée au thread de jeu**. La tick du composant ne se termine qu'à la fin de cette complétion.
5. **Évaluation, worker.** La tâche exécute la mise à jour de graphe restante, puis l'évaluation : parcours récursif du graphe depuis le nœud racine ; chaque nœud pose son résultat dans un contexte de pose (os requis seulement, courbes, attributs) alloué sur une pile mémoire de la tâche. Les lecteurs de clips décompressent les seuls os requis à l'instant demandé, applique le reciblage, puis les nœuds mélangent. Les nœuds de contrôle squelettique convertissent la pose en espace composant, résolvent, et mélangent leur résultat par alpha. Un second graphe (post-traitement, attaché au mesh) peut retraiter la pose. La pose locale est finalisée (translation de racine), puis la cinématique directe produit les transformées en espace composant, avec renormalisation des rotations.
6. **Complétion, thread de jeu.** La pose revient dans le composant : post-mise à jour de l'instance (bascule des tampons lecture/écriture du proxy, extraction du root motion accumulé, file de notifies), copie des courbes dans les poids de morph targets et les paramètres de matériaux, puis, si le personnage a des corps physiques, mise à jour des os cinématiques de la physique. Sans mélange physique à venir, le composant « finalise » : bascule du double tampon d'os (en sauvegardant l'ancien pour les vecteurs de mouvement), mise à jour des enfants attachés à un socket, des chevauchements, des bornes, puis marquage « transformation de rendu » et « données dynamiques de rendu » sales. Les notifies sont ensuite distribués : ils peuvent tout faire sur le composant, y compris le détruire.
7. **Envoi au rendu.** En fin de frame, si le mesh a été rendu récemment (ou en première mise à jour), les données dynamiques partent vers l'objet de rendu du mesh : transformées d'os en espace composant, poids de morph, LOD, mode de calcul du « précédent ». La donnée est prise dans un pool par tranches de nombre d'os. Elle est posée dans une file d'opérations (ajout, mise à jour, retrait) alimentée par le gameplay et vidée une fois par frame par le renderer.
8. **Rendu, worker puis GPU.** Une tâche de préparation de scène traite les opérations en étapes : filtrage, étapes en ligne, déformateurs de mesh, skin cache, envoi. Pour chaque mesh : les os requis du LOD (plus les os des ombres) sont convertis en matrices « référence vers local » (transformée composant fois inverse de la pose de référence), puis écrits à raison de trois vecteurs de quatre flottants par os dans un tampon pris dans un pool ; la même opération est refaite pour les transformées précédentes (vecteurs de mouvement). Les morph targets actifs sont appliqués par calcul GPU. Le skinning proprement dit est fait soit dans le vertex shader, soit par le skin cache, soit par la passe de skinning de l'extension de scène (meshes Nanite et instances).
9. **Pose physique éventuelle.** Si des corps du Physics Asset ont un poids de mélange non nul, le sens est inversé : après la simulation, la pose des os simulés est relue (lecture verrouillée de la scène physique), remise en local par rapport au parent, mélangée à l'animation par poids de corps, et la finalisation de l'étape 6 est repoussée après la physique.

### Flux B — rien ne change, personnage hors champ, personnage éloigné

- **Personnage invisible.** Selon l'option de tick par visibilité (cinq modes), le composant continue de tout faire (défaut), ne met à jour que la pose sans rafraîchir les os, ne tick que les montages, ou ne tick rien. La notion de visibilité vient de la date de dernier rendu : la décision est prise avec une à plusieurs frames de retard.
- **Personnage lointain avec réduction de fréquence.** Les seuils par défaut sont deux paliers de taille à l'écran (0,24 puis 0,12) donnant une évaluation toutes les 1, 2 ou 3 frames ; hors champ, le taux de base est 4. Les composants d'un même acteur sautent la même frame, décalés par « paniers » pour étaler la charge. Le temps sauté s'accumule et est rejoué à la frame suivante (mode « traînée »), ou anticipé (mode « regard en avant », utilisé avec le root motion). Les frames sautées peuvent être interpolées entre deux poses évaluées, tant que le taux d'évaluation reste inférieur à 4. Un personnage contrôlé par un joueur n'est jamais réduit ; un personnage dont le root motion doit être exact non plus.
- **Instance dont le graphe ne change pas.** Il n'existe pas de mécanisme général qui détecte « aucune entrée n'a changé » : une instance visible non réduite est mise à jour et évaluée à chaque frame même immobile. Seuls le cache de pose du mode réduction de fréquence, la mise à jour sautée et le cas « pose non requise » évitent le travail.

### Flux C — foule animée sur GPU

Un composant d'instances skinnées porte des milliers d'instances (transformée, index d'animation, données personnalisées). Aucun graphe ne s'exécute. Un fournisseur de transformations (banque d'animations pré-échantillonnées, ou évaluateur de séquences et de Blend Spaces sur GPU) est enregistré auprès de l'extension de scène de skinning. À chaque frame, le renderer alloue des plages dans des tampons persistants à l'échelle de la scène, envoie les en-têtes et les paramètres de lecture (temps, taux, poids) par scatter, puis des shaders de calcul évaluent la pose de chaque instance et écrivent les matrices d'os dans un tampon global lu par le vertex shader ou par Nanite. Le temps de lecture d'une animation « auto-jouée » se déduit de l'horloge du monde : aucune donnée par frame n'est envoyée.

### Flux D — correction par cinématique inverse (un pied posé sur le sol, une main sur une poignée)

1. **Entrées, worker.** Le jeu fournit, par copie dans le proxy de l'instance, des cibles : positions ou transformées d'effecteurs, de cibles de pôle (direction du genou ou du coude), de regard ; des alphas booléens, flottants ou issus d'une courbe ; des seuils de LOD par nœud. Rien n'est lu dans le monde depuis le worker.
2. **Enveloppe commune, worker.** Chaque contrôle squelettique reçoit la pose locale issue du graphe, la convertit en espace composant pour les seuls os utiles, applique son solveur, mélange le résultat avec l'entrée selon l'alpha, puis reconvertit. Un nœud sous son seuil de LOD, ou d'alpha nul, ne s'exécute pas.
3. **Solveur à deux os.** Résolution analytique d'une chaîne de trois points : racine, articulation, bout. Elle ne déplace que les **positions** ; l'orientation du dernier os est à régler à part. Une cible de pôle fixe le plan de la flexion. L'étirement est optionnel, avec un rapport de départ (1 = longueur d'origine) et une échelle maximale.
4. **Solveurs itératifs.** Aller-retour de positions sur une chaîne, ou rotations os par os depuis le bout ; chacun s'arrête à une précision absolue ou à un nombre maximal d'itérations (valeurs du code : une unité de distance et dix itérations pour les deux ; le solveur de plusieurs jambes : un centième d'unité et douze itérations, avec une « douceur » qui adoucit l'approche de l'extension complète, désactivée par défaut). Les rotations limitées par os sont optionnelles. Le solveur de plusieurs jambes gère une charnière par genou (axe, refus du pli arrière, angle minimal, torsion pilotée par une courbe).
5. **Ensemble d'objectifs.** Un asset séparé liste les objectifs nommés (but, os associé, alpha), les chaînes d'os et une liste ordonnée de solveurs : pôle, membre, corps entier, déplaceur de corps (translations et rotations du bassin pondérées par axe), pose forcée d'un os, membre étirable. À chaque résolution : pose locale recalculée depuis la globale, objectifs convertis en espace composant et mélangés vers la pose d'entrée selon leur alpha, solveurs exécutés dans l'ordre. Le corps entier est résolu par contraintes de position (valeurs du code : vingt itérations, zéro sous-itération, multiplicateur de masse 1, rotation maximale de trente degrés par itération, sur-relaxation 1,3, racine d'abord tirée en moyenne vers les effecteurs, étirement interdit). Un changement du jeu d'objectifs en cours de route force une réinitialisation complète **dans** la résolution, avec sauvegarde et restauration de la pose d'entrée. La sortie est copiée hors du solveur (le code porte la mention de retirer cette copie).
6. **Rig procédural.** Un rig exécuté par une machine virtuelle sur une hiérarchie de contrôles, déclenché par des événements (construction, résolution vers l'avant, application des valeurs additives), peut être placé dans le graphe ; il s'évalue dans la tâche du worker. Il consomme les mêmes entrées (courbes, cibles) et produit une pose CPU.

### Flux E — reciblage à l'exécution (un clip fait pour un squelette joué par un autre)

1. **Préparation.** À l'initialisation, une paire de squelettes (source, cible) est validée ; les chaînes d'os nommées de chaque ensemble d'objectifs sont résolues en listes d'os ; les chaînes source et cible sont appariées soit par nom exact, soit par nom proche (distance d'édition entre noms, sans casse), soit à la main. L'initialisation peut échouer pour de nombreuses raisons, signalées dans un journal.
2. **Pose source.** Le nœud du graphe lit la pose d'un **autre composant de mesh squelettique** (supposé évalué **avant** l'instance courante) ou d'un autre point du graphe. Cette pose est exprimée en espace composant, sans échelle ; une opération de mise à l'échelle de la source applique un facteur, hors du reciblage, pour ne pas le doubler.
3. **Pile d'opérations.** Le reciblage repart de la **pose de reciblage** de la cible. Les opérations tournent dans l'ordre de la pile, chacune dans une ou plusieurs phases (avant les enfants, exécution, après le parent) et chacune avec un seuil de LOD au-delà duquel elle est sautée ; les opérations couvrent : la racine, le bassin (mouvement horizontal et vertical pondéré, contrainte au sol qui abaisse le bassin quand la source est plus basse que la pose de référence), les chaînes **FK** (sept modes de rotation : aucune, interpolée par abscisse normalisée, un-pour-un, un-pour-un inversé, calquée sur la forme, calquée avec mise à l'échelle, locale copiée ; cinq modes de translation : aucune, mise à l'échelle globale, absolue, étirement uniforme ou non uniforme de la longueur), les chaînes **IK** (but placé à l'emplacement retargeté ou mélangé vers celui du bout de la chaîne source, avec décalages statiques, échelle de la translation et de la longueur), une contrainte au sol (hauteur du but fondue vers la source sous un seuil, orteils et pied avec dimensions), un plantage par vitesse (le but ne bouge plus tant que le bout source est lent, avec un ressort critique ou un retour direct), une déformation de la foulée (échelle, écartement, rapprochement des buts, orientation déduite des buts, d'une chaîne ou de la racine), et l'exécution d'un ensemble d'objectifs complet.
4. **Sortie.** La pose globale de la cible est rendue ; le nœud la convertit en pose locale. Le reciblage peut aussi être **exporté en clips** hors ligne par les outils (c'est le chemin sans coût à l'exécution).
5. **Chemin ancien.** Les modes de reciblage par os du squelette (cinq modes de translation par os : celle du clip, celle fixe du squelette, celle du clip mise à l'échelle des proportions, celle du clip plus la différence avec la pose de reciblage en additif, et l'application des écarts d'orientation et d'échelle de la pose de référence) restent la méthode pour des squelettes très proches ; la section 5 décrit leurs entrées.

### Flux F — visages (un rig facial avec des centaines de contrôles)

1. **Entrées, worker.** Les contrôles de visage arrivent comme des **courbes nommées**, bornées entre zéro et un, issues d'un clip ou du jeu. Une table construite à partir du fichier de définition donne, pour chaque nom de courbe de contrôle, un index ; chaque image, l'union par nom des courbes d'entrée et de cette table est recalculée, sauf si le nœud est réglé pour **mettre en cache** les index, ce qui n'est sûr que si l'ordre et le nombre des courbes ne varient pas.
2. **Calcul, worker.** Une bibliothèque autonome évalue le rig pour le LOD courant de l'instance : contrôles bruts vers contrôles dérivés, comportements appris par apprentissage automatique (option, multithread réglable), comportements à fonctions radiales, torsion et balancement de joints, tables conditionnelles `[à vérifier : ordre exact des étapes]` ; la sortie est une liste de **deltas** de joints (translation, rotation en Euler ou en quaternion, échelle), des poids de morphs et des poids de **cartes animées** (poids de textures de détail comme les rides). Les parties à charger (joints, morphs, cartes, comportements) sont des interrupteurs. Le calcul se fait en scalaire, SSE, AVX ou NEON (ou « n'importe quel vecteur »), en flottants ou en demi-flottants, au choix **par plateforme** ; des seuils d'élagage retirent les deltas négligeables.
3. **Application.** Les deltas de joints sont appliqués à la pose locale (avec cache des correspondances d'os par LOD) ; les poids de morphs et de cartes sont écrits comme **courbes** dans la pose de sortie ; le reste de la chaîne (copie des courbes vers les poids de morphs et les paramètres de matière) est celle du flux A. Un nœud peut ne tourner que jusqu'à un LOD donné.
4. **Données.** Le fichier de définition est lu une fois et partagé ; chaque instance garde ses tampons. Un cadre d'évaluation parallèle expérimental (UAF) reprend la même bibliothèque `[à vérifier]`.

### Flux G — recherche de mouvement et déformation de la racine

1. **Indexation, éditeur et cuisson.** Une base de clips est indexée selon un schéma qui liste des canaux (pose à des instants, trajectoire passée et future, vitesses, phase, distance, courbes, durées jusqu'à un événement) ; chaque clip est échantillonné à la cadence du schéma (30 Hz par défaut dans le code), éventuellement en version miroir ; l'index (vecteurs normalisés, arbre de recherche) est un résultat dérivé mis en cache d'après un hachage.
2. **Requête, worker.** À chaque mise à jour, le nœud construit un vecteur de requête depuis l'historique de poses du personnage et la trajectoire prévue par le jeu, puis cherche : soit par parcours exhaustif, soit (défaut) par projection sur quatre composantes principales et arbre kd à feuilles de seize, avec les deux cents voisins les plus proches réévalués au coût complet ; il choisit le meilleur, en tenant compte d'un biais qui favorise la pose en cours (biais de coût négatif d'un centième par défaut, code), d'un biais de base et d'un seuil de saut. Un espacement minimal entre deux recherches existe (zéro par défaut : chaque mise à jour).
3. **Raccord.** Le saut vers la nouvelle pose se fait par inertialisation (un nœud doit suivre) ou par une pile de mélange interne ; la durée de raccord par défaut est deux dixièmes de seconde (code).
4. **Déformation de la racine.** Pendant la fenêtre d'une notification, le déplacement de racine d'un clip est déformé pour atteindre une cible fournie par le jeu, avec un rapport maximal de vitesse par rapport à l'original (zéro : aucune limite). Des nœuds de foulée, d'orientation, de pente, de placement des pieds et de direction existent à part `[à vérifier : leur fonctionnement interne]`.

### Flux H — mélange par couches et créneau de montage

Un mélange par couche d'os prend une pose de base et une ou plusieurs couches, chacune avec un masque de poids par os (ou un filtre de branches), mélange les rotations en espace composant ou local, et peut ne pas mettre à jour la base avant les couches. Un créneau de montage ne tourne que si son poids dans la frame est non nul ; sinon il passe la pose source telle quelle. Les poids sont ceux calculés par l'avance des montages du tick (INV-7).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Variables d'état (vitesse, direction, flags), paramètres de Blend Spaces | Gameplay, mouvement de personnage | Chaque frame, thread de jeu | Copiées dans le proxy ; lire le monde depuis un worker est interdit sauf cas déclarés sûrs |
| entrée | Ordres de montage, sections, taux, arrêt | Gameplay, abilities, réseau | Événementiel | Les montages avancent toujours sur le thread de jeu |
| entrée | Requêtes de transition nommées | Gameplay | Événementiel | File bornée (32 par machine), avec expiration |
| entrée | Cibles IK, regard, poids d'alpha, courbes d'entrée | Gameplay, rig | Chaque frame | Alpha par nœud : booléen, flottant ou courbe |
| entrée | Mouvement de l'acteur (déplacement ordinaire ou téléportation, qui se distinguent par un mode de déplacement transmis avec l'événement) | Composants de scène | Événementiel | Réinitialise les dynamiques (ressorts, traînées) |
| entrée | État du Physics Asset : poids de mélange par corps, simulation par os | Gameplay, physique | Événementiel | Piloté par nom d'os |
| entrée | Demande de LOD prédit | Renderer (frame précédente) | Chaque frame | Retard d'une frame |
| sortie | Pose en espace composant (transformations double précision) | Composant, sockets, gameplay, physique | Chaque évaluation | Source des requêtes de bone / socket |
| sortie | Root motion accumulé | Mouvement de personnage | Par mise à jour | Forcé sur thread de jeu dans certains modes |
| sortie | Notifies et marqueurs | Gameplay, audio, effets | Après la finalisation de pose | Callbacks virtuels sur le thread de jeu |
| sortie | Courbes (matériaux, morphs, gameplay) | Matériaux, morph targets, gameplay | Chaque évaluation | Clés par nom |
| sortie | Os cinématiques | Physique | Chaque évaluation | Corps du Physics Asset |
| sortie | Bornes du mesh | Culling, streaming | Chaque finalisation | Fixes ou issues du Physics Asset, pas de la pose |
| sortie | Données dynamiques de rendu (os, morphs, LOD, mode précédent) | Renderer | Chaque frame si visible récemment | Voir flux A étape 7 |
| sortie | Matrices d'os en GPU, tampon courant et précédent | Shaders de skinning, Nanite, lancer de rayons | Chaque frame | 3x4 flottants par os |

## 6. Modèle d'exécution

**Threads.** Le thread de jeu possède l'instance d'animation, les montages, les notifies, les corps physiques et l'état du composant. Un worker du TaskGraph possède le proxy de l'instance et le graphe pendant la tâche d'évaluation, et y exécute aussi la mise à jour native ou de script déclarée sûre pour les workers (sans lecture du monde de jeu). Un thread du renderer (ou des tâches de préparation de scène) possède les objets de rendu et les tampons GPU. Les échanges se font par échange de tampons (pose, courbes, attributs), double tampon lecture/écriture du proxy et numéros de révision des os.

**Granularité.** L'unité de parallélisme est **le personnage** : une tâche d'évaluation et une tâche de complétion par composant, plus éventuellement une tâche de mélange physique. Il n'y a pas de parallélisme à l'intérieur d'un personnage (le graphe est évalué de façon récursive, en un seul fil) ni de regroupement de personnages dans une même tâche. [à vérifier : existence d'un regroupement dans les chemins non lus]

**Ordre dans la frame.** La mise à jour (thread de jeu) précède l'évaluation (worker), qui précède la complétion (thread de jeu) ; la tick du composant démarre avant la physique et, par défaut, se termine après elle si le personnage n'a pas besoin de la physique pour finir sa pose. Avec un mélange physique actif, la finalisation est repoussée après la fin de la physique ; le mélange peut lui-même être une tâche parallèle suivie d'une complétion sur le thread de jeu.

**Ce qui peut tourner en parallèle.** La mise à jour de graphe et l'évaluation de personnages distincts ; le mélange physique ; la préparation des matrices d'os et leur écriture dans les tampons GPU ; les passes GPU. **Ce qui ne le peut pas :** les montages, le code d'état « natif » et le code de script d'animation (lecture du monde), la distribution des notifies, la finalisation (bornes, enfants par socket, chevauchements), la lecture/écriture de la scène physique pendant le mélange (verrou de lecture), le changement de LOD (qui attend la tâche en cours avant de recalculer les os requis).

**Économies.** Quatre mécanismes coexistent : le LOD (moins d'os requis, nœuds désactivés par seuil de LOD, événements filtrés par LOD) ; la réduction de fréquence ; le tick par visibilité ; le partage de pose entre composants (voir ci-dessous). Le greffon de budget ajoute une régulation globale.

**Réduction de fréquence.** Décidée par acteur, une fois par frame, à partir du plus gros facteur de distance (taille à l'écran) des composants visibles, du plus petit LOD, de la présence d'un contrôleur joueur et du root motion. Une table LOD vers nombre de frames sautées peut remplacer les seuils de taille. Elle est **désactivée par défaut au niveau du composant**, même si l'interrupteur global est actif. Sauter une mise à jour signale une durée accumulée à rejouer ; les nœuds qui dépendent du temps (machines d'état, notifies) voient donc de grands pas de temps.

**Budget en millisecondes.** Un greffon (composants d'un type particulier) classe les personnages par « importance », décide de leur taux de tick, active l'interpolation quand la charge dépasse le budget (1 ms par défaut), distingue les composants « toujours ticks », limite les composants hors champ ticks (4) et lisse la pression pour éviter de changer d'avis trop vite (trente frames d'hystérésis). Il mesure le temps passé sur le **thread de jeu** (tick et complétion), pas le travail des workers.

**Partage de pose.** Un composant « suiveur » ne s'évalue pas : il recopie les transformées en espace composant d'un composant « chef » par table de correspondance d'os (nom contre nom), suit son LOD par défaut, peut reprendre ses courbes de morphs et de matériaux et ses bornes. Utile pour les personnages modulaires (corps, tête, vêtements en meshes séparés). Il n'y a pas de chaîne de chefs (le chef est toujours le sommet). Chaque suiveur recalcule néanmoins ses propres matrices d'os pour le rendu, sur CPU.

**Mise à jour des meshes côté rendu.** Depuis 5.8, les mises à jour de meshes passent par un « updater » : des canaux de files d'opérations, remplies par n'importe quel thread sous verrou lecteur partagé, vidées une fois par frame sous verrou exclusif, traitées en étapes avec événements de tâches, enregistrées dans une liste de commandes asynchrone.

**Foules GPU.** Les instances ne passent pas par l'instance d'animation. Le fournisseur de transformations est interrogé par le renderer ; il décide par instance d'un temps de lecture, de poids et d'un indice de séquence ; il s'arrête d'animer sous une taille à l'écran (0,1 par défaut, réglable par composant, désactivable).

## 7. Mémoire

- **Transformation d'os en CPU :** rotation quaternion, translation, échelle 3D non uniforme, en **double précision**, soit 96 octets par os (trois registres vectoriels de quatre doubles). Une pose compacte sur la pile d'évaluation contient un tel élément par os requis ; la pose complète du composant (espace local, espace composant, copies en cache pour la réduction de fréquence, tampons du contexte d'évaluation, copie « précédente » pour les vecteurs de mouvement) en contient jusqu'à cinq jeux de la taille du squelette.
- **Pile mémoire par tâche :** poses, courbes et attributs d'évaluation sont alloués sur une pile par tâche, libérée en bloc à la fin de l'évaluation. L'évaluation de graphe fait peu d'allocations de tas ; elles viennent des conteneurs du composant, des courbes copiées dans des tableaux « tas », des tableaux de poids de morphs (taille = nombre total de morphs du mesh, remis à zéro à chaque évaluation, même si aucun n'est actif) et des copies de tableaux d'os vers le rendu.
- **Instance d'animation :** les nœuds du graphe sont des structures dans l'objet d'instance ; les liens entre nœuds sont des indices ou pointeurs suivis à chaque parcours (indirections sur le chemin chaud). Les machines d'état gardent une pose en cache par état actif, des tableaux de transitions actives, des files d'événements de transition.
- **Données de rendu par frame :** un objet de données dynamiques par mise à jour et par mesh, pris dans un pool en cinq tranches (jusqu'à 64, 128, 256, 512, plus de 512 os) avec un budget par défaut de 4 Mo ; chaque objet contient les matrices en flottants (4x4 en CPU, écrites en 3x4 sur GPU) courantes et précédentes.
- **Tampons GPU d'os :** trois vecteurs de quatre flottants par os (48 octets) ; en mode tampon unifié par LOD, deux tampons (courant, précédent) permutés d'une frame à l'autre ; ils viennent d'un pool où la réutilisation est retardée de quelques frames. L'extension de scène utilise des tampons persistants à plages allouées, avec défragmentation.
- **Clips :** pistes compressées par codec (formats par piste à 12 à 96 bits par composante, ou codec ACL avec bases de données streamées) ; courbes compressées par un codec séparé ; attributs non compressés. Les clips GPU sont ré-échantillonnés à 30 Hz au plus par défaut, stockés en poses globales à 32 octets par os et par clé (16 en demi-précision en option) ; un envoi progressif par niveaux (quart, moitié, plein débit) et un budget d'envoi (32 images par frame) évitent les pics.
- **Morph targets :** deltas de sommets creux, quantifiés et empaquetés en bits par lots ; un tampon de cumul par vertex de six entiers par LOD actif.
- **Durées de vie :** les instances d'animation et leurs proxys vivent autant que le composant ; les poses d'évaluation vivent le temps d'une tâche ; les données dynamiques de rendu vivent jusqu'à la mise à jour suivante.

## 8. Invariants

- **INV-1.** Les os d'un squelette sont ordonnés : un parent précède toujours ses enfants ; la cinématique directe, le mélange physique et les solveurs en dépendent.
- **INV-2.** Trois espaces d'index d'os coexistent (squelette, mesh, pose compacte des os requis) ; toute pose est indexée dans le dernier, avec des tables de conversion mises à jour à chaque changement de LOD.
- **INV-3.** L'évaluation ne lit que les os requis du LOD courant ; les autres os restent à leur dernière valeur ou à la pose de référence, et le skinning reporte leur poids sur un ancêtre.
- **INV-4.** Les rotations sont renormalisées après chaque mélange à plusieurs sources et après chaque multiplication de hiérarchie.
- **INV-5.** Un clip additif est interprété comme un delta par rapport à une pose de base ; mélanger un additif avec un non-additif sans conversion est invalide.
- **INV-6.** Les matrices d'os envoyées au rendu pour la frame N correspondent à une pose évaluée pas plus récente que la finalisation de la frame N ; l'état précédent correspond à la finalisation précédente (révisions numérotées).
- **INV-7.** Les montages avancent avant le graphe ; les poids de slots lus par le graphe viennent de l'avancée du même tick.
- **INV-8.** Un composant n'a qu'une tâche d'évaluation à la fois ; tout changement qui invaliderait l'état partagé (LOD, os requis, maillage) attend la fin de cette tâche.
- **INV-9.** Les événements d'animation sont mis en file pendant la mise à jour et ne sont distribués qu'après la pose finalisée, sur le thread de jeu.
- **INV-10.** Les poids de mélange d'un nœud sont dans [0, 1] et sont considérés comme nuls sous un seuil d'environ 1e-5 ; un nœud de poids nul n'est ni mis à jour ni évalué.
- **INV-11.** Une pose physique n'écrase l'animation que pour les corps simulés, ou cinématiques si l'option correspondante est activée, et au prorata du poids de mélange du corps.

## 9. Cas limites et pièges

- **CL-1. Changement de LOD.** Le LOD prédit vient de la demande du renderer à la frame précédente. Quand il change, le composant attend la tâche d'évaluation en cours, recalcule la liste des os requis, remet la pose locale à la pose de référence, invalide les caches d'os de tout le graphe, qui se reconstruisent par parcours complet à la prochaine évaluation. Piège : stalle sur le thread de jeu et pose de référence visible si le graphe n'est pas ré-évalué le même frame.
- **CL-2. Root motion.** Quand le mouvement de personnage veut un root motion issu de toute l'animation, la mise à jour de graphe est exécutée immédiatement sur le thread de jeu ; ce mode empêche aussi la réduction de fréquence normale (mode « regard en avant »). Piège : un seul personnage joueur annule le parallélisme de son graphe.
- **CL-3. Delta de temps nul.** Un tick à delta zéro (utilisé pour forcer une évaluation) impose la mise à jour immédiate sur le thread de jeu.
- **CL-4. Réduction de fréquence et temps.** Le temps sauté est rejoué d'un coup : les machines d'état voient de grands pas (transitions manquées ou sautées, plusieurs transitions chaînées en une frame jusqu'à la limite de 3) et les notifies sont tirés en rafale. L'interpolation des frames sautées mélange les poses locales puis refait la cinématique directe, mais les courbes et attributs sont interpolés à part.
- **CL-5. Interpolation désactivée à partir d'un taux de 4.** Au-delà, la pose est figée entre deux évaluations.
- **CL-6. Instance sans mise à jour avant évaluation.** Une évaluation qui n'a pas été précédée d'une mise à jour (parce qu'elle a été sautée) force une mise à jour de durée nulle ; sinon les slots de montage rendraient un état périmé.
- **CL-7. Notify destructeur.** Un notify peut détruire le composant ; le code qui suit la distribution doit vérifier que le composant existe encore.
- **CL-8. Pile d'appels du graphe.** L'évaluation est une récursion sur la profondeur du graphe ; l'implémentation interdit explicitement l'inlining de certains appels virtuels pour ne pas faire exploser la pile. Un graphe profond peut dépasser la pile d'un worker.
- **CL-9. Origine de la physique.** Les os physiques sont relus en monde puis convertis en local par rapport au parent : si la racine est mise à l'échelle, les corps non racine reçoivent un traitement d'échelle spécial ; si un corps est soudé à un autre, il retombe sur la pose d'animation.
- **CL-10. Premier frame et vecteurs de mouvement.** À la première mise à jour (ou après un changement de rendu), la pose précédente est recopiée de la pose courante pour ne pas créer de flou de mouvement ; avant la première pose valide, le rendu a des matrices de référence.
- **CL-11. Bornes.** Les bornes du mesh sont celles du mesh ou du Physics Asset, ajustées par la translation de racine ; elles ne suivent pas la pose. Une animation qui sort du volume est coupée par le culling (la banque d'animations GPU prévoit un coefficient de bornes à régler à la main).
- **CL-12. Os supprimés par LOD.** Les os absents des LODs hauts gardent la dernière transformée ; c'est sans effet sur le skinning classique (poids reportés sur l'ancêtre) mais **visible** pour Nanite et le lancer de rayons, qui utilisent les poids du LOD 0 : le moteur refait la cinématique directe des branches supprimées pour ces cas.
- **CL-13. Influences par vertex.** 4 influences par flux, 8 avec le flux supplémentaire, ou illimitées en option (changement non modifiable en cours d'exécution, plus de permutations de shaders ou passage obligé par un déformateur). 16 bits d'indice d'os, 65 536 os au maximum côté matériel ; la limite de 256 os par section a été supprimée en 5.8 mais reste dans les constantes historiques.
- **CL-14. Morphs sur LOD.** Les poids de morphs sont envoyés pour tous les morphs du mesh ; un LOD qui désactive les morphs vide la liste. Un morph retiré (poids sous le seuil) disparaît sans fondu si le poids saute.
- **CL-15. Leader sans suiveur à jour.** La révision d'os du suiveur suit celle du chef : si le chef n'a pas fini sa finalisation à temps, le suiveur rend sa pose précédente.
- **CL-16. Foules : animation hors champ.** Une instance sous le seuil de taille à l'écran cesse d'être animée (reste figée sur sa dernière pose) ; aucun événement d'animation, aucun os attachable, sauf option de forçage des sockets.

- **CL-17. Solveur à deux os.** Il ne place que des positions : le dernier os n'est pas orienté ; sans cible de pôle, le plan de flexion est celui de la pose d'entrée, et une cible sur l'axe racine-effecteur est indéterminée.
- **CL-18. Solveurs itératifs.** La précision est une distance absolue (une unité par défaut pour la chaîne et le CCD) et les itérations sont plafonnées (dix, douze pour plusieurs jambes) : une cible hors de portée ou un conflit de limites laisse un résidu, rendu sans erreur ; le résultat dépend du nombre d'itérations, pas seulement de la cible.
- **CL-19. Réinitialisation en cours de frame.** Changer le jeu d'objectifs d'un ensemble d'objectifs, ou activer ou couper l'IK d'une chaîne du reciblage, réinitialise le solveur ou le reciblage au milieu de la résolution (allocations, validations, journal) : un à-coup visible à l'instant du changement.
- **CL-20. Pose source du reciblage.** Le composant source doit être évalué avant la cible ; sinon la pose lue est celle de l'image précédente ou périmée `[à vérifier : comportement exact]`. Une pose source avec de l'échelle est signalée en éditeur : l'échelle doit être reportée dans les translations avant le reciblage.
- **CL-21. Appariement de chaînes par nom proche.** Le nom le plus proche gagne même quand il est faux : un appariement automatique peut associer des chaînes qui ne se correspondent pas, et la validation est à la charge de la personne.
- **CL-22. Index de courbes d'un visage.** Le cache d'index n'est valable que si l'ordre et le nombre des courbes d'entrée ne changent pas, y compris d'une image à l'autre ; si l'ordre change, la correspondance est fausse sans signal.
- **CL-23. Recherche de mouvement approximative.** Avec l'arbre de recherche, seuls les deux cents voisins les plus proches (dans l'espace réduit) sont réévalués au coût complet ; avec un seul voisin, les valeurs complètes sont retirées de la base et la réponse est celle de l'espace réduit. Le choix change la qualité autant que la vitesse.
- **CL-24. Os virtuels.** Un clip mémorise un identifiant de l'ensemble des os virtuels du squelette au moment de sa compression ; toute modification des os virtuels invalide les clips, qui doivent être recompressés ou recalculés avant la cuisson.
- **CL-25. Envoi de rendu : jeu et éditeur.** En jeu, l'envoi des données dynamiques de rendu se fait par défaut en parallèle, avec l'aide du thread de jeu ; dans l'éditeur, par défaut, il se fait sur le thread de jeu seul : un coût mesuré dans l'éditeur surestime celui du jeu.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Tick de composant, mise à jour d'instance, montages, code natif et script | thread (jeu) | Chaque frame, par personnage visible non réduit | Nombre de personnages |
| Tâche d'évaluation + tâche de complétion épinglée au thread de jeu | thread, travail inutile (ordonnancement) | Par personnage évalué | Nombre de personnages (deux tâches chacun) |
| Parcours récursif du graphe : appels virtuels, indirections de liens, contextes de pose | indirection | Par évaluation | Profondeur et largeur du graphe, nombre d'os requis |
| Mélange de poses 96 octets par os, renormalisations, conversions local/composant à chaque nœud de contrôle | travail | Par nœud actif | Nœuds x os |
| Fusion de courbes par nom (fusion de tableaux triés) | travail | À chaque mélange | Nombre de courbes actives x nombre de mélanges |
| Machines d'état : recherche de transitions, états à double mise à jour pendant un fondu standard, recherche linéaire d'états déjà mis à jour | travail | Par frame par machine | Nombre de transitions, de fondus simultanés |
| Décompression de pose : seek par clé, interpolation, par os requis, plus reciblage | travail | Par lecteur de clip | Lecteurs de clips x os |
| Finalisation sur le thread de jeu : enfants par socket, chevauchements, bornes, marquages de rendu | thread (jeu) | Par personnage évalué | Nombre de personnages |
| Mise à jour des corps cinématiques puis mélange physique par os avec recherche du corps par nom d'os | verrou (lecture de scène physique), travail | Par personnage avec corps | Os requis du personnage |
| Copie « précédent » des transformées et deuxième jeu de matrices | allocation, travail inutile | Par mise à jour de rendu | Os x personnages |
| Écriture des matrices dans des tampons GPU pris dans un pool | I/O (écriture mémoire visible GPU) | Par mesh visible récemment, par frame | Os x personnages |
| Opérations de mise à jour de meshes : file avec verrou lecteur/exclusif | verrou | Par mise à jour, par frame | Nombre de meshes |
| Morphs : lot de calcul GPU par groupes de 128 morphs, accumulation atomique par sommet | travail GPU | Quand les poids ou le LOD changent | Morphs actifs x sommets touchés |
| Skin cache : skinning par sommet, tangentes en option (passes triangle puis sommet) | travail GPU | Chaque frame par mesh activé | Sommets x influences |
| Foules : évaluation GPU de la pose par instance, envoi des en-têtes par scatter | travail GPU, copie | Chaque frame | Instances x os |
| Budget : tri de tous les composants par importance, chaque frame | travail (thread de jeu) | Chaque frame, greffon actif | Nombre de composants |
| Solveurs itératifs : conversion d'espace, itérations jusqu'à la précision ou au plafond | travail | Par nœud actif, par personnage | Os de la chaîne × itérations (dix à douze) × personnages |
| Ensemble d'objectifs : recalcul des poses locales, résolution des objectifs, solveurs en série, copie de sortie | travail, copie | Par appel, par personnage | Os du squelette × solveurs ; corps entier : vingt itérations par défaut |
| Reciblage à l'exécution : pose source complète d'un autre personnage + pile d'opérations | travail, double évaluation | Par personnage reciblé, par évaluation | Os source + os cible × opérations |
| Rig procédural par machine virtuelle | travail (interprétation) | Par personnage, par évaluation | Taille du rig `[à vérifier]` |
| Rig facial : union des courbes par nom puis calcul vectorisé par LOD | travail, indirection | Par personnage à visage, par évaluation | Contrôles × joints, morphs et cartes touchés |
| Recherche de mouvement : requête, parcours de l'arbre, réévaluation des voisins | travail | Par personnage et par mise à jour (pas d'espacement par défaut) | Taille de la base, canaux du schéma |
| Mélange par couches : une pose par couche, masques de poids par os | travail | Par nœud actif | Couches × os |


## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `ANI-F1` | Une tâche d'évaluation et une tâche de complétion épinglée au thread de jeu par personnage ; la tick du composant ne se termine qu'avec cette complétion | Granularité « un composant, deux tâches » ; la complétion est une tâche nommée du thread de jeu | Le coût d'ordonnancement croît linéairement avec les personnages et le thread de jeu devient le goulot : le budget du greffon ne mesure d'ailleurs que lui | D2 | haute |
| `ANI-F2` | La finalisation (bornes, enfants par socket, chevauchements, marquages de rendu) tourne sur le thread de jeu, personnage par personnage | Fin de pose dans la complétion, par composant | Le travail non évaluable en parallèle reste dans la frame de jeu ; coût dû à l'état de scène (graphe d'objets) | D1 · D2 | haute |
| `ANI-F3` | La mise à jour de graphe quitte le parallélisme dans plusieurs cas (root motion complet, delta nul, instance qui interdit le parallèle, débogage) ; les montages, et le code natif et de script de la voie classique, lisent le monde sur le thread de jeu (une voie de mise à jour native ou de script sûre pour les workers existe, mais ne peut pas lire le monde) | La mise à jour de l'instance est découpée en une partie « jeu » obligatoire et une partie « worker » conditionnelle | Les personnages importants (joueur, root motion) s'exécutent en série sur le thread principal, et la voie sûre pour les workers n'est qu'optionnelle : le code de jeu qui lit le monde reste sur le thread de jeu ; performances dépendantes de réglages subtils | D2 · D9 | moyenne |
| `ANI-F4` | Pose en double précision de 96 octets par os, recopiée entre contexte d'évaluation, composant, cache d'URO et copie « précédent » ; matrices recalculées deux fois par frame (courant et précédent) ; puis recopiées dans des tampons GPU | Modèle de données unique « tableau de transformations » partout, sans séparation CPU/GPU ; recalcul des matrices précédentes depuis la copie des transformées | Mémoire et bande passante proportionnelles aux os x personnages x copies ; coût CPU de la préparation au rendu qui devient dominant avec les foules | D4 · D7 | haute |
| `ANI-F5` | Envoi des matrices d'os par écriture CPU dans des tampons GPU de chaque mesh visible récemment, à chaque frame, sans détection de pose inchangée | Rendu piloté par le CPU : chaque mesh a ses tampons et son upload ; seuls les chemins foule et Nanite ont des tampons persistants à l'échelle de la scène | Pas de passage à l'échelle au-delà de quelques centaines de personnages complets ; travail refait pour un personnage immobile mais évalué | D7 · D16 | haute |
| `ANI-F6` | Tableau de poids de morphs de la taille de tous les morphs du mesh, remis à zéro à chaque évaluation, plus table active ; copié dans l'objet de rendu | Représentation dense des poids sans clé creuse sur le chemin de rendu | Coût par personnage proportionnel au nombre total de morphs (visages à centaines de morphs), même quand presque tous sont à zéro | D4 · D16 | moyenne |
| `ANI-F7` | Visibilité et LOD décidés avec un retard : « récemment rendu » = dans la dernière seconde ; LOD prédit = demande de la frame précédente ; option de visibilité par défaut = tout évaluer même invisible ; URO désactivée par défaut par composant | Dépendance du jeu vis-à-vis d'un état de rendu ancien ; défauts non économes | Travail pour des personnages invisibles ; saut de LOD visible après un changement de caméra ; configuration à faire manuellement par composant | D16 · D3 | moyenne |
| `ANI-F8` | Changement de LOD synchrone : attente de la tâche d'évaluation, recalcul des os requis, invalidation et reconstruction de tous les caches d'os du graphe | Structure de données liée au jeu d'os du LOD, partagée par l'instance | Stalle du thread de jeu aux transitions de LOD ; pic de coût lors d'un déplacement de caméra | D2 · D16 | moyenne |
| `ANI-F9` | Réduction de fréquence par accumulation de temps : machines d'état et notifies voient de grands pas ; interpolation désactivée au-delà d'un taux de 4 ; ne réduit pas le coût d'une instance déjà dans les limites | Mécanisme de « traînée » greffé sur un moteur à pas variable ; décisions par acteur, pas par coût réel | Artefacts temporels (transitions manquées, rafales d'événements) ; efficacité limitée aux personnages éloignés | hors liste | moyenne |
| `ANI-F10` | Graphe d'animation évalué par récursion avec courbes à clés par nom fusionnées à chaque mélange, machines d'état avec recherches linéaires, appels virtuels et pose en liens | Modèle « nœuds objets + contexte de pose » | Coût imprévisible, non vectorisable de façon globale, sensible à la profondeur ; fragilité de pile documentée dans le code | hors liste | moyenne |
| `ANI-F11` | Quatre à cinq chemins de skinning coexistent (CPU, GPU en ligne, skin cache, Nanite/extension de scène, déformateurs, fournisseurs de foule) avec permutations de shaders (influences illimitées, tangentes, morphs, vêtements) | Ajouts successifs sans chemin unique | Complexité, compilations de shaders en jeu, différences de comportement (os supprimés par LOD, bornes) | D6 | moyenne |
| `ANI-F12` | Fossé entre l'animation « héros » et l'animation « foule » : le chemin GPU n'a ni machine d'état, ni cinématique inverse, ni notifies ; échantillonnage à 30 Hz par défaut ; les sauts de qualité se règlent à la main (coefficient de bornes, seuil d'écran) | Deux architectures sans continuum | Un personnage ne peut pas passer progressivement de la foule au premier plan sans changer de chemin et de données | D7 | moyenne |
| `ANI-F13` | Notifies = objets avec callbacks virtuels qui peuvent tout modifier (même détruire le composant), distribués après finalisation | Événements d'animation modélisés comme des objets de jeu | Réentrance dangereuse ; pas d'ordre garanti entre notifies de graphe et de montages ; impossibles à traiter en parallèle | D1 · D9 | moyenne |
| `ANI-F14` | Mélange physique : par os, recherche du corps par nom dans le Physics Asset, sous verrou de lecture de la scène physique, avec un retard d'une frame et une finalisation repoussée après la physique | Couplage par os nommés, par transformées monde recomposées en local | Coût par os requis ; la pose finale dépend d'un état physique de la frame précédente (animation et simulation non pipelinées) | D3 · D2 | moyenne |
| `ANI-F15` | Deux systèmes de reciblage disjoints (remappage par nom avec correction de pose de repos, et retargeter par chaînes) et des modes de reciblage par os dispersés (squelette, clip, GPU) | Ajouts historiques de deux générations ; le chemin GPU ne couvre que les modes par os | Comportements différents selon le chemin, configuration à plusieurs endroits | hors liste | basse |
| `ANI-F16` | Deux cadres d'animation coexistent : le graphe d'objets historique et un cadre expérimental orienté flux de données (programme d'évaluation, poses par LOD, structure en tableaux séparés) | Refonte en cours, non activée par défaut | Preuve que le modèle historique est reconnu comme limité ; ne pas s'appuyer sur lui comme référence stable | hors liste | basse |
| `ANI-F17` | La réinitialisation d'un ensemble d'objectifs (jeu d'objectifs modifié) ou du reciblage (IK d'une chaîne activée ou coupée) se fait au milieu d'une résolution, avec sauvegarde de la pose d'entrée ; la sortie du solveur est copiée hors de lui | Réinitialisation paresseuse, déclenchée par le premier appel qui constate le changement | À-coup à l'instant du changement ; allocations dans le chemin chaud | D4 · D16 | moyenne |
| `ANI-F18` | Le reciblage à l'exécution évalue complètement le squelette source, puis le squelette cible, à chaque image ; la source doit être évaluée avant la cible | Le reciblage lit la pose d'un autre composant ; contrainte d'ordre entre deux composants ; chemin hors ligne (export en clips) distinct et séparé | Deux évaluations complètes par personnage reciblé, dépendance d'ordre qui sérialise des personnages, résultats hors ligne et en ligne non garantis identiques `[à vérifier]` | D2 · D16 | moyenne |
| `ANI-F19` | Les solveurs de cinématique inverse itèrent jusqu'à une précision absolue (distance en unités du monde) ou un plafond, sans lien avec la distance à la caméra ; seule une coupure par seuil de LOD existe pour économiser | Paramètres de précision et d'itérations constants par nœud | Un personnage lointain paye autant d'itérations qu'un proche tant que son LOD n'a pas franchi le seuil ; un résidu non signalé quand le plafond est atteint | D16 | basse |
| `ANI-F20` | Le rig facial lit ses contrôles par **nom** de courbe (union avec une table, ou cache d'index fragile), écrit ses morphs et cartes comme courbes nommées, puis le reste de la chaîne les recopie dans le tableau dense de morphs (ANI-F6) | Contrôles et sorties portés par le mécanisme de courbes nommées du mélange | Coût proportionnel au nombre de contrôles à chaque évaluation, même visage au repos ; recopies | D4 · D16 | moyenne |
| `ANI-F21` | La recherche de mouvement tourne par personnage à chaque mise à jour, sans espacement par défaut, et sa vitesse dépend d'un compromis de qualité réglé par base (arbre approximatif, voisins réévalués) | Requête complète par personnage ; espacement de recherche à zéro par défaut | Coût par personnage non plafonné ; qualité différente selon la base ; foule impossible | D2 · D16 | moyenne |
| `ANI-F22` | Le mélange de poses a un chemin vectorisé (compilateur de noyaux) activé dans les règles de construction de Windows, Linux et Android, pas dans celles de macOS que j'ai lues ; sur macOS le mélange tourne donc par le chemin scalaire de repli `[à vérifier : réglage d'un projet qui l'activerait]` | Activation par plateforme dans l'outil de construction ; chemin ISPC de mélange compilé seulement si activé | La même scène coûte plus cher sur macOS qu'ailleurs sans que rien ne le dise | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Le composant comme unité d'exécution d'un personnage** : tick, tâche, complétion, finalisation et rendu y sont rattachés ; c'est une contrainte d'architecture (objets de jeu) et non un besoin d'animation.
- **Pose en double précision partout.** Elle sert aux grands mondes mais coûte au moins le double de la simple précision (96 octets contre 48 par os) ; la précision n'est pas nécessaire pour mélanger ou envoyer au GPU.
- **Mise à jour d'animation couplée au code de jeu** : le code d'état de l'instance lit directement le monde de jeu ; c'est ce qui force une partie de la mise à jour sur le thread principal.
- **Visibilité héritée du rendu avec une seconde de retard** pour décider de ne pas animer.
- **Réduction de fréquence par accumulation de temps** (au lieu d'un pas stable avec interpolation propre).
- **Bornes de mesh fixes** ou issues du Physics Asset qui ne suivent pas la pose : les animations qui sortent du volume sont coupées.
- **Courbes indexées par nom** sur le chemin chaud de mélange.
- **Événements d'animation en callbacks virtuels** qui mutent l'état du jeu depuis l'intérieur de la tick.
- **Tableau de poids de morphs dense** par personnage.
- **Plusieurs chemins de skinning** gardés pour des raisons de compatibilité (CPU, GPU en ligne, skin cache) quand un seul chemin GPU suffit sur les cibles retenues.
- **Reciblage à deux étages** sans modèle commun.
- **Reciblage lu sur la pose d'un autre composant**, qui impose l'ordre d'évaluation entre personnages et refait tout le travail chaque image alors qu'un export est possible.
- **Précision des solveurs exprimée en distance absolue du monde**, sans rapport avec ce que l'œil voit.
- **Réinitialisation paresseuse** des solveurs et du reciblage au milieu d'une résolution.
- **Un rig facial piloté par des courbes nommées** dans le même mécanisme que les courbes de matières.
- **Un chemin vectorisé du mélange absent d'une plateforme** sans que rien ne le signale.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Décompression sélective par os et par LOD.** Seuls les os requis sont décodés, avec un codec enfichable : le codec par défaut (ACL) mesure l'erreur à une distance de sommet virtuel (3 cm en général, 100 cm pour les os critiques) et vise 0,01 cm ; il permet des bases de données streamées (détail haute fréquence séparé). C'est un critère de qualité exprimé en distance visuelle, pas en erreur de clé.
- **Inertialization.** Transitions sans double évaluation (un seul état actif), avec décalage extrapolé et horizon réglable, demandable par n'importe quel nœud (par message) avec durée minimale.
- **Synchronisation riche.** Groupes de synchro avec chef et suiveurs, marqueurs de phase, position relative, miroir, étirement de temps par courbe.
- **Machines d'état complètes.** Conduits, transitions chaînées bornées, événements de transition en file avec expiration, notifications d'entrée et de sortie, trois logiques de transition, profils de mélange par transition.
- **Mélange par os et additif** avec profils de mélange partagés, mélange en espace composant pour les rotations.
- **Contrôles squelettiques uniformisés.** Chaque contrôle partage la même enveloppe : alpha (booléen, flottant, courbe), seuil de LOD, conversion d'espace, mélange du résultat. Solveurs fournis : à deux os analytique, FABRIK, CCD avec limites, spline, jambe, regard, ressorts, chaînes dynamiques, corps rigides dans le graphe.
- **Reciblage de haut niveau.** Le retargeter par chaînes (poses de reciblage, modes FK/IK par chaîne, pile d'opérations : mouvement du bassin, foulée, planting, contrainte au sol) peut tourner à l'exécution ou être exporté vers des clips.
- **Courbes et attributs génériques** : une même pipeline pilote morphs, matériaux, gameplay et poids d'alpha.
- **Visages.** RigLogic fournit une évaluation SIMD stateless partagée avec état par instance (demi-flottants, seuils d'élagage, LOD), sortie : joints, morphs et cartes animées.
- **Budget d'animation en millisecondes** avec significance, hystérésis et dégradation graduée (interpolation, taux de tick, travail réduit).
- **Ragdoll et blend physique** : poids par corps, simulation par sous-arbre, moteurs angulaires pour l'animation physique, séparation entre cinématique et simulée.
- **Skin cache** : skinning écrit une seule fois pour toutes les passes (profondeur, base, ombres, lancer de rayons), avec tangentes recalculables et bornes serrées calculées sur GPU.
- **Morphs compressés sur GPU** : lots creux quantifiés, mise à jour seulement quand les poids ou le LOD changent.
- **Chemin foule 5.8** : tampons persistants à l'échelle de la scène, plages défragmentées, scatter asynchrone, évaluation GPU de séquences avec jusqu'à 4 couches (override/additif, masque d'os, mélange en espace composant), jusqu'à plusieurs échantillons de Blend Space par piste, modes de reciblage par os, envoi progressif, temps dérivé de l'horloge du monde.
- **Outils de diagnostic** : compteurs, traces d'événements, visualisation de LOD et de la réduction de fréquence, débogage du graphe en direct (éditeur).
- **Un ensemble d'objectifs en données** : objectifs nommés, chaînes, solveurs ordonnés, pilotables par le graphe, le reciblage et un rig procédural, avec un solveur de corps entier configurable (limites, angles préférés, force, profondeur de chaîne).
- **La pile d'opérations de reciblage** : bassin, FK, IK, sol, plantage par vitesse, foulée, chacune avec un seuil de LOD ; un appariement de chaînes automatique ; des poses de reciblage éditables par squelette ; un export en clips.
- **La recherche de mouvement** : un schéma de canaux lisible, des bases indexées en résultats dérivés, un arbre de recherche avec des voisins réévalués, des biais de coût par base et par notification, la version miroir.
- **La déformation de racine** vers des cibles et les nœuds de foulée, d'orientation, de pente et de placement des pieds.
- **Un rig facial vectorisé** : une bibliothèque indépendante du moteur, des cibles de calcul par plateforme (SSE, AVX, NEON), un stockage en demi-flottants, un élagage par seuils, un seuil de LOD.
- **Le mélange par couches avec masques de poids par os** et le choix de l'espace des rotations.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** L'évaluation d'un personnage ne dépend pas du thread principal : les entrées de jeu sont fournies par copie ou par message, jamais lues depuis un worker dans le monde.
- **EX-2.** La mise à jour et l'évaluation de **tous** les personnages d'une frame forment un petit nombre de tâches parallèles par lots, sans tâche épinglée au thread principal par personnage ni complétion par personnage.
- **EX-3.** Les poses CPU sont stockées en précision simple, contiguës et vectorisables (SIMD) ; la précision double est réservée au positionnement monde.
- **EX-4.** Zéro allocation de tas dans les systèmes d'animation chauds, vérifiée par test ; les poses temporaires viennent d'une arène de frame.
- **EX-5.** Un squelette ordonné parents-avant-enfants avec index d'os stables à 16 bits ou plus, et conversions d'espaces d'index calculées une fois par changement de LOD, pas à chaque frame.
- **EX-6.** Décompression sélective par os requis, avec critère d'erreur exprimé en distance au niveau du sommet, et compression asynchrone au cook avec cache adressé par contenu.
- **EX-7.** Mélange par poids, par os, additif et en espace composant, avec courbes et attributs fusionnés sans clé textuelle sur le chemin chaud.
- **EX-8.** Machines d'état exprimées en données ou en Rust, avec transitions par fondu, par inertialisation et par fonction personnalisée ; événements de transition nommés, bornés et expirables.
- **EX-9.** Synchronisation entre lecteurs (chef, suiveurs, marqueurs) et miroir couverts.
- **EX-10.** Événements d'animation produits sous forme de messages typés triés, traités à des points de synchronisation définis, sans callbacks qui mutent l'état en cours de tick.
- **EX-11.** Solveurs disponibles : deux os, chaîne itérative, chaînes avec limites, spline, jambe avec pose au sol, regard ; chacun avec alpha, seuil de LOD et coût déclaré.
- **EX-12.** Reciblage entre squelettes compatibles (remappage avec correction de pose de repos) et entre squelettes de proportions différentes (chaînes, poses de reciblage, échelle, contraintes de pieds), à l'exécution et hors ligne, par un seul modèle de données.
- **EX-13.** Skinning calculé sur GPU ; matrices d'os envoyées par des tampons persistants à l'échelle de la scène, mises à jour par plages seulement quand la pose change ; vecteurs de mouvement fournis sans recalcul CPU.
- **EX-14.** Morphs par poids creux ; mise à jour GPU conditionnée à un changement ; fusion de morphs et de joints pour les visages sans coût proportionnel au total de morphs.
- **EX-15.** Poids d'influence au moins 8 par sommet, sans limite de nombre d'os par section ; indices d'os à 16 bits au minimum.
- **EX-16.** Pipeline « animation avant physique, physique, mélange » sans état partagé verrouillé ; os cinématiques, poids par corps, moteurs, simulation par sous-arbre, et un contrat de retard (une frame ou zéro) explicite.
- **EX-17.** Économies configurables par défaut : un personnage invisible ou à faible importance n'est pas évalué ; réduction de fréquence à pas stable avec interpolation ; budget global en temps mesuré sur **tous** les threads concernés ; aucun travail pour une pose inchangée.
- **EX-18.** Partage de pose entre personnages (modèle chef/suiveur, pose partagée par groupes de clones) avec LOD synchronisé.
- **EX-19.** Chemin foule GPU : évaluation de séquences, mélanges, couches et masques sur GPU, avec bornes correctes sans réglage manuel, et continuité avec le chemin « héros ».
- **EX-20.** Bornes de culling dépendantes de la pose (ou conservatrices et prouvées), pas figées sur le mesh.
- **EX-21.** Toute action d'animation (jouer, arrêter, forcer un LOD, changer un poids, activer une économie, dumper une pose) est une commande (voir section 16).
- **EX-22.** Pas de script visuel : les enchaînements d'animations sont des données ou du code Rust ; l'ensemble des besoins du graphe d'animation (mélange, états, transitions, additifs, couches, slots, événements, courbes) reste couvert.
- **EX-23.** Solveurs de cinématique inverse : deux os avec pôle et étirement, chaîne itérative, chaînes avec limites, jambe avec charnière et approche douce, regard avec limites et interpolation, corps entier par contraintes de position avec poids par objectif ; chacun avec alpha, seuil de LOD, coût déclaré et une précision exprimée en distance visuelle ou en rapport à la distance, jamais seulement en unités du monde.
- **EX-24.** Les objectifs d'IK sont des données du personnage (nommées, copiées par le jeu avant l'évaluation), résolues en espace composant ; aucun accès au monde depuis la résolution.
- **EX-25.** Aucune réinitialisation, allocation ou validation au milieu d'une résolution d'IK ou de reciblage : tout changement de structure est préparé hors du chemin chaud et appliqué à un point défini.
- **EX-26.** Un seul modèle de reciblage : chaînes, poses de reciblage, appariement automatique vérifiable, pile ordonnée d'opérations avec seuils de LOD (racine, bassin, FK, IK, sol, plantage, foulée), même résultat à l'exécution et dans l'export en clips ; l'export est le chemin par défaut des personnages principaux de la foule.
- **EX-27.** Reciblage à l'exécution sans couplage d'ordre d'évaluation entre personnages (pose source fournie par message ou par copie), ou résultat préparé hors ligne.
- **EX-28.** Visages : contrôles normalisés vers joints, morphs creux et cartes animées, évaluation par LOD, vectorisée sur chaque plateforme (SIMD du processeur ; GPU pour les foules s'il le faut), demi-précision au stockage, élagage par seuil, tables d'index cuites ; aucune union de noms par image.
- **EX-29.** Recherche de mouvement : base et index cuits (hachage de contenu), requête bornée en coût par personnage, espacement de recherche réglable, qualité de recherche documentée (exacte ou approchée), version miroir, raccord par inertialisation.
- **EX-30.** Déformation de racine vers des cibles et nœuds de foulée, d'orientation, de pente et de placement des pieds disponibles, chacun avec un coût déclaré et un seuil de LOD.
- **EX-31.** Os virtuels : pistes calculées au cook ; une incohérence est détectée au cook (hachage) et jamais corrigée à l'exécution.
- **EX-32.** Le mélange de poses est vectorisé sur toutes les plateformes cibles, Apple Silicon comprise, par le même code ; l'absence d'un chemin rapide sur une plateforme est signalée.

### Besoins que couvre le graphe d'animation d'Unreal (à satisfaire sous une autre forme)

Lecture et position de clips ; mélange à deux ou N voies ; mélange par os et par masque ; additif local et en espace composant ; Blend Spaces 1D/2D avec lissage ; décalages de visée ; machines d'état avec transitions et conduits ; slots pour montages ; synchronisation ; cache de poses partagées ; sous-graphes réutilisables (couches liées) ; contrôles squelettiques ; accès aux courbes et aux attributs ; événements ; reciblage ; miroir ; entrées issues du jeu (variables, graphes de décision externes) ; sorties vers le jeu (courbes, notifies, root motion) ; post-traitement après un premier graphe.

### Questions

- **Q-1.** Quel est l'unité de travail d'animation : personnage, lot de personnages, ou os ? Comment regrouper l'évaluation de milliers de personnages sans tâches par personnage ?
- **Q-2.** Où s'arrête l'évaluation CPU et où commence l'évaluation GPU ? Un même clip peut-il être évalué sur CPU ou sur GPU selon l'importance, avec des résultats identiques ?
- **Q-3.** Comment exprimer les machines d'état et les transitions en données ou en Rust sans nœuds-objets ni récursion, et sans perdre la lisibilité d'un graphe d'édition ?
- **Q-4.** Quel contrat de latence entre animation et physique ? Une frame de retard est-elle acceptable pour le ragdoll mélangé, et qu'en est-il des os cinématiques des corps rigides ?
- **Q-5.** Comment rendre la finalisation (bornes, sockets, attachements) parallèle sans état de scène partagé ?
- **Q-6.** Comment garder des bornes de culling sûres pour un mesh animé sans coût pose-dépendant coûteux ? Faut-il des bornes par clip, par segment de pose, ou calculées sur GPU ?
- **Q-7.** Quelle représentation des courbes évite les clés textuelles sur le chemin chaud tout en restant pilotable par nom depuis les outils ?
- **Q-8.** Comment représenter les événements d'animation (distribution, ordre, filtrage par LOD, déclenchement par seuil de poids) en conservant le contrôle fin sur la phase du clip ?
- **Q-9.** Comment unifier reciblage par remappage et reciblage par chaînes, y compris sur GPU ?
- **Q-10.** Comment faire coexister un chemin GPU foule et le chemin « héros » avec un continuum de qualité (LOD d'animation, bascule progressive) ?
- **Q-11.** Faut-il supporter les influences illimitées et à quel coût de permutations ? Le design vise-t-il un seul chemin GPU de skinning ?
- **Q-12.** Quel format de pose et d'os côté GPU (matrice 3x4, quaternion plus translation, échelle) pour le skinning, la transmission et le calcul de pose ?
- **Q-13.** Comment mesurer le coût d'animation de façon réelle pour un budget (CPU workers, GPU, thread de jeu) et le réutiliser comme signal de dégradation ?
- **Q-14.** Quelle place pour le rig procédural (visages, Control Rig) : calcul CPU par instance, évaluation SIMD par lots ou GPU ?
- **Q-15.** Comment concilier « Animation et skinning en compute sur GPU » (brief) avec le besoin de poses CPU pour la physique, les sockets et le gameplay sans lecture GPU bloquante ?
- **Q-16.** Un seul solveur et un seul modèle d'objectifs pour le graphe, le reciblage et le rig procédural, ou plusieurs ? Comment un rig procédural se décrit-il en Rust sans machine virtuelle ?
- **Q-17.** Quelle précision de cinématique inverse est « visuellement exacte » à chaque distance, et comment la lier à un LOD d'animation ?
- **Q-18.** Reciblage : à l'exécution seulement pour les personnages principaux et hors ligne pour les autres, ou l'inverse ? Comment garantir l'identité des deux chemins ?
- **Q-19.** Où évaluer le visage : processeur vectorisé par instance, par lots, ou GPU pour la foule ? Quelle part de la qualité (comportements appris) est exigée ?
- **Q-20.** Combien de personnages peuvent faire de la recherche de mouvement, et à quel coût maximal ? Comment la conserver cuite et rapide pour les héros sans l'imposer à la foule ?
- **Q-21.** Comment présenter à la personne qui fabrique la pose de reciblage, l'appariement et le résultat, de façon qu'une erreur d'appariement se voie ?

## 15. Limites de cette spec

Lu en profondeur (première lecture) : tick, mise à jour et évaluation du composant et de l'instance, proxy, machine d'état (mise à jour), synchronisation de groupes, mélange de poses, décompression de pose d'un clip, courbes, notifies, mélange physique, mise à jour des meshes côté rendu, matrices d'os, tampons GPU, shaders de morph targets et de skinning, extension de scène de skinning, fournisseurs de banque et de séquences, composant d'instances skinnées, réduction de fréquence, budget d'animation.

Lu le 2026-12-05 (complément) : solveurs de cinématique inverse (à deux os, aller-retour de positions, rotations successives, plusieurs jambes, regard : en-têtes et valeurs du code), ensemble d'objectifs et ses solveurs (corps entier avec ses valeurs par défaut, déplaceur de corps, pôle, membre, étirement), reciblage à l'exécution (initialisation, appariement de chaînes, pile d'opérations, phases, seuils de LOD, opérations principales), rig facial (nœud, configuration, étapes par dossier, cibles de calcul, élagage), recherche de mouvement (base, schéma, modes de recherche et valeurs par défaut, biais, raccord), déformation de la racine et nœuds d'animation de foulée, d'orientation, de pente et de placement des pieds (existence et réglages, pas le calcul), mélange par couches, créneau de montage, os virtuels (définition et invalidation des clips), envoi de fin de frame en parallèle, vectorisation par plateforme, prise en charge de Nanite par plateforme. Le mouvement de personnage et la structure physique d'un squelette sont décrits par `physique` (et l'usage de la physique par l'animation reste ici) : le manque (1) et le manque (2) annoncés avant ce complément sont comblés.

Survolé ou en en-tête seulement, un point par sujet, chacun portant son propre `[à vérifier]` :

- Rig procédural (Control Rig) : événements, nœud du graphe (évaluation sur le worker) et existence d'une machine virtuelle ; ni le jeu d'instructions, ni le coût par instance, ni la parallélisation interne `[à vérifier]`. Il produit une pose CPU et pèse sur la frontière **(frontière CPU / GPU, Metal)**.
- Cadre UAF : en-têtes ; il porte des tableaux de transformées en deux dispositions (une structure par os, ou un tableau par composante) et des événements de « traits » ; l'ordonnancement et la machine virtuelle ne sont pas lus `[à vérifier]` **(frontière CPU / GPU, Metal)**.
- Recherche de mouvement : coût d'une requête réelle, indexation en détail, interactions entre personnages (îlots, rôles) `[à vérifier]` ; nœud de pile de mélange (BlendStack) : nom seulement `[à vérifier]`.
- Déformation de la racine et nœuds d'animation de foulée, d'orientation, de pente, de placement des pieds, de direction : les corps de calcul ne sont pas lus `[à vérifier]`.
- Calcul du rig facial : étapes lues par noms de dossier et de configuration ; l'ordre et le détail numérique (comportements appris, fonctions radiales, tables conditionnelles) ne sont pas lus `[à vérifier]` ; licence de la bibliothèque non relevée `[à vérifier]` (à établir avant tout emprunt d'idée).
- Déformateurs graphiques (graphe de noyaux de calcul) et déformateurs par apprentissage : existence seulement `[à vérifier]` ; ils s'exécutent sur le GPU et pèsent sur la frontière **(frontière CPU / GPU, Metal)**.
- Nanite et peau sur Metal : la plateforme déclare la prise en charge de Nanite dans son profil de shaders de modèle 6 (macOS) et pas dans celui de modèle 5 ; le parcours persistant de culling est coupé sur Apple Silicon (pas de garantie de progression) ; les atomiques sur 64 bits demandent un M2 ou plus récent ; le chemin de skinning de Nanite lui-même n'a pas été suivi jusqu'à Metal `[à vérifier]` **(frontière CPU / GPU, Metal)**.
- Vectorisation : le compilateur de noyaux est activé par les règles de construction de Windows, Linux et Android et n'apparaît pas dans celles de macOS lues ; un projet pourrait l'activer `[à vérifier]` **(frontière CPU / GPU, Metal)**. Le mélange de poses et l'accumulation ont un chemin vectorisé pour lequel le défaut du code est « actif » quand le compilateur est présent.
- Envoi de rendu de fin de frame : le mode par défaut est parallèle avec le thread de jeu qui aide dans un jeu, sur le thread de jeu seul dans l'éditeur ; le mode entièrement asynchrone est un réglage ; le contenu exact traité en parallèle n'est pas décomposé `[à vérifier]`.
- Algorithmes de réduction de clés et internes de ACL (compression) `[à vérifier]`.
- Sockets (implémentation) : seule la mise à jour des enfants attachés en finalisation est lue `[à vérifier]`.

Non lu : vêtements simulés, séquenceur, profils de poids de peau, chemin de skinning CPU, capture de mouvement en direct (Live Link), animation pilotée par l'audio (greffon), conversion d'animation en textures de sommets (greffon), outillage d'édition de l'animation (éditeur de graphe d'animation, éditeur de séquences, éditeur de rig) : à lire avant le design de l'éditeur (P8) pour ce qui sert l'auteur ; le séquenceur est à lire avant le design de l'éditeur (P8).

Dépend d'autres specs : le rendu des meshes squelettiques (`renderer-*`, `geometrie-virtualisee`), la physique des corps rigides, le mouvement de personnage et l'asset physique d'un squelette (`physique`), le monde (`monde`), le réseau des montages (`reseau`), le modèle objet et le ramasse-miettes (`core-modele-objet`), la boucle de frame (`core-boucle-de-frame`), les particules d'effets (`particules`).

Tension avec le brief : le brief demande « animation et skinning en compute sur GPU » (SHOULD) et « SIMD sur les boucles chaudes ». La lecture montre que le chemin GPU d'Unreal n'évalue que des séquences et des Blend Spaces avec couches ; tout le reste (machines d'état, IK, reciblage à l'exécution, rig facial, recherche de mouvement, physique, sockets, gameplay) exige une pose CPU. Le titre de P6b mentionne aussi l'audio et l'interface en jeu : ils ne sont pas couverts ici.

## 16. Actions et états pilotables

Les noms de variables de console et de commandes d'Unreal ne sont pas repris ; seules les actions sont décrites.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou désactiver l'évaluation parallèle de pose, la mise à jour parallèle de graphe, l'interpolation parallèle | réglage | console | oui | Aussi réglage moteur global |
| Activer la réduction de fréquence (global), forcer un taux, forcer ou interdire l'interpolation | réglage | console | oui | Le drapeau par composant n'est que code ou éditeur |
| Dessiner des boîtes colorées selon le taux de réduction | lecture | console | partiel | Affichage à l'écran |
| Régler les paramètres du budget d'animation (budget, qualité minimale, taux, hystérésis, hors champ) | réglage | console, API de script, code | oui | Greffon ; paramètres modifiables à chaud |
| Lire les statistiques du budget (composants ticks, qualité, taux moyen) | lecture | console, traces | oui | Compteurs CSV |
| Activer le tick par visibilité, forcer LOD, forcer pose de référence, désactiver l'animation | réglage | éditeur, script, code | partiel | Pas de commande console générique |
| Lancer, arrêter, sauter de section, changer le taux d'un montage | action | script, code, réseau | non | Aucune commande globale console [à vérifier] |
| Poser un poids de morph target, effacer les morphs | action | script, code | non | |
| Définir le composant chef pour un suiveur | action | script, code | non | |
| Activer la simulation physique du personnage, d'un sous-arbre, d'un os ; régler poids de mélange par corps | action | script, code, éditeur | non | Utilisé pour le ragdoll |
| Activer ou régler l'animation physique (forces d'orientation, de vitesse, de position) | action | script, code | non | |
| Activer le skin cache, le mode, les tangentes recalculées, le calcul asynchrone | réglage | console | oui | Certains changements recompilent des shaders |
| Activer les influences illimitées, limiter à deux influences | réglage | console (lecture seule à l'exécution) | oui, au démarrage | Impose un recalcul complet des shaders |
| Activer ou désactiver les morph targets globalement | réglage | console | oui | |
| Activer les fournisseurs de transformations, forcer le taux d'échantillonnage, le niveau de sous-échantillonnage, la demi-précision, l'échelle de temps, le budget d'envoi | réglage | console | oui | Certains en lecture seule |
| Régler la taille minimale à l'écran à partir de laquelle on cesse d'animer des instances | réglage | console, éditeur, script | partiel | Par composant ou global |
| Changer l'animation d'une instance, ajouter ou retirer des instances, rattacher une instance à l'os d'une autre | action | script, code | non | |
| Voir la mémoire et les compteurs du skin cache, de l'extension de skinning, des pools | lecture | console, statistiques | oui | Compteurs |
| Visualiser skin cache, os, poids, bornes | lecture | console, éditeur | partiel | Visualisations en vue |
| Créer, éditer un Blend Space, un montage, une machine d'état, un graphe d'animation | action | éditeur seulement | non | Aucune commande équivalente : trou à ne pas reproduire |
| Régler la compression (codec, seuils) et recompresser les clips | action | éditeur, ligne de commande de cook | partiel | Outils de statistiques et de construction de bases de données en commandlets |
| Configurer et lancer le reciblage (chaînes, poses, opérations) ; exporter des clips reciblés | action | éditeur, script d'éditeur | non | Pas d'API de commande unifiée |
| Lire la pose, les courbes, l'état de la machine d'état, les poids des nœuds d'un personnage | lecture | éditeur (débogage), traces Insights, script | partiel | Les traces sont à enregistrer côté jeu puis à lire dans un outil |
| Capturer et rejouer l'état d'animation (débogueur de rembobinage) | lecture | éditeur | non | |
| Injecter une pose ou un clip externe (capture, Live Link) | action | greffon, réseau | partiel | |
| Événements d'animation (notifies, fin de montage, changement d'état) | événement | script, code | non | Abonnement par delegate, pas de flux externe |
| Piloter l'animation par une API distante | action | contrôle distant (propriétés exposées) | partiel | Couvre les propriétés exposées, pas les actions de graphe |
| Fixer la cible d'un effecteur, d'un pôle ou d'un regard ; régler l'alpha d'un contrôle | action | script, code (variables exposées du graphe) | non | Aucune commande console |
| Régler la précision et les itérations d'un solveur itératif, le seuil de LOD d'un nœud | réglage | éditeur (asset du graphe) | non | Valeurs dans l'asset, pas modifiables à chaud sans éditeur |
| Choisir, ajouter, activer ou désactiver un solveur ou un objectif d'un ensemble d'objectifs | action | éditeur, script | non | Déclenche une réinitialisation (ANI-F17) |
| Choisir l'asset de reciblage, le profil de réglages et les ensembles de réglages nommés à l'exécution | action | script, code | non | Les valeurs peuvent aussi venir de variables et de courbes liées |
| Appairer les chaînes d'os (exact, proche, aucune), éditer la pose de reciblage, exporter les clips | action | éditeur | non | Trou : rien en ligne de commande |
| Charger ou changer un fichier de définition de rig facial, régler la cible de calcul, la précision et les interrupteurs de parties | réglage | éditeur (asset), configuration par plateforme | non | La cible de calcul est un réglage par plateforme |
| Fixer les contrôles d'un visage (courbes nommées) | action | script, code, clip | partiel | |
| Construire ou reconstruire la base de recherche de mouvement ; choisir le mode de recherche, les composantes, le voisinage | action, réglage | éditeur (asset), cuisson | non | Résultat dérivé mis en cache par hachage |
| Demander une recherche, lire le coût et la pose choisie | action, lecture | script, code, traces | partiel | Les traces sont à lire dans l'outil de rejeu |
| Armer ou couper une déformation de racine vers une cible | action | script, code (composant dédié) | non | |
| Activer le chemin vectorisé du mélange d'une cible | réglage | configuration de la cible de construction | partiel | Compilé ou non : pas modifiable à l'exécution |
| Choisir le mode d'envoi de rendu de fin de frame (thread de jeu, parallèle, asynchrone) | réglage | console | oui | Défauts différents en jeu et en éditeur |
| Lire les os virtuels d'un squelette | lecture | éditeur, script | partiel | |

Valeurs figées dans le code qui gênent : le seuil de poids nul d'un nœud (environ 1e-5, INV-10), la limite de trois transitions chaînées par image et de trente-deux requêtes de transition par machine, le taux d'évaluation à partir duquel l'interpolation cesse (quatre), les tranches de taille des pools de données dynamiques de rendu, la précision et les itérations par défaut des solveurs itératifs (réglables seulement dans l'asset du graphe), les valeurs par défaut du corps entier (vingt itérations, trente degrés par itération, sur-relaxation 1,3), le rééchantillonnage à 30 Hz au plus des clips GPU (réglable par console, pas par clip). La règle n°4 interdit de les figer.
