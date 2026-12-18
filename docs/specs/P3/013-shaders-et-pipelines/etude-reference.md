# Spec — Shaders, permutations et objets d'état de pipeline

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-12-05 (DEC-290) |
| **Modules UE parcourus** | RenderCore, RHI, Engine (matériaux, compilation de shaders, précache), Renderer (passes de mesh, survol), Developer (compilation de shaders, format Metal, survol), MetalRHI (survol) |
| **Design associé** | `docs/specs/P3/013-shaders-et-pipelines/spec-technique/shaders-et-pipelines.md` |

## 1. Périmètre

Cette spec couvre la vie d'un shader et d'un pipeline : de la source jusqu'au pipeline utilisable par un draw. Elle traite des familles de shaders et de leurs permutations, de la chaîne de compilation, des bibliothèques de shaders des builds cookés, de la création des objets d'état de pipeline (PSO), des mécanismes de préparation (précache, caches enregistrés, cache disque, précompilation derrière un écran de chargement), de la liaison des paramètres et des coûts associés.

Elle laisse à d'autres specs : l'API RHI (`rhi`), le render graph (`render-graph`), le modèle de shading et les matériaux au moment du rendu (`renderer-shading-et-eclairage`), le cook des assets (`assets-registre-et-cook`) et le pilotage général (`pilotage-et-automatisation`). Cibles : macOS/Metal d'abord, puis Windows/D3D12, puis Linux/Vulkan. Les shaders de ray tracing, de work graph et de calcul ne sont traités qu'en passant.

## 2. Rôle du système

Pour le moteur et ses utilisateurs, le système :

- déclare chaque programme GPU avec ses axes de variation et décide quelles variantes existent ;
- transforme la source de shader en code binaire pour chaque plateforme cible ;
- regroupe les variantes compilées en collections par matériau, par type de géométrie et pour le monde global ;
- stocke ces collections de façon dédupliquée et les charge avec les assets ;
- crée les shaders côté pilote à la première utilisation ;
- crée, met en cache et évince les PSO, de façon asynchrone quand le pilote le permet ;
- tente de prévoir quels PSO seront nécessaires avant leur premier draw ;
- fait le lien entre les paramètres déclarés côté moteur et les emplacements réels du programme compilé ;
- fournit des métriques (saccades de création, taux de réussite du précache) et des outils de diagnostic.

Le reste du moteur dépend de lui pour une promesse implicite : « quand un draw est émis, le pipeline correspondant existe ». UE ne tient cette promesse que par des mécanismes de meilleur effort ; c'est le centre des défauts de cette spec.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Shader global | programme indépendant de tout matériau (post-traitement, calcul, passes fixes) | un exemplaire par plateforme ; plus d'un millier de déclarations dans le Runtime |
| Shader de matériau | programme dont le code dépend du graphe d'un matériau | compilé par matériau et par plateforme |
| (pas de terme public) | shader de matériau par famille de géométrie : programme dépendant à la fois du matériau, de la famille de géométrie et de la passe | source principale de l'explosion combinatoire |
| (pas de terme public) | famille de géométrie, notion interne du moteur étudié : description de la façon dont un type de géométrie fournit ses sommets au shader (statique, skinnée, spline, particules, terrain…) ; désignée ensuite par ce seul terme neutre | multiplie les variantes de chaque shader de matériau |
| Permutation | une combinaison de valeurs de dimensions (booléennes, entières) pour un même type de shader | identifiée par un entier ; chaque combinaison est un programme compilé distinct |
| (pas de terme public) | lot de shaders, notion interne du moteur étudié : collection de shaders compilés pour un matériau (ou pour le global) ; désignée ensuite par ce seul terme neutre | unité de mise en cache, de sérialisation et de chargement |
| Shader library | archive des codes de shaders d'un build cooké, dédupliqués par hash | peut être « native » (Metal) |
| PSO | objet regroupant shaders, états de rasterisation, de mélange, de profondeur, formats de cibles, disposition des sommets | sa création est le moment coûteux côté pilote |
| PSO precaching | création anticipée des PSO au chargement des composants | actif par défaut hors éditeur |
| Pipeline file cache | enregistrement sur disque des PSO réellement utilisés, rejoué au lancement suivant | indépendant du précache |
| Derived Data Cache (DDC) | cache de données dérivées, local ou partagé | sert la compilation de shaders en développement |
| ODSC | compilation de shaders à la demande par un service distant | non lu en détail |
| Uniform buffer | bloc de paramètres constants lié à un draw ou une passe | disposition à alignement de 16 octets |

## 4. Flux de bout en bout

### 4.1 Du matériau au draw dans un build cooké (cas nominal)

1. **Au cook (hors ligne).** Chaque matériau génère sa source de shader. Pour chaque type de shader déclaré et chaque permutation acceptée par les règles de filtrage (plateforme, niveau de fonctionnalité, usage du matériau, famille de géométrie), une tâche de compilation est créée. Les sorties de tous les matériaux sont dédupliquées par hash de code dans une archive par plateforme ; chaque lot de shaders ne garde que des indices dans cette archive. Les groupes de shaders voisins sont compressés ensemble (taille de groupe plafonnée à environ 1 Mo non compressé, parce que décompresser 1 Mo est annoncé comme très rapide).
2. **Au chargement d'un matériau (thread de chargement).** Le lot de shaders est désérialisé. Par défaut, son contenu est « préchargé » : des lectures asynchrones des groupes de code concernés sont lancées. Aucun shader n'est encore créé côté pilote.
3. **Au chargement d'un composant (à la fin du chargement du composant, hors éditeur).** Le composant décrit ses paramètres de rendu (mobilité, ombres, peau, spline, passe de profondeur, etc.). Une tâche d'arrière-plan collecte tous les PSO que ce composant pourrait demander : pour chaque matériau, famille de géométrie et passe de mesh pertinents, elle crée les shaders (décompression, création côté pilote) puis soumet une demande de précache de PSO avec une priorité. Les demandes sont dédupliquées par une empreinte de l'état.
4. **Création du proxy de rendu.** Par défaut, la création du proxy est retardée tant que les PSO demandés sont en cours de compilation ; une autre stratégie crée tout de suite le proxy avec un matériau de repli ; une troisième crée toujours le proxy sans attendre.
5. **Pool de compilation.** Les demandes de précache sont traitées par un pool de threads dédié, avec files de priorité (basse, moyenne, haute, très haute). Un draw qui apparaît à l'écran peut escalader la priorité de sa demande.
6. **Au draw (thread de rendu / commandes RHI).** La commande de mesh cherche son PSO dans le cache. Si présent et terminé : utilisation directe. Sinon voir 4.2.
7. **Création côté pilote.** Sur Metal, la création d'un pipeline passe par le compilateur du pilote ; elle est confiée à des tâches, jamais au thread des commandes quand l'asynchrone est permis.

### 4.2 Chemin « le pipeline n'est pas prêt »

Le cache est interrogé par une empreinte complète de l'état du draw.

- **Trouvé et terminé** : utilisé.
- **Trouvé, précache encore actif** : si le réglage de saut est actif (inactif par défaut), le draw est sauté et le résultat est réévalué aux frames suivantes. Sinon le moteur continue vers l'attente.
- **Trouvé, non terminé** : si la tâche est encore dans la file du pool de précache (potentiellement à plusieurs secondes), elle est replanifiée en priorité maximale. Puis la liste de commandes reçoit une dépendance sur l'événement d'achèvement : **sa traduction en commandes natives ne peut pas commencer avant la fin de la compilation**, ce qui retarde d'autant la soumission au GPU de cette liste et celle des listes qui la suivent.
- **Absent** : un nouveau PSO est créé. Si le précache était actif pour cette empreinte, le résultat est classé « trop tard ». La création est asynchrone si le matériel, la plateforme et le contexte le permettent (pas de contournement, thread RHI séparé, liste non récursive), avec la même dépendance d'achèvement sur la liste. Sinon elle est synchrone, sur le thread appelant.

Conséquence : le moteur n'a **pas** de substitution automatique au niveau du draw. Il retarde la traduction de la liste de commandes, et donc sa soumission et la fin de la frame, ou, par réglage optionnel, saute le draw. La substitution (matériau de repli) n'existe qu'au niveau de la création du proxy, pas au draw.

### 4.3 Chemin « cache fichier de PSO »

1. En développement : le journal des PSO réellement liés est enregistré (avec première frame d'usage, dernière frame, nombre de liaisons, résultat du précache) et sauvegardé.
2. Les fichiers de plusieurs sessions sont fusionnés hors ligne, empaquetés avec le jeu comme données d'amorçage immuables.
3. Au lancement : un fichier d'amorçage et un fichier utilisateur inscriptible sont ouverts ; les PSO sont compilés par lots (50 par lot, 16 ms de budget en mode rapide ; 1 par lot en arrière-plan ; 500 par lot pour le pool de précache). Trois ordres de tri existent : ordre du fichier, première utilisation, plus fréquent d'abord.
4. Un mode « rapide » est prévu pour les écrans de chargement, un mode « arrière-plan » derrière un menu ; l'appelant peut suspendre, reprendre et demander le nombre de PSO restants pour maintenir l'écran de chargement.
5. Par défaut, quand le précache est actif, ne sont rejoués que les PSO que le précache a manqués (manqués, non suivis, trop tard), plus les PSO des shaders globaux.
6. Chaque session peut ajouter au fichier utilisateur les PSO manqués ; les entrées inutilisées sont conservées 30 jours (nettoyage désactivé par défaut).

### 4.4 Collecte des PSO par passe de mesh et empreinte de précache

- Chaque passe de mesh (passe de base opaque et translucide, profondeur, vitesse, ombres, ciel, distorsion, anisotropie, variantes mobiles, etc.) fournit un collecteur qui, pour un matériau, une famille de géométrie et des paramètres de composant, reconstruit **à blanc** ce que le draw réel construirait : paire de shaders choisie dans le lot de shaders, états de rasterisation, de profondeur et de mélange, formats des cibles de rendu issus de la configuration des textures de scène, topologie. Une passe sans collecteur est classée « non supportée ».
- Les décisions de filtrage reprennent celles du draw : matériau dessiné ou non dans la passe, matériaux d'interface ignorés, transition de LOD par dithering seulement pour les objets non mobiles, deux PSO de translucide quand le rendu passe par une cible séparée (formats différents), variante « sous l'eau » en option. Pour la passe de base, par défaut seule la politique sans lightmap est collectée ; un réglage non livré par défaut énumère toutes les politiques possibles (précision de la section 17.3).
- Chaque demande porte un drapeau « requis » : le collecteur distingue les PSO certains de ceux simplement possibles ; les statistiques de validation marquent ensuite chaque PSO « utilisé » ou « non utilisé » et sa durée de compilation.
- L'énumération part du lot de shaders du matériau, qui connaît, par famille de géométrie, la liste des shaders compilés ; le collecteur n'a donc rien à compiler, seulement à instancier les shaders RHI (d'où la décompression en arrière-plan, trop lente pour le thread de jeu).
- **Empreinte.** Deux niveaux. L'empreinte d'état combine : hash de la déclaration de sommets, hash de chacun des shaders (sommet, pixel, géométrie, mesh) avec leurs constantes de spécialisation, états de mélange, de rasterisation, de profondeur/pochoir, taux d'ombrage, topologie, test de bornes de profondeur. L'empreinte complète y ajoute les formats et indicateurs de cibles de rendu (limités aux indicateurs pertinents), les actions de chargement/stockage, l'accès profondeur/pochoir, le nombre d'échantillons, le multi-vue, la rasterisation conservative et la densité de fragments. Le draw réel recalcule la même empreinte à partir de son état réel : toute divergence d'un seul champ donne un « manqué ».
- Les composants appellent la collecte au chargement et tiennent des compteurs de références sur les demandes ; les demandes sont libérées à la décharge. Un changement d'option de rendu qui influence les commandes de mesh vide les demandes et relance la collecte.

### 4.5 Création effective d'un pipeline selon la plateforme

- **Metal.** Un pipeline est construit à partir d'un descripteur (fonctions de sommet et de fragment, formats de cibles, mélange, déclaration de sommets masquée par les entrées réellement lues) puis créé par un appel **synchrone** de l'API système, qui bloque le thread appelant le temps de compilation du pilote (le compilateur de pipelines de Metal). L'asynchronisme vient entièrement du cache générique de PSO (tâche sur un pool), pas de l'API. Un cache de pipelines propre à Metal, protégé par verrous lecture/écriture, déduplique les créations simultanées (le second demandeur attend un événement) et conserve **tous** les pipelines pour la durée du programme par défaut, au prix de mémoire, ce qui évite de bloquer de nouveau un thread sur une compilation du pilote ; un réglage permet de ne rien conserver. Sur le chemin bindless, une petite fonction d'entrée de sommets générée par le convertisseur est compilée à part et liée au pipeline (une par déclaration de sommets). Les bibliothèques de shaders natives sont projetées en mémoire. Le cache fichier de PSO d'UE est désactivé par défaut sur Metal quand le précache est actif. Une archive binaire de pipelines propre à Metal existe, mais c'est un mode de moissonnage lancé à la main par option de ligne de commande : on joue, on déclenche une sauvegarde, puis on relance en mode « utiliser » ; l'archive n'est valide que pour le même GPU et la même version de système. Un pipeline de **calcul** Metal suit un autre régime que le pipeline graphique : il n'est pas créé à l'enregistrement mais paresseusement, au premier usage, sur le thread qui traduit la liste de commandes et sous verrou ; un échec y est fatal, alors qu'un échec de pipeline graphique est renvoyé à l'appelant (voir `rhi`, CL-12 et RHI-F10). Le précache de PSO ne couvre donc pas la création d'un pipeline de calcul au premier dispatch, et chaque shader de calcul d'une passe de rendu est un risque de saccade à la première utilisation `[à vérifier]` pour l'effet réel du précache des shaders globaux de calcul.
- **D3D12.** Deux niveaux de cache : un cache haut niveau (initialiseur du moteur) et un cache bas niveau par descripteur natif, avec comptage de références ; la création du PSO natif se fait hors du verrou pour permettre à plusieurs threads de créer des PSO différents en parallèle. Le précache peut être « conscient du cache du pilote » : il ne précache pas les PSO que le pilote considère comme semblables (heuristique par fabricant). Une option garde en mémoire le blob des PSO précachés ou utilisés pour réduire les blocages. Une bibliothèque de pipelines du système est mentionnée comme chantier non fait. Un seuil de 100 ms déclenche un avertissement de blocage.
- **Vulkan.** Cache de pipelines natif persistant, découpé en morceaux (environ 20 PSO par morceau ; environ 40 Mo résidents ; au démarrage, au-delà d'environ 300 Mo le cache entier est supprimé et reconstruit), projeté en mémoire, compressé. Un cache LRU limite le nombre de PSO résidents et la mémoire des modules de shaders. La création utilise les bibliothèques de pipelines (liaison rapide de morceaux précompilés ; l'option de liaison optimisée échange du temps CPU contre du temps GPU ; un troisième mode est prévu et non écrit). Une création de test qui échoue si la compilation est nécessaire sert à savoir si un PSO est déjà dans le cache du pilote.

### 4.6 Chemin « rien ne change »

Quand la scène est stable, le cache est interrogé par commande de mesh une fois par changement de PSO dans la liste (le résultat du précache est mémorisé dans la commande). L'éviction des entrées inutilisées tourne à intervalle (60 secondes par défaut). Aucun recalcul de shader. Le coût est une recherche par hash par changement de PSO, plus un état par entrée.

### 4.7 Chaîne de traduction vers Metal et préprocesseur

1. **Préprocesseur interne.** Les sources de shaders sont préprocessées dans le moteur par un préprocesseur C maison (pas par le compilateur de shaders) : inclusions virtuelles, macros issues des dimensions de permutation et de l'environnement de compilation, fichiers d'inclusion générés (déclarations des buffers uniformes, famille de géométrie, code de matériau), macros personnalisées pour les affichages de texte et les assertions de shader. Il utilise un tampon par thread (1,25 Mo par défaut, borné de 64 Ko à 4 Mo) et un cache de dépendances d'inclusion partagé ; la source préprocessée est l'entrée du hash de job. La plateforme impose l'inclusion d'un en-tête commun, sinon erreur.
2. **Compilateur de shaders de base.** HLSL est compilé par DXC (via une couche d'adaptation) vers DXIL ou SPIR-V. Un minifieur et un passage d'élimination de code mort réduisent la source et les sorties.
3. **Metal, chemin moderne (bindless, par défaut pour la classe SM6 sur Mac).** DXIL est converti en code Metal par le Metal Shader Converter d'Apple, avec une signature racine à style D3D12 (paramètres racine pour les buffers constants, échantillonneurs statiques), les ressources sont lues par indices dans des tas de descripteurs. Le convertisseur rend une bibliothèque Metal par shader plus un JSON de réflexion ; les bibliothèques sont ensuite assemblées par les outils d'Apple. Nanite, le ray tracing et les atomiques 64 bits sont réservés à cette classe.
4. **Metal, chemin hérité (classe SM5 sur Mac : la plateforme déclare le bindless supporté, mais la configuration par défaut le désactive).** HLSL → SPIR-V → traduction en source Metal par SPIRV-Cross → compilation par l'outil Metal d'Apple. Le moteur maintient donc deux chaînes de traduction pour la même cible, avec des capacités différentes.
5. **Contraintes d'outillage.** Le chemin moderne exige une version récente de l'environnement de développement d'Apple et ne fonctionne que sur Mac ; les erreurs de réflexion de DXC sont contournées par rustines (par exemple un tableau de matrices réduit à une matrice).

### 4.8 Compilation à la demande (développement et appareils cibles)

- En éditeur, un lot de shaders manquant pour un matériau est compilé de façon asynchrone par le gestionnaire de compilation ; en attendant, le matériau par défaut est affiché. Les matériaux « spéciaux » par défaut sont compilés de façon synchrone au démarrage, ou groupés en asynchrone tôt dans le démarrage.
- Un service de compilation à la demande (ODSC) existe pour les appareils sur lesquels le jeu tourne avec un contenu cuit sans compilateur : le client, lancé avec l'adresse d'un serveur (ou en cook-on-the-fly), envoie par lots (200 demandes par message par défaut) des requêtes « matériau, famille de géométrie, pipeline de shaders, permutation, plateforme, niveau de fonctionnalité, qualité » ; le serveur compile et renvoie les shaders, qui sont intégrés aux lots de shaders. Une cuisson incomplète est tolérée (cartes incomplètes traitées).
- La tâche de collecte du précache suspend les recompilations forcées d'ODSC pendant qu'elle travaille.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | déclaration des types de shaders, dimensions de permutation, règles de filtrage | code du moteur et des modules | à l'initialisation | statique ; sert aussi à la clé de cache |
| entrée | graphe de matériau → source générée | matériaux | à la modification / au cook | hors runtime cooké |
| entrée | requêtes de PSO (graphiques, calcul, ray tracing) | rendu, passes de mesh | par commande de mesh | empreinte complète des états |
| entrée | demandes de précache avec priorité | composants, matériaux, ressources | au chargement | dédupliquées |
| entrée | fichiers de cache de PSO (amorçage + utilisateur) | disque | au lancement | versionnés par jeu et plateforme |
| sortie | PSO prêt ou événement d'achèvement | rendu | par draw | peut forcer l'attente |
| sortie | shaders RHI créés à la demande | RHI | à la première utilisation | verrous par seaux |
| sortie | résultat de précache par draw (actif, terminé, manqué, trop tard, non supporté, non suivi) | statistiques, cache fichier | par draw | alimente la validation |
| sortie | statistiques de création à l'exécution et de saccades | profilage, CSV | par frame | seuil de saccade 20 ms |
| sortie | liaison des paramètres (offsets dans la struct, indices de buffer) | passes de rendu | à la création du shader | figé dans le lot de shaders |

## 6. Modèle d'exécution

- **Compilation hors ligne / éditeur** : un thread gestionnaire, des processus ouvriers séparés (communication par fichiers, mémoire surveillée, ajustement dynamique du nombre d'ouvriers, abandon puis repli en local en cas de plantage), une option distribuée sur un réseau de machines. Les jobs ont cinq niveaux de priorité ; les shaders globaux ont au moins la priorité haute ; les compilations synchrones sont poussées au plus haut. Un cache de jobs mémoire (5 % de la RAM, plafonné à 16 Go) puis le DDC évitent de recompiler un job déjà vu, la clé étant le hash de l'entrée du job. Les résultats sont traités sur le thread de jeu avec un temps cible par frame (compromis vitesse / saccade).
- **Précache** : tâche de collecte sur un thread d'arrière-plan ; le matériau est maintenu par référence forte, libérée sur le thread de jeu (contrainte de ramasse-miettes). Pool dédié de threads de compilation, priorité de thread relevable pour les requêtes de plus haute priorité.
- **Création de PSO au draw** : tâche sur le pool général (option : sur le thread RHI). Le thread de rendu ne la possède pas ; il ajoute une dépendance à la liste de commandes.
- **Cache de PSO** : tables protégées, consolidation asynchrone possible sans rendez-vous thread de rendu / thread RHI.
- **Création de shader RHI** : multithread permis seulement si la RHI le déclare ; sinon thread de rendu.
- **Metal** : la création d'un pipeline bloque le thread qui l'exécute (tâche du pool) ; les demandes identiques simultanées sont fusionnées par événement. **D3D12** : création hors verrou, parallèle. **Vulkan** : création par tâches, avec un mode de repli mono-thread et un verrou sur le cache natif partagé.
- **Collecte de précache** : l'énumération se fait sur le thread d'arrière-plan avec une étiquette « thread de jeu parallèle » pour pouvoir toucher aux données de matériau ; la collecte d'un composant est abandonnée si le cycle de vie des demandes a changé entre-temps.
- **Compilation à la demande** : un thread dédié échange des messages avec le serveur ; les résultats sont consommés sur le thread de jeu par un ticker.
- **Frame** : une purge d'éviction en début de frame ; les lots du cache fichier sont tirés par un objet « tickable » du thread de rendu.

## 7. Mémoire

- Un lot de shaders contient les shaders de ses permutations ; la table des indices vers l'archive évite de dupliquer le code. Le contenu est une image mémoire figée, sérialisée telle quelle (peu de désérialisation).
- Les groupes compressés sont décompressés dans un allocateur de pile temporaire au moment de la création du shader, puis libérés ; le code préchargé est conservé tant qu'il n'a pas été utilisé pour créer un shader.
- Les shaders RHI créés sont mis en cache par index dans des seaux à verrous lecture/écriture.
- Option « créer à la charge » : tous les shaders sont créés au chargement, ce qui réduit les saccades au prix de mémoire.
- PSO précachés : libérés immédiatement après création par défaut. Une option les garde en mémoire (limites 2000 graphiques, 1000 calcul) pour accélérer la recréation, mais seulement sur certains fabricants de GPU ; elle s'adresse à des pilotes dont le cache interne est peu fiable.
- Cache de jobs de compilation : plafond de 5 % de RAM / 16 Go.
- Le journal des PSO enregistre un état complet par entrée (67 champs dans la forme textuelle) ; coût significatif pour des milliers d'entrées.

## 8. Invariants

- **INV-1** Une permutation est identifiée par un entier unique par type de shader ; la même identité donne le même code (hash d'entrée stable).
- **INV-2** Un lot de shaders est immuable après compilation ; le renouvellement passe par un nouveau lot de shaders.
- **INV-3** Aucun code de shader n'est dupliqué dans l'archive : égalité de hash signifie partage.
- **INV-4** Un shader dont la création a commencé ne peut plus être précharge (état « ne peut plus être préchargé »).
- **INV-5** Un PSO ne peut être utilisé que si ses cibles de rendu correspondent à celles de la liste de commandes (vérifié hors builds finaux).
- **INV-6** Les builds cookés sur plateformes à données cuites n'ont pas de compilateur de shaders ; toute demande de compilation y est fatale.
- **INV-7** Un fichier de cache de PSO n'est valide que pour une version de format, une plateforme et une version de contenu ; sinon il est ignoré.

## 9. Cas limites et pièges

- **CL-1 Draw sans PSO prêt.** UE empêche la traduction de la liste de commandes de commencer avant la fin de la compilation, ce qui retarde sa soumission au GPU (voir 4.2). Piège : une seule demande lente retient toute la liste, donc la frame.
- **CL-2 Précache « presque terminé ».** Le PSO existe mais n'est pas fini : résultat « trop tard » comptabilisé, escalade de priorité, mais le draw attend quand même.
- **CL-3 Précache sans effet réel.** Le précache est une préchauffe du cache du pilote autant qu'un objet ; sur certains pilotes la recréation du PSO au draw reste lente alors qu'un précache a eu lieu. UE a un détecteur de « cache du pilote suspect » (précaché mais recréé en plus de 80 ms, plus de 100 fois).
- **CL-4 Couverture incomplète.** Le précache ne couvre que ce qui passe par les collecteurs de passes de mesh. Les shaders globaux, les éléments dessinés hors commandes de mesh ou certaines familles de géométrie sont « non supportés » ou « non suivis ».
- **CL-5 Résultat du précache dépendant de la configuration.** Le jeu de PSO collectés par un composant dépend de paramètres de rendu et d'options (qualité de translucide, ombres, occlusion, etc.) ; un changement d'option en cours de partie crée des PSO non précachés.
- **CL-6 Création à la charge vs paresseuse.** Sans création à la charge, le premier draw d'un shader déclenche décompression + création côté pilote ; une attente bloquante sur le préchargement est signalée au-delà de 1 ms.
- **CL-7 Cache fichier et précache cohabitent mal.** Sur Metal, le cache fichier est désactivé par défaut quand le précache est actif ; les deux sont compatibles mais non activés ensemble.
- **CL-8 Éviction.** Un PSO évincé après inactivité (60 s) est recréé plus tard : une scène qui revient sur un état ancien peut re-saccader.
- **CL-9 Compilation à l'exécution en éditeur.** Un lot de shaders non prêt fait afficher un matériau par défaut ; les interactions (changement de qualité, usage) relancent des compilations en cascade.
- **CL-10 Version du pilote.** Les caches de pilote (fichiers de cache d'objets, archives binaires) sont invalidés par une mise à jour du système : le cache fichier de PSO d'UE reste valide mais la compilation redevient longue.
- **CL-11 Empreinte à un champ près.** Le précache ne sert que si l'empreinte complète coïncide avec celle du draw : un format de cible, un indicateur, un nombre d'échantillons ou une action de chargement différents rend le PSO précaché inutile, sans erreur.
- **CL-12 Collecteur divergent du draw.** Chaque passe reconstruit à blanc l'état de son draw ; toute évolution de l'un sans l'autre produit des manqués. Une passe sans collecteur n'est jamais préchauffée.
- **CL-13 Précache D3D12 « conscient du pilote ».** En ne précachant pas les PSO que l'heuristique juge semblables pour le pilote, UE parie sur le comportement interne du pilote ; une divergence donne des saccades que le moteur croit avoir évitées.
- **CL-14 Cache Vulkan trop gros.** Au-delà d'un seuil de taille au démarrage, tout le cache natif est supprimé : retour à zéro, saccades au run suivant.
- **CL-15 Archive binaire de Metal.** Valable seulement pour le même GPU et le même système, moissonnée à la main : elle n'est pas distribuable à des machines différentes.
- **CL-16 Bindless non uniforme.** Selon la classe de plateforme Metal, le moteur compile par l'un ou l'autre des deux chemins (avec ou sans descripteurs bindless) : un shader peut donc exister en deux variantes, et des fonctions ne sont disponibles que sur le chemin moderne.
- **CL-17 Plafond de permutations par assertion.** Un type de shader global qui dépasse un plafond codé en dur (832 permutations, 1 368 avec le modèle de matériau Substrate) déclenche une assertion « probablement plus que nécessaire » ; le plafond a été relevé quand la limite a été atteinte.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Nombre de shaders de matériau | travail inutile potentiel | au cook / en éditeur | matériaux × familles de géométrie × passes × permutations (voir ci-dessous) |
| Compilation de shaders | thread, processus, I/O fichiers | cook, éditeur, première utilisation en dev | nombre de jobs, nombre de cœurs, taille de source |
| Création de PSO | thread de tâche ; attente de liste | premier usage d'un état | nombre d'états distincts (matériau × passe × format de cible × mélange) |
| Précache à la charge | thread d'arrière-plan, décompression | chargement de composant | composants × matériaux × passes |
| Création de shader RHI | thread, verrou RW par seau | première utilisation | nombre de shaders utilisés |
| Précharge de groupes de shaders | I/O asynchrone, mémoire | chargement de matériau | taille des groupes (≤ 1 Mo non compressé) |
| Rejeu du cache fichier | threads de compilation | lancement | nombre d'entrées du cache |
| Journal du cache fichier | allocation, verrou | à chaque nouveau PSO | nombre de PSO distincts |
| Interrogation du cache par draw | indirection, hachage | par changement de PSO dans une liste | nombre de commandes de mesh |
| Éviction | travail périodique | toutes les 60 s | taille du cache |
| Création d'un pipeline Metal | appel système bloquant | premier usage d'un état | états distincts ; conservés pour toute la vie du programme |
| Pipelines Metal conservés | mémoire | durée du programme | nombre de PSO distincts |
| Préprocesseur de shaders | CPU, tampon par thread (1,25 Mo) | à chaque job | taille des inclusions, nombre de permutations |
| Deux chaînes de traduction Metal | travail de développement et de cook | cook | nombre de plateformes Metal |
| Collecte de précache | thread, décompression | chargement | composants × matériaux × passes ; énumère toutes les politiques de lightmap par défaut |

Ordres de grandeur constatés (comptages de déclarations dans le Runtime, pas des chiffres de jeu) : plus de 1 100 déclarations de shaders globaux ; environ 137 déclarations de shaders de matériau (130 dans le renderer) ; environ 210 déclarations de shaders génériques ; 16 déclarations de familles de géométrie dans le Runtime ; plus de 240 fichiers du renderer filtrent les permutations. La passe de base déclare, pour chacune d'une dizaine de politiques d'éclairage indirect, un shader de mesh, un vertex shader, deux pixel shaders (disposition par défaut ou vitesse forcée), trois shaders de calcul et trois shaders de work graph, soit une dizaine de types par politique, donc de l'ordre de cent types pour la seule passe de base avant filtrage, par couple matériau × famille de géométrie. Chaque type peut en outre porter des dimensions booléennes ou entières supplémentaires. Chiffres lus : le moteur journalise, par type de shader global, le nombre de permutations compilées contre le nombre déclaré (« N sur M »), et plafonne chaque type à 832 permutations (type de culling de Nanite) ou 1 368 avec Substrate (le shader d'éclairage différé), ce qui donne l'ordre de grandeur du pire cas d'un seul type. Les plugins ajoutent plus de 460 déclarations de shaders globaux en plus des 1 100 du Runtime ; le dossier de sources de shaders contient environ 580 fichiers de programmes et 570 fichiers d'inclusion pour 16 Mo. Les familles de géométrie sont 16 dans le Runtime, plus les variantes de skinning et 6 dans les plugins. Le nombre réel de permutations après filtrage pour un matériau type n'est pas écrit dans le source : il n'y a qu'un journal d'exécution (nombre de shaders par lot de shaders) et des statistiques de compilation (`[à vérifier]` : aucune valeur chiffrée par matériau n'a pu être lue sans exécuter le moteur). Deux faits structurels le bornent : la disposition d'un lot de shaders ne dépend que d'un ensemble de paramètres de matériau (domaine, mode de mélange, modèles de shading, usages), donc deux matériaux de mêmes caractéristiques ont la même liste de types ; et un paramètre statique d'instance (interrupteur, masque de composante, couche de terrain) crée un lot de shaders distinct, donc multiplie les shaders.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SHD-F1` | Explosion combinatoire des variantes | chaque matériau produit des shaders par famille de géométrie, par passe, par politique d'éclairage, par dimensions booléennes ; tout est compilé séparément | temps de cook et d'éditeur élevés, archives volumineuses, très grand nombre de PSO à préparer | D6, D10 | haute |
| `SHD-F2` | Le draw peut attendre la compilation | dépendance d'achèvement ajoutée à la liste de commandes, dont la traduction attend, quand le PSO n'est pas fini | saccade de frame entière à la première apparition d'un état | D6, D15 | haute |
| `SHD-F3` | Précache de meilleur effort sans garantie | collecte limitée aux composants et passes connus ; couverture « non supporté / non suivi » ; empreinte d'état qui doit coïncider avec celle du draw réel | PSO manqués inévitables ; saccades résiduelles | D6 | haute |
| `SHD-F4` | Saut de draw désactivé par défaut, substitution seulement au niveau du proxy | pas de mécanisme intégré de repli par draw | pop-in (proxy retardé) ou attente (draw bloqué) ; pas de comportement uniforme | D6 | moyenne |
| `SHD-F5` | Compilation de shaders à la volée en développement | compilation à la première utilisation du matériau, boucle de retour via fichiers et processus ouvriers | itération lente, ressources CPU saturées, risque d'incohérence entre développement et build cooké | D10 | haute |
| `SHD-F6` | Création de shader RHI paresseuse avec attente bloquante | décompression + création au premier usage ; attente si la précharge est en cours | micro-saccades au premier draw d'un shader | D13, D6 | moyenne |
| `SHD-F7` | Plusieurs systèmes de préparation qui se chevauchent | précache à la charge, cache fichier enregistré, cache de pilote, précache en mémoire par fabricant, archives binaires Metal, mode de préchargement des shaders | complexité de configuration ; effets croisés (cohabitation désactivée par défaut sur Metal) ; difficile de savoir ce qui est réellement chaud | D6 | moyenne |
| `SHD-F8` | Cache fichier de PSO construit par jeu humain | entrées collectées en jouant ; fusion manuelle ; invalidation par version de contenu | couverture dépendante de la session de capture ; PSO nouveaux manqués après chaque mise à jour de contenu | D6, D10 | moyenne |
| `SHD-F9` | Éviction par minuterie | purge périodique des PSO inutilisés | recréation (et saccade) lors d'un retour sur un état ancien | D6 | basse |
| `SHD-F10` | Dépendance au cache interne du pilote | précache qui ne tient pas dans la mémoire du pilote ; détecteur de suspicion de cache dégradé | durée de création imprévisible entre machines et versions | D6 | moyenne |
| `SHD-F11` | Allocation et verrous au premier usage | décompression sur pile temporaire, tables de shaders sous verrous | coût au premier draw, contention possible | D4 | basse |
| `SHD-F13` | Création d'un pipeline Metal bloquante | seul appel système synchrone ; l'asynchronisme n'est qu'un pool de tâches du moteur ; pipelines conservés en mémoire pour toute la vie du programme | la durée dépend du compilateur du pilote ; la mémoire croît avec les états distincts ; sans cache, le second lancement recompile ; le pipeline de calcul Metal, lui, est compilé au premier usage sur le thread de traduction, sous verrou, avec échec fatal (voir `rhi`, RHI-F10) : il ajoute une saccade du côté calcul qu'aucun préchauffage graphique ne couvre | D6 | haute |
| `SHD-F14` | Archive binaire de Metal moissonnée à la main | mode de ligne de commande, sauvegarde manuelle, valable pour un GPU et un système précis ; cache fichier d'UE désactivé par défaut | pas de préchauffage distribuable pour Metal | D6, D10 | moyenne |
| `SHD-F15` | Heuristiques sur le comportement du pilote | précache D3D12 qui saute des PSO « semblables » ; détecteur de cache suspect ; mode de conservation par fabricant | dépend de détails internes non garantis ; comportement variable par machine | D6 | moyenne |
| `SHD-F16` | Collecteurs de PSO dupliquant la logique de chaque passe | chaque passe reconstruit à blanc ses états, formats de cibles compris ; empreinte complète à un champ près | divergences silencieuses ; PSO manqués après chaque évolution d'une passe | hors liste | haute |
| `SHD-F17` | Deux chaînes de traduction pour Metal | chemin DXC → convertisseur d'Apple (bindless) et chemin SPIR-V → source Metal | double maintenance, double surface de bogues, fonctions réservées à un chemin | hors liste | moyenne |
| `SHD-F18` | Plafond de permutations par assertion, sans budget global | seuil fixe par type de shader global ; aucune borne par matériau | l'explosion n'est détectée qu'à la compilation d'un type, pas à la conception | D6 | basse |
| `SHD-F19` | Cache Vulkan purgé en bloc au-delà d'un seuil | suppression de tout le cache natif au démarrage | retour à zéro et saccades | D6 | basse |
| `SHD-F20` | Spécialisation tardive partielle | seulement la famille Vulkan ; un seul consommateur ; compilation exponentielle en nombre de dimensions ; trois « à faire » ; préchauffage de calcul absent ; deux modèles de compilation pour un même texte de shader | gain inégal selon la plateforme, coût déplacé à la création du pipeline | D6 | moyenne |
| `SHD-F21` | Repli par shader uniforme limité à trois familles de passes | lumière, ombres virtuelles, brouillard seulement ; tous les autres dessins attendent ou sautent | un seul type de dessin est garanti sans attente de compilation | D6 | moyenne |
| `SHD-F12` | Compilation de shaders couplée aux données de matériau dans le moteur | source générée par le graphe de matériau puis compilée dans le même processus | aucune frontière nette entre le contenu et la chaîne de compilation | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Attendre la fin d'une compilation en empêchant de traduire la liste de commandes entière, donc de la soumettre : la raison est historique (garantir qu'un draw ne soit jamais perdu), au prix d'une saccade imprévisible.
- Un précache fondé sur une collecte de PSO « par supposition » (combinaisons possibles de composants et de passes) plutôt que sur l'ensemble connu des états, ce qui crée à la fois des PSO inutiles et des manques.
- Multiplication de caches et de modes (précache, cache fichier, cache de pilote, archive binaire, création à la charge, mode de préchargement) à régler à la main selon la plateforme.
- Réglages critiques exposés comme autant de variables séparées, dont certaines lisibles seulement au démarrage.
- Compilation de shaders par processus ouvriers à communication par fichiers : contrainte d'architecture du moteur C++.
- Éviction temporelle des PSO sans lien avec l'usage du contenu chargé.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- La déduplication des codes de shaders par hash dans l'archive, et le lot de shaders qui ne garde que des indices.
- La compression par groupes de taille bornée, décompressée à la demande très vite.
- Les dimensions de permutation déclarées de façon typée, avec des règles de filtrage qui retirent les variantes inutiles par plateforme et par usage.
- L'identité de chaque job de compilation par hash de son entrée, avec cache de jobs et DDC partagé : zéro recompilation d'un job déjà vu.
- Les priorités de compilation (global avant matériau, synchrone avant arrière-plan) et la limitation mémoire des ouvriers.
- Un état de précache à six issues avec statistiques de saccades à l'exécution et seuil de saccade : on sait mesurer le problème.
- Les lots de précompilation avec budget temps, les modes « rapide » et « arrière-plan », et le compte de PSO restants pour maintenir un écran de chargement.
- L'enregistrement des PSO réellement utilisés, avec première frame d'usage et nombre de liaisons, qui permet de trier la précompilation par utilité.
- L'escalade de priorité quand un PSO précaché est requis pour dessiner.
- La liaison de paramètres calculée une fois à la compilation (offsets, indices) puis figée avec le shader.
- L'alignement uniforme à 16 octets des paramètres, vérifié à la compilation côté moteur.
- Le chemin Metal moderne par conversion du bytecode d'un compilateur unique vers un format Metal avec descripteurs « bindless », plus des bibliothèques natives.

## 14. Exigences et questions pour le design

**Exigences**

- **EX-1** Aucun draw ne doit jamais attendre une compilation de shader ou de pipeline en jeu (D6). Toute compilation attendue est terminée avant la première frame qui peut en avoir besoin, ou son absence est un échec mesuré.
- **EX-2** L'ensemble des variantes de shaders et de pipelines nécessaires à un build doit être connu et énumérable avant l'exécution, avec leur nombre rapporté par plateforme.
- **EX-3** Le nombre de variantes compilées doit être borné par construction et mesuré ; une nouvelle dimension de permutation doit annoncer son coût en variantes.
- **EX-4** La chaîne de compilation doit être déterministe : même entrée, même sortie ; la clé de cache est le hash de l'entrée.
- **EX-5** Les shaders compilés doivent pouvoir être mis en cache sur disque et partagés entre machines, sans dépendre de l'ordre de compilation.
- **EX-6** La création de pipeline doit pouvoir se faire hors du thread de rendu, avec une politique explicite pour un pipeline non prêt (documentée et testée), jamais une attente implicite.
- **EX-7** Le chargement d'un shader doit être sans désérialisation lourde ni allocation sur le chemin chaud (D4, D13).
- **EX-8** La liaison des paramètres de shader doit être validée à la compilation ou au chargement, pas au premier draw ; un paramètre manquant est une erreur.
- **EX-9** L'itération sur un shader doit se faire à chaud sans relancer le moteur ni recompiler le monde (D10) ; les temps d'itération sont mesurés.
- **EX-10** Les statistiques de saccade de pipeline (création à l'exécution, durée, cause) sont collectées et exploitables en test automatique.
- **EX-11** Les cibles Metal, D3D12 et Vulkan partagent une chaîne de compilation unique avec un format intermédiaire commun ; les écarts de plateforme sont explicites.
- **EX-12** La disposition des buffers uniformes est la même côté moteur et côté shader, vérifiée automatiquement.

- **EX-13** Le calcul de l'empreinte des PSO nécessaires et celui de l'empreinte du draw doivent venir d'une **même source de vérité** (une seule description d'état par passe), de sorte qu'un changement d'état ne puisse pas diverger entre préparation et utilisation.
- **EX-14** Sur Metal, la création d'un pipeline est supposée bloquante : le design doit la placer hors de tout thread critique et en connaître la durée mesurée.
- **EX-15** Un cache de pipelines persistant doit être alimentable hors ligne (à l'installation ou au build), pas seulement par une session de jeu ; son invalidation (version du pilote, du système, du contenu) doit être détectée et signalée.
- **EX-16** Une seule chaîne de traduction par plateforme cible ; les écarts de capacités entre classes de plateformes sont déclarés dans une table de capacités.
- **EX-17** La compilation à la demande sur un appareil cible, si elle existe, doit être explicitement une fonction de développement, jamais un chemin de production.
- **EX-18** Les dispositions de buffers uniformes sont générées d'une source unique vers le moteur et le shader ; le hash de disposition accompagne le shader compilé et est comparé au chargement.
- **EX-20** Toute dimension de variation dit si elle est permutée, spécialisée ou branchée à l'exécution, et le design mesure, par plateforme, ce que chaque choix coûte en programmes compilés, en pipelines créés et en vitesse GPU (17.1, 17.2).
- **EX-21** Quand un pipeline d'un dessin n'est pas prêt, une variante de repli qui ne demande aucune compilation nouvelle est employée plutôt qu'une attente, pour tout type de dessin et pas seulement l'éclairage (17.2).
- **EX-19** Un budget de permutations par type de shader et par matériau est déclaré, mesuré et affiché au build ; son dépassement fait échouer le build.

**Questions**

- **Q-1** Quel est l'ensemble de PSO nécessaires et comment le connaît-on avant l'exécution (énumération statique, capture, ou les deux) ?
- **Q-2** Que fait le moteur d'un pipeline imprévu : échec, repli explicite, ou autre ? Comment le mesurer ?
- **Q-3** Jusqu'où réduire les permutations par spécialisation tardive plutôt que par compilation séparée, et à quel coût GPU ? (Réponse de lecture partielle en 17.1.)
- **Q-4** Quelle durée de démarrage est acceptable pour compiler tous les pipelines ? Que fait-on pendant ce temps ?
- **Q-5** Que se passe-t-il à la mise à jour du pilote : le cache disque est-il invalidé, et à quel coût ?
- **Q-6** Quelle place pour l'archive binaire native de Metal, et comment l'alimenter à l'installation ?
- **Q-7** Quel format intermédiaire de shader choisir pour trois plateformes, et quelle chaîne d'outils est admissible comme dépendance ?
- **Q-9** Faut-il un seul mode bindless sur toutes les cibles ? Que perd-on sur celles qui ne l'offrent pas ?
- **Q-10** Combien de PSO le design admet-il de garder résidents (Metal les garde tous par défaut) et quelle est la politique d'éviction ?
- **Q-11** Le repli par variante uniforme doit-il valoir pour tous les dessins de la scène, au prix d'un shader plus lourd pour chaque matériau, ou rester réservé aux passes globales ?
- **Q-12** Les constantes de spécialisation sont-elles acceptables comme dimension de série quand deux des trois API cibles les prennent en charge et la troisième seulement par un mécanisme voisin ?
- **Q-8** Comment le graphe de matériau (hors de cette spec) déclare-t-il ses variantes sans multiplier les shaders ?

## 15. Limites de cette spec

Lu : en-têtes et sections ciblées de l'infrastructure de permutations, du cache d'états de pipeline, du cache fichier, de la bibliothèque de shaders, du gestionnaire de compilation (en-têtes, cache de jobs, vérification des shaders globaux), de la compilation d'un lot de shaders, du précache de composants et de matériaux, des collecteurs de la passe de base, du calcul des empreintes, de la création de pipelines sur Metal, D3D12 (cache) et Vulkan (cache chunké, bibliothèques de pipelines), du préprocesseur de shaders, du chemin Metal (DXC, convertisseur, chemin SPIR-V), de la configuration bindless par plateforme, de la déclaration des buffers uniformes et du service de compilation à la demande.

Reste hors d'atteinte ou non lu, après les lectures de la section 17 (5 décembre 2026). Chaque manque dit avant quel design il doit être lu.

- le nombre exact de permutations après filtrage pour un matériau type, et le nombre de pipelines d'une scène réelle : seul un lancement du moteur sur un contenu les donnerait ; la structure du nombre et ses ordres de grandeur sont en 17.2 et 17.3 (`[à vérifier]`) ; à établir par un banc avant que le design de shaders-et-pipelines ne fixe ses bornes ;
- les collecteurs des passes autres que la passe de base, la profondeur et les ombres (vitesse, profondeur personnalisée, ciel, distorsion, eau, translucidité spécialisée, Lumen, Nanite) : lus par leur déclaration seulement, dont 17.3 donne le rôle ; à lire avant le design de renderer-shading-et-eclairage ;
- le format détaillé des archives de shaders hors Metal (découpe des groupes, compression) : survol, voir 17.6 ; à lire avant le design de shaders-et-pipelines, pour son volet multi-plateforme ;
- l'efficacité réelle du précache hors de la validation intégrée (mesure) ; à établir par un banc, avant de figer l'objectif de saccades du design de shaders-et-pipelines ;
- l'efficacité GPU des variantes spécialisées et des variantes uniformes comparée à une compilation séparée (17.1 et 17.2) : banc, par pilote ;
- la sortie exacte de la déclaration générée des buffers uniformes pour les structures imbriquées en tableau (17.7) et les points `[à vérifier]` de 17.1 et 17.4.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Presque tout passe par la console du moteur ou par le code ; peu d'éléments ont un outil dédié.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou désactiver le précache de PSO | réglage | console, fichier de configuration | oui | lu au démarrage pour certains sous-réglages |
| Choisir le mode asynchrone de création de PSO | réglage | fichier de configuration, lecture seule en cours d'exécution | partiel | non modifiable à chaud |
| Choisir la stratégie de création de proxy quand les PSO ne sont pas prêts | réglage | fichier de configuration | partiel | lecture seule en cours d'exécution |
| Activer le saut de draw d'un PSO non prêt | réglage | console | oui | |
| Régler la priorité et la limite de la file de précache | réglage | console | oui | |
| Booster la priorité d'une demande de précache | action | code seulement | non | utilisé par le moteur, pas par un outil |
| Ouvrir, sauvegarder, fermer le cache fichier de PSO | action | console | oui | |
| Changer le mode de lot du cache fichier, suspendre, reprendre | action | console et code | oui | |
| Nombre de PSO restants à précompiler | lecture | code seulement | non | utile pour un écran de chargement |
| Événements début / fin de précompilation, ouverture / fermeture de cache | événement | délégués, code seulement | non | aucune exposition à un outil |
| Fusion de fichiers de cache de PSO | action | commande hors ligne de l'éditeur | oui | |
| Statistiques de PSO (création, saccades, cache de pilote suspect) | lecture | code, console de dump, CSV | partiel | pas de sortie structurée |
| Dump et validation du précache (par matériau, passe, shader) | lecture | console | oui | texte libre |
| Recompilation des shaders, rechargement à chaud | action | console de l'éditeur | partiel | disponible en éditeur seulement |
| Compilation d'un matériau en arrière-plan, état de la compilation | lecture/action | éditeur (fenêtre de progression), console | partiel | notification graphique |
| Dumps du code intermédiaire et du code compilé | action | console, ligne de commande | oui | |
| Statistiques de compilation (temps, cache de jobs, ouvriers) | lecture | console, journaux | oui | |
| Dump du contenu de la bibliothèque de shaders | lecture | console | oui | |
| Nombre et poids des permutations d'un matériau (instructions, statistiques) | lecture | éditeur (fenêtre de statistiques de matériau) | non | interface graphique seulement |
| Ajout d'une dimension de permutation, filtrage de variantes | action | code seulement | non | décision du développeur du shader |
| Liaison et validation des paramètres | lecture | code, assertions | non | |
| Moissonner et réutiliser l'archive binaire de pipelines de Metal | action | option de ligne de commande + commande de sauvegarde | oui | dépend du GPU et du système |
| Lancer un serveur ou un client de compilation à la demande | action | option de ligne de commande | oui | réglage seulement par ligne de commande |
| Demander la compilation d'un matériau et d'une permutation à distance | action | protocole de messages du service, code seulement | non | pas d'interface pour un outil |
| Journal du nombre de permutations compilées par type (« N sur M ») | lecture | journal | oui | texte libre |
| Dump du précache par matériau (utilisé / non utilisé, durée) | lecture | console, fichier CSV | oui | |
| Fusion et tri des PSO du cache fichier (ordre du fichier, première utilisation, plus fréquent) | réglage | fichier de configuration | partiel | |
| Réglages de mémoire des pipelines (Metal conservés, Vulkan LRU, D3D12 blobs) | réglage | fichier de configuration, lecture seule en cours d'exécution | partiel | redémarrage nécessaire |

À ne pas reproduire : les événements et la lecture de progression accessibles seulement par code ; les statistiques de permutations accessibles seulement par une fenêtre ; les sorties de diagnostic en texte libre ; les réglages en lecture seule pendant l'exécution qui imposent un redémarrage.

## 17. Lectures complémentaires du 5 décembre 2026 (DEC-290) : spécialisation tardive, shader d'éclairage uniforme, pipelines d'une scène, pipelines de calcul et de ray tracing, compilation en jeu, archives, buffers uniformes

Cette section comble ce que la section 15 annonçait comme « à lire avant les designs de P2 ». Rien n'a été mesuré ni exécuté : chaque chiffre est un décompte du code ou de la configuration livrée ; ce qui n'a pas été établi ainsi porte `[à vérifier]`.

### 17.1 La spécialisation tardive (réponse de lecture à Q-3)

- **Ce que c'est.** Une dimension de variation peut être déclarée « spécialisée » au lieu de « permutée ». Une dimension permutée donne un programme compilé par valeur. Une dimension spécialisée donne un seul programme où la valeur est une constante de 32 bits laissée ouverte (constante de spécialisation du format SPIR-V), que le pilote fixe quand le pipeline est créé. Le texte du shader est le même dans les deux cas : sur une plateforme qui ne prend pas la spécialisation en charge, la dimension redevient une permutation ordinaire, et le moteur replie alors toutes les valeurs sur l'identifiant complet de la permutation.
- **Où elle existe.** Seules les fiches de plateforme Vulkan pour PC (trois niveaux de fonctionnalité) et Android Vulkan la déclarent. Les fiches de D3D12, de Mac et d'iOS ne la déclarent pas (lu dans les fichiers de configuration des plateformes). L'API de Metal a un mécanisme voisin (constantes de fonction), que ce moteur n'emploie pas pour cela : fait d'API connu, non relu dans le source `[à vérifier]`.
- **Qui s'en sert.** Dans le renderer et ses greffons, un seul consommateur : la découpe de la grille de lumières, dans une version annoncée « expérimentale » mais activée par défaut (valeur du code) là où la plateforme la permet. Six de ses sept dimensions sont spécialisées (liste chaînée, affinage des lumières rectangulaires, découpe par pyramide de profondeur, grille parente, un groupe de threads par cellule, indirection) ; la septième, la taille de groupe, reste une permutation. Sans spécialisation, ce programme demanderait 128 permutations compilées ; avec, il en demande 2 (calcul à partir des déclarations). L'ancienne version non spécialisée reste déclarée et compilée sur toutes les plateformes ; selon le réglage, une seule des deux est préchauffée.
- **Comment le compilateur la traite.** Pour chaque programme à constantes, il parcourt toutes les combinaisons de valeurs (produit des valeurs possibles de chaque dimension), fixe les constantes dans le module intermédiaire, replie les opérations constantes, lance une passe d'optimisation partielle et note quelles ressources restent liées. Les ressources qui disparaissent pour une combinaison sont inscrites dans un tableau d'exclusions, indexé par une empreinte de la combinaison et rangé dans l'en-tête du shader. Le coût de compilation croît donc comme le nombre de combinaisons : pour les six booléens de la grille, 64 passes d'optimisation par programme compilé.
- **Ce qui voyage à l'exécution.** Les valeurs sont un tableau d'entiers attaché à la référence du shader. Elles entrent dans l'empreinte du pipeline graphique, étage par étage, et dans la clé du cache de pipelines de calcul ; elles sont limitées à moins de 32 par étage (assertion) et à 4 octets chacune. Le pilote crée donc un pipeline par combinaison réellement utilisée, au premier usage. **La spécialisation réduit le nombre de programmes compilés et stockés, pas le nombre de pipelines créés** : le coût passe de la compilation hors ligne à la création du pipeline.
- **Liaison.** Un shader à constantes refuse la liaison de ses paramètres si l'appelant ne fournit pas le tableau d'exclusions de sa combinaison ; les ressources exclues reçoivent des descripteurs par défaut, et une ressource non exclue manquante déclenche une assertion.
- **Trous annoncés dans le source.** Trois endroits portent un « à faire » : la création de modules de shaders séparés pour tous les cas de spécialisation (deux sites), l'assemblage de pipelines par bibliothèques (un site), et le préchauffage des shaders de calcul à constantes par le cache fichier. Le ray tracing ne prend pas la spécialisation en charge.
- **Réponse de lecture à Q-3.** L'app de référence ne tranche pas : il l'emploie sur une seule passe de calcul, sur la seule famille Vulkan, sans chiffre de coût GPU dans le source. Ce que la lecture établit : un gain de compilation important pour des booléens qui retirent des ressources ; un coût de compilation exponentiel en nombre de dimensions spécialisées ; un coût déplacé vers la création du pipeline, que le préchauffage ne couvre pas encore pour le calcul ; une exigence de liaison par combinaison. L'efficacité du code produit par le pilote, comparée à une compilation séparée, n'est pas dans le source `[à vérifier : banc, par pilote]`.

### 17.2 Le shader uniforme de repli (ubershader)

- **Principe.** Pour trois familles de passes, le moteur compile à côté des variantes spécialisées une variante « uniforme » : toutes les options sont allumées et chaque option est choisie à l'exécution par un branchement sur une valeur uniforme, au lieu d'être choisie à la compilation. Les trois familles : l'éclairage direct par lumière (passe de rastérisation), la projection des ombres virtuelles (calcul) et la diffusion de lumière du brouillard volumétrique (calcul), qui exclut une plateforme hors cible faute d'échantillonneurs en nombre suffisant.
- **Éclairage par lumière.** Le shader de lumière a 15 dimensions : 3 formes de lumière, 13 dimensions à deux valeurs (dont un entier à deux valeurs pour les cheveux) et le type de tuile de Substrate à 4 valeurs : au moins 98 304 combinaisons déclarées. Des règles de filtrage en écartent presque toutes ; un plafond d'assertion fixe le nombre de permutations réellement compilées à 832, ou 1 368 avec Substrate (soit 1,4 % de l'espace déclaré). La variante uniforme est une par forme de lumière et par état cheveux (commentaire du source : six permutations), au type de tuile le plus complexe présent.
- **Politique.** Seule la variante uniforme est préchauffée par défaut pour les lumières ; les variantes spécialisées ne le sont pas. Au moment du dessin ou du lancement du calcul, le moteur demande si le pipeline de la variante spécialisée est prêt ; la première demande lance son préchauffage avec la priorité la plus haute et répond « non ». Tant que la réponse est « non », la lumière est dessinée avec la variante uniforme. **Aucun dessin d'éclairage n'attend donc une compilation.** Les ombres virtuelles et la diffusion du brouillard font de même pour leur calcul. La même question est mémorisée par empreinte, avec verrou de lecture.
- **Limites.** Ce repli n'existe que pour ces trois familles ; tous les autres dessins gardent la règle de la section 4.2 (attente ou saut). Sa vitesse n'est pas chiffrée dans le source `[à vérifier : banc]` ; le coût attendu est celui d'un shader plus lourd en registres, donc d'une occupation moindre du GPU. Il exige que toutes les ressources de toutes les options soient liées (valeurs par défaut fournies) : la même liste de paramètres sert à tous.

### 17.3 Combien de pipelines pour une scène type

Aucun décompte de scène réelle n'est consigné dans le source ; un chiffre exigerait de lancer le moteur sur un contenu `[à vérifier]`. La lecture donne en revanche la structure du nombre :

- **Par couple matériau et famille de géométrie, et par passe** (réglages livrés par défaut) : passe de profondeur, 1 ou 2 pipelines (le second pour la transition de niveau de détail par tramage, seulement pour les objets non mobiles) ; passe de base, 1 politique d'éclairage (sans carte d'éclairage ; toutes les politiques ne sont énumérées que si on le demande), multipliée par 1 ou 2 pour le tramage ; ombres : trois types (directionnelle, ponctuelle à une passe, projecteur) fois 1 ou 2 réglages de flux de sommets, selon que la famille de géométrie sait fournir la position seule, collectés par un ou deux collecteurs selon que la famille passe par les ombres virtuelles ou classiques, soit de 6 à 12 demandes avant déduplication par empreinte. Viennent s'y ajouter, selon l'objet : vitesse, profondeur personnalisée (seulement sur demande), cartes de surface de Lumen, pipelines de rastérisation programmable de Nanite, passes de translucidité (un type de passe par matériau translucide, plus la vitesse translucide et la lumière en volume), distorsion, ciel, eau, et les matériaux « décalcomanie » et de post-traitement (préchauffés par défaut).
- **Formule.** Le total des pipelines de matériaux est de l'ordre de (matériaux utilisés) × (familles de géométrie utilisées avec chacun) × (de 10 à 16 demandes brutes pour un objet opaque qui projette des ombres, moins sans ombres), moins les doublons. Cette fourchette est un calcul de lecture, pas un résultat.
- **Pipelines globaux.** En plus : le matériau par défaut est préchauffé sous toutes ses combinaisons au démarrage (réglage actif par défaut) ; les shaders globaux à collecteur sont préchauffés (mode par défaut : tous les calculs et un sous-ensemble des passes graphiques) ; les shaders de lumière uniformes (17.2) ; les shaders de post-traitement par matériau.
- **Réglages qui plafonnent.** Pas de plafond global du nombre de pipelines résidents sur Metal (tous gardés par défaut, section 4.5) ; sous Vulkan un cache LRU ; sous D3D12 un blob optionnel. La configuration livrée réduit la charge sur machine à 6 threads ou moins (pas de préchauffage des matériaux d'interface, particules seulement à la création du proxy), et sur mobile (pas de préchauffage des shaders globaux).
- **Correction à la section 4.4.** Par défaut (valeur du code), la passe de base ne collecte que la politique sans carte d'éclairage ; le réglage contraire, non livré par défaut, énumère toutes les politiques possibles. La formulation de la section 4.4 était ambiguë sur ce point.

### 17.4 Création des pipelines de calcul, de ray tracing et de graphes de travail

- **D3D12, calcul.** Même cache à deux niveaux que le graphique : un cache haut niveau par shader, un cache bas niveau par descripteur natif (empreinte du code et de la signature racine). La création se fait hors du verrou, ce qui laisse plusieurs threads créer des pipelines différents en parallèle ; deux threads qui demandent le même descripteur ne créent qu'une fois. La spécialisation n'existe pas ici : une seule clé par programme.
- **Vulkan, calcul.** Clé = hash des constantes de spécialisation, avec comme graine l'identifiant du shader. Lecture sous verrou partagé ; si absent, création en dehors du verrou sur le thread appelant (avec le cache natif partagé en lecture), puis insertion sous verrou d'écriture : **deux threads peuvent créer le même pipeline** ; le second n'est pas inscrit dans la table, et la suppression de l'un retire l'entrée de l'autre `[à vérifier]`. Un avertissement est écrit au-delà du seuil de saccade. La taille de groupe de threads exigée par le shader est transmise au pilote si l'extension le permet.
- **Ray tracing, D3D12.** Un pipeline de ray tracing est assemblé à partir de « collections » : une par shader (génération de rayons, absence d'impact, groupe d'impact, appelable). Chaque collection est compilée par une tâche (les shaders manquants sont compilés en parallèle), est mise en cache par une clé (hash du shader, signatures racine, tailles maximales de charge et d'attributs) et réutilisée par tous les pipelines qui la contiennent. La création attend la fin de toutes les tâches, puis relie le pipeline final : **le thread qui crée attend**, sauf en préchauffage où le mode « partiel » n'exige ni génération de rayons ni impact. Une option (désactivée) crée un pipeline spécialisé par shader de génération de rayons : exécution plus efficace, création plus longue et plus de mémoire. Les pipelines précompilés peuvent être désérialisés au lieu d'être compilés.
- **Ray tracing, Vulkan.** Même idée par bibliothèques de pipelines, une par shader, créées par tâches, puis liées ; même mode partiel pour le préchauffage.
- **Graphes de travail.** D3D12 seulement : un seul objet d'état créé d'un coup. Rien côté Vulkan ni Metal (lu : aucune création de ce type dans ces deux RHI).
- **Pour le design.** Les trois familles (calcul, ray tracing, graphes) créent leurs pipelines sans passer par le précache de la section 4.4 de la même façon que le graphique ; leur préchauffage est partiel (voir 17.1 pour la spécialisation).

### 17.5 La compilation en jeu dans un build cuit pour le bureau

Lue et établie : le gestionnaire de compilation refuse de fonctionner quand le programme exige des données cuites (assertions à l'entrée des fonctions qui lancent ou finissent une compilation), et le code qui prépare les tâches de compilation de matériaux est réservé à l'éditeur. La compilation à la demande par un service distant n'est compilée que pour un programme qui n'est ni l'éditeur ni livré en configuration finale. **Un build cuit de bureau en configuration finale n'a donc ni compilateur ni service de compilation à la demande** ; un build de développement cuit peut avoir le second, qui ne s'active que par un argument de lancement. Le manque annoncé par la section 15 est comblé.

### 17.6 Les archives de shaders hors Metal

L'archive native n'est employée que sur Metal (condition en dur sur la plateforme). Sur les autres plateformes, le moteur cherche dans l'ordre : l'archive native (Metal), puis l'archive du système de fichiers à conteneurs (le format de livraison usuel), puis, seulement pour des builds en fichiers libres, une archive par fichier propre à la plateforme et au format de shader, dont un commentaire du source dit qu'elle n'est plus une option de distribution. Le format détaillé de l'archive (découpage des groupes, compression) hors Metal reste lu en survol.

### 17.7 La disposition des buffers uniformes, octet par octet

Règles lues dans les déclarations de types de paramètres :

- scalaires (booléen, entier, flottant) : alignement 4 octets ; vecteurs à 2 composantes : 8 ; vecteurs à 3 ou 4 composantes, couleurs, rectangles entiers, quaternions et matrices : 16 ;
- une structure imbriquée est alignée sur 16 octets ;
- **un tableau impose 16 octets par élément** : un élément dont la taille n'est pas un multiple de 16 est refusé à la compilation du moteur (assertion statique). Pour un tableau de scalaires, le moteur fournit un tableau « empaqueté » : quatre scalaires par vecteur à quatre composantes, avec un calcul d'index (index / 4 pour le vecteur, reste pour la composante) répété dans le shader ;
- les ressources (textures, tampons, échantillonneurs) ne sont pas dans le buffer constant : elles sont dans une table à part, avec un alignement de 8 octets (taille d'un pointeur) et des structures de taille fixe vérifiées par assertion pour ne pas dépendre de la plateforme ;
- le booléen n'est pas admis comme type de paramètre (message d'erreur explicite pour le programmeur) : on emploie un entier non signé.

Ce que la lecture n'a pas établi : la sortie textuelle exacte de la déclaration générée pour les structures imbriquées en tableau `[à vérifier]`.
