# Spec — Thread de rendu et render graph (RDG)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-12-05 (DEC-290) |
| **Modules UE parcourus** | RenderCore, RHICore (allocateur transitoire), RHI (drapeaux de plateforme, transitions, soumission), D3D12RHI, VulkanRHI, MetalRHI (allocateur transitoire, transitions, indicateurs), Renderer (point d'entrée de rendu de scène, trois passes de post-traitement) |
| **Design associé** | `docs/specs/P3/012-render-graph/spec-technique/render-graph.md` |

## 1. Périmètre

Cette spec couvre deux mécanismes de RenderCore : (a) le thread de rendu et sa file de commandes, par lesquels le thread de jeu confie du travail au rendu ; (b) le render graph (RDG), qui décrit une frame de rendu comme un ensemble de passes déclarant leurs ressources, puis la compile et l'exécute.

Hors périmètre, couvert ailleurs : la RHI elle-même et la soumission au thread RHI (`rhi`) ; les shaders et pipelines (`shaders-et-pipelines`) ; le contenu des passes du renderer (`renderer-*`) ; la synchronisation de fin de frame vue du thread de jeu (`core-boucle-de-frame`). Quelques passes de post-traitement du renderer (réduction de résolution, combinaison de tables de couleurs, adaptation d'exposition) ont été lues comme exemples d'usage ; leur contenu graphique relève de `renderer-*`.

## 2. Rôle du système

1. Recevoir du thread de jeu des unités de travail à exécuter sur le thread de rendu, dans l'ordre d'émission.
2. Permettre à chaque système de rendu de déclarer, pour une frame, des passes (raster, calcul, copie) avec les ressources qu'elles lisent et écrivent.
3. Créer les ressources transitoires du graphe et les relier aux ressources persistantes (importées ou exportées).
4. Éliminer les passes dont aucun résultat n'est consommé hors du graphe.
5. Calculer les durées de vie des ressources et placer en mémoire celles qui ne coexistent pas, au même endroit.
6. Insérer automatiquement les transitions d'état (barrières) entre passes, y compris entre files graphique et calcul asynchrone.
7. Fusionner des passes de rendu contiguës sur les GPU à tuiles.
8. Enregistrer les listes de commandes en parallèle, puis les soumettre dans l'ordre.
9. Téléverser des données CPU vers des tampons avant la première passe.
10. Fournir validation, événements nommés et statistiques pour les outils de profilage.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| RDG (Render Dependency Graph) | graphe de frame déclaratif | reconstruit à chaque frame |
| Thread de rendu | thread consommateur de commandes de rendu | distinct du thread de jeu et du thread RHI |
| Passe | unité de travail GPU avec ses déclarations de ressources | trois natures : raster, calcul, copie |
| Passe de calcul asynchrone | passe exécutée sur la file de calcul parallèle | exige des points de synchronisation |
| Ressource externe | ressource persistante importée dans le graphe | durée de vie gérée hors graphe |
| Extraction | export d'une ressource du graphe à la fin de l'exécution | prolonge sa vie |
| Pool de cibles de rendu | cache de textures réutilisables entre frames et entre ressources | recherche par description |
| Allocateur transitoire | allocateur de mémoire à recouvrement dans des tas placés | disponible selon le back-end graphique |
| Aliasing | deux ressources de durées de vie disjointes partagent la mémoire | |
| Fusion de passes de rendu | plusieurs passes raster dans une seule passe de rendu matérielle | utile sur GPU à tuiles |
| Mode immédiat | exécution de chaque passe dès son ajout | débogage |
| Passe de dispatch | passe dont l'auteur lance lui-même les tâches d'enregistrement | |
| Breadcrumbs | traces hiérarchiques d'événements GPU/CPU | remplacent l'ancien profileur GPU, supprimé en 5.8 |

## 4. Flux de bout en bout

### 4.1 Envoi de travail du thread de jeu vers le thread de rendu

1. Le thread de jeu émet une commande : une fermeture portant son étiquette (nom pour les profils), recevant en argument la liste de commandes immédiate de la RHI. Si l'appelant est déjà le thread de rendu, ou si le rendu n'est pas threadé, la fermeture s'exécute en place.
2. Sinon, dans le mode par défaut, la commande est ajoutée à une liste chaînée de commandes d'un « tuyau » de commandes, sous un verrou. La commande est stockée dans une arène linéaire par page ; elle capture aussi le contexte hérité (traçage) de l'appelant.
3. Si la liste était vide avant l'ajout, une tâche unique est lancée sur le thread de rendu via le TaskGraph : elle prend le contenu de la liste sous le verrou, puis rejoue toutes les commandes dans l'ordre. Les commandes suivantes, tant que la tâche n'a pas pris la liste, s'accumulent sans lancer de nouvelle tâche. Une tâche est donc lancée par rafale, non par commande.
4. Un mode alternatif lance une tâche TaskGraph par commande. Un mode intermédiaire n'active que le tuyau principal.
5. D'autres tuyaux nommés, indépendants, existent pour des sous-systèmes ; ils enregistrent leurs commandes de leur côté et les rejouent sur un chemin asynchrone distinct. Le tuyau principal et ces tuyaux sont synchronisés à des points explicites (arrêt d'enregistrement, vidage, barrière).
6. Du code multi-thread peut aussi enregistrer des commandes dans une liste de commandes locale au thread, sans verrou, puis la soumettre en bloc ; la liste s'insère ensuite dans le tuyau principal ou dans une liste parente.
7. Une barrière (fence) se pose par une commande qui déclenche un événement ; le thread de jeu attend l'événement. Une option regroupe de nombreuses barrières en une seule (utile aux destructions de ressources). La profondeur de barrière peut aller jusqu'au thread RHI ou à la présentation.
8. Un vidage complet (utilisé surtout aux changements de configuration et à l'arrêt) arrête l'enregistrement des tuyaux, pousse un vidage des ressources RHI en attente, puis attend une barrière.
9. Les tuyaux nommés additionnels reçoivent des commandes qui prennent une liste de commandes RHI ordinaire, non la liste immédiate : elles s'enregistrent sur un travailleur, dans leur propre liste, et ne passent pas par le thread de rendu pour l'enregistrement. Un tuyau qui rejoue déjà une commande exécute directement les commandes qu'une commande émet vers lui-même.
10. La granularité réelle observée côté renderer est grossière : le gestionnaire de rendu de scène émet une seule commande de rendu par scène (ou par vue de scène) ; la construction complète du graphe et son exécution ont lieu à l'intérieur de cette commande, sur le thread de rendu. Le coût par commande décrit plus haut ne s'applique donc qu'à quelques commandes par frame pour le rendu de scène, plus à toutes les commandes de petites mises à jour de ressources émises par le thread de jeu.

### 4.2 Une frame de rendu dans le graphe

1. Sur le thread de rendu, un constructeur de graphe est créé sur la pile (un seul à la fois), avec des drapeaux autorisant ou non le parallélisme de mise en place, de compilation et d'exécution. Il crée une passe sentinelle d'ouverture.
2. Les systèmes de rendu appellent le constructeur : création de textures/tampons/vues/tampons uniformes, import de ressources externes, ajout de passes. Chaque ajout de passe enregistre son nom, sa structure de paramètres, ses drapeaux et sa fermeture d'exécution. La fermeture n'est pas appelée à ce stade (hors mode immédiat).
3. À l'ajout, la passe est « mise en place » : le graphe lit sa structure de paramètres et déduit, pour chaque texture et tampon déclaré, l'accès (lecture shader, écriture non ordonnée, cible de rendu, profondeur, copie, accès déclaré à la main), la sous-ressource touchée (mip, tranche, plan), et compte les références. La structure de paramètres est la même que celle qui sert à lier les ressources au shader : la déclaration n'est écrite qu'une fois, un descripteur de disposition généré à la déclaration de la structure énumère ses membres graphe (textures, vues de lecture, vues d'écriture, tampons, accès sans liaison, tampons uniformes du graphe, emplacements de cibles de rendu). La nature de la passe (raster, calcul, calcul asynchrone, copie) détermine les états d'accès attribués à chaque vue de lecture ou d'écriture. Cette mise en place peut être différée vers une tâche en arrière-plan (file de mise en place) : le thread de rendu enfile la passe, une tâche la traite et en déduit en même temps les dépendances entre producteurs et consommateurs, la marque « produit » des ressources et les racines d'élimination.
4. L'appel d'exécution ajoute une passe sentinelle de fermeture, puis, dans l'ordre : attend les tâches de mise en place et vide la file de mise en place ; prépare les tableaux (réservations selon le nombre de ressources) ; lance en tâches la finalisation des tailles de tampons, le téléversement des tampons et le marquage « transitoire » des ressources ; compile (dépendances et élimination, fusion de passes, fences de calcul asynchrone) ; lance en tâches le calcul des états fusionnés puis des transitions ; collecte les allocations et libérations par passe (la première passe qui référence une ressource l'alloue ; la dernière, lorsque le compteur de références tombe à zéro, la libère) ; alloue les ressources poolées en tâches et les ressources transitoires sur le thread de rendu ; finalise les transitions d'entrée et de sortie de chaque ressource ; crée vues et tampons uniformes (un tampon uniforme du graphe n'est créé qu'après les vues de ses ressources) ; attend les allocations poolées ; puis exécute les passes. Un tampon uniforme du graphe est recréé à chaque frame : il est du type « une seule frame » et ne persiste pas.
5. Pendant l'exécution, les passes d'une même file sont parcourues dans l'ordre d'ajout. Chaque passe émet sa prologue (début de barrières préparées, début de passe de rendu), appelle sa fermeture, puis son épilogue (fin de passe de rendu, début de barrières fractionnées).
6. À la fin : les ressources extraites sont remises aux appelants, les rappels de fin d'exécution sont appelés, les statistiques sont publiées. La destruction du graphe (arène, objets) peut être confiée à une tâche asynchrone chaînée aux précédentes.

### 4.3 Chemin « rien ne change »

Le graphe est jeté et reconstruit en totalité à chaque frame : le constructeur est créé dans la commande de rendu de scène, rempli par le code du renderer, exécuté puis détruit ; aucune structure compilée, ni passe, ni état de barrière, ne survit d'une frame à l'autre. Cette absence de réutilisation est confirmée par la lecture du constructeur (aucune interface de mémorisation, de rejeu ni de comparaison avec un graphe antérieur) et par celle du point d'entrée du renderer (un nouveau constructeur à chaque rendu de scène). Seuls survivent : les pools de ressources (§ 7), les ressources externes détenues par les états de vue (historiques temporels, tampons d'exposition marqués multi-frame, tables de couleurs) et leurs retours de lecture GPU.

Quand « rien ne change », l'économie se fait au niveau de chaque passe et à la main, côté appelant. Exemple lu : la passe de combinaison des tables de couleurs compare les paramètres courants à ceux mis en cache dans l'état de la vue ; si rien n'a changé et si la texture persistante existe, elle rend la texture existante sans ajouter aucune passe. Il n'existe pas de mécanisme générique : chaque système de rendu doit réimplémenter son cache d'« inchangé ». Quand rien n'est mis en cache, tout (déclaration, mise en place, compilation, enregistrement et exécution GPU) est refait.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | commandes de rendu (fermetures) | thread de jeu et autres threads | par frame, de dizaines à milliers | liste chaînée + verrou |
| entrée | passes (nom, paramètres, drapeaux, fermeture) | systèmes de rendu | par frame, centaines | immutables après ajout |
| entrée | ressources créées (description + nom) | systèmes de rendu | par frame | nom obligatoire |
| entrée | ressources externes importées | caches de rendu, tampons persistants | par frame | dédoublonnées par ressource RHI |
| entrée | données à téléverser dans un tampon | systèmes de rendu | par frame | un seul téléversement par tampon et par graphe |
| entrée | tâches de mise en place | systèmes de rendu | par frame | attente avant compilation ou avant exécution |
| sortie | ressources extraites | appelants | par frame | remplies en fin d'exécution |
| sortie | statistiques et traces | outils de profilage | par frame | compteurs, canaux de trace |
| sortie | listes de commandes RHI | RHI / thread RHI | par frame | une par lot parallèle, soumises dans l'ordre |
| entrée | accès déclaré à la main, mode d'accès externe | auteurs de passes | selon besoin | voir § 9 |

Contrat attendu par les autres systèmes : une passe peut lire ou écrire une ressource sans insérer de barrière elle-même ; la ressource est valide pendant toute passe qui la déclare ; les paramètres d'une passe ne sont pas modifiés après l'ajout.

## 6. Modèle d'exécution

**Threads.** Le thread de jeu produit des commandes ; le thread de rendu les consomme et construit le graphe ; des travailleurs du TaskGraph exécutent la mise en place, la compilation partielle, l'allocation, la création de barrières et l'enregistrement parallèle ; le thread RHI reçoit les listes soumises (traité dans `rhi`). Par défaut, le thread de rendu ne sonde pas le TaskGraph : il dort jusqu'à un réveil explicite. Le réglage déclare bien une période de 1 ms, mais le rappel qui l'applique ne s'exécute qu'à un changement de valeur ; au démarrage, l'état effectif est « sondage coupé » (lu ; aucune configuration du moteur ne le modifie). Voir RDG-F10.

**Propriété des données.** Le graphe et toutes ses dépendances appartiennent au thread de rendu au moment de la construction ; la mise en place et l'enregistrement le lisent en parallèle, selon des règles de propriété strictes (une passe appartient à une tâche à la fois). Une classe de verrous protège les pools globaux (cibles de rendu, tampons) pendant l'allocation.

**Ordre d'une frame.** Un seul graphe actif à la fois, vérifié en débogage. Les passes forment un ordre total, celui de l'ajout. L'implémentation lue exécute les passes dans cet ordre, par file : elle élimine, regroupe, fractionne les barrières, mais ne réordonne pas. La documentation d'en-tête du système affirme pourtant que l'ordre d'exécution « n'est pas garanti » et que l'ordonnanceur pourrait privilégier la pression mémoire ou la concurrence GPU : c'est une intention non réalisée dans la version lue. Le calcul asynchrone reçoit un ordre par file, avec des synchronisations entre files calculées. L'auteur qui veut davantage de recouvrement déplace lui-même ses ajouts de passes ou pose une dépendance explicite entre deux passes.

**Parallélisme.** Trois niveaux, chacun activable par drapeau du constructeur et par réglage global : mise en place des passes (file de mise en place traitée par une tâche de priorité haute, tant que la file se remplit), compilation (calcul des états fusionnés et des barrières, allocations poolées, création des vues, tâches lancées si plus de 32 textures ou tampons) et exécution.

Le mode d'exécution d'une passe se déduit du type de liste de commandes que sa fermeture demande : la liste immédiate impose l'exécution sur le thread de rendu ; une liste ordinaire autorise l'exécution dans une tâche attendue à la fin du graphe ; un marqueur « asynchrone » en tête des arguments autorise une tâche non attendue, que l'appelant devra attendre ou chaîner lui-même. La taille de la fermeture est bornée à 1 Ko par une vérification statique.

Le découpage en lots se fait pendant la compilation, en tâche : on parcourt les passes non éliminées, on ouvre une liste de candidats, et on la ferme (a) sur une passe « thread de rendu seulement », (b) sur une passe de dispatch, (c) sur une passe qui demande un envoi au thread RHI, (d) quand la charge cumulée atteint 32 unités (une passe vaut 1 par défaut, ajustable par l'auteur), (e) quand le mode attendu/asynchrone change et que la charge dépasse 2. Un lot est retenu s'il compte au moins une passe. Les lots ne peuvent commencer ou finir au milieu d'une région de passes fusionnées : les bornes sont reculées ou avancées pour tomber hors de la région. Chaque lot reçoit sa propre liste de commandes, et une tâche d'enregistrement qui exécute prologue, fermeture et épilogue de ses passes ; les scopes de profil actifs sont poussés au début de chaque tâche et dépilés à la fin. Une tâche de lancement préalable absorbe le coût de réveil des threads. Les lots asynchrones sont chaînés derrière les lots asynchrones du graphe précédent. L'exécution parallèle n'existe que si le thread de rendu est effectivement séparé, si la RHI sait créer des shaders depuis plusieurs threads et si aucun mode de débogage incompatible n'est actif.

Les passes de dispatch donnent à l'auteur la main sur le découpage : il crée lui-même autant de listes de commandes qu'il veut, lance ses tâches, et le graphe attend leurs conditions préalables. Si la passe est raster et que la RHI sait enregistrer en parallèle dans une même passe de rendu (cas du back-end Metal par défaut sur Mac), les listes deviennent des sous-listes d'une passe de rendu parallèle, insérées dans une liste parente qui porte le prologue et l'épilogue.

**Soumission.** Le thread de rendu parcourt les passes ; pour chaque lot parallèle, il attend l'achèvement de l'enregistrement de sa liste (une promesse par lot), l'ajoute à une file de soumission, puis soumet l'ensemble en ordre dès qu'une passe sérielle doit s'exécuter sur le thread de rendu ou à la fin du graphe. Une passe sérielle ou un lot qui demande un envoi immédiat vide d'abord la file de soumission puis déclenche l'envoi vers le thread RHI. Au démarrage, un frein croisé de calcul asynchrone vers graphique protège les ressources laissées en accès « toutes files » par le graphe précédent, sauf si l'appelant déclare l'avoir inutile.

## 7. Mémoire

**Arène de graphe.** Tout ce que le graphe crée (passes, ressources, vues, tampons uniformes, structures de paramètres, tableaux internes) vient d'une arène linéaire de pages larges, libérée d'un coup à la destruction du graphe. Les objets qui ont un destructeur sont suivis dans une liste et détruits en ordre inverse. Les tableaux internes utilisent un allocateur qui prend dans l'arène : leur croissance recopie les éléments et abandonne l'ancienne zone dans l'arène sans la libérer avant la fin du graphe. Plusieurs arènes (racine, tâches, transitions) coexistent pour que des tâches parallèles n'y accèdent pas simultanément. La consommation maximale d'arène est publiée en statistique. Chaque passe garde, pour chaque texture qu'elle touche, deux tableaux d'états de sous-ressources de la taille du nombre de sous-ressources de la texture (mips × tranches × plans), et chaque état est lui-même alloué dans l'arène : le coût mémoire et de parcours d'une passe croît avec le nombre de sous-ressources des textures qu'elle référence, y compris quand elle n'en touche qu'une. Les poignées sont des indices 32 bits ; la description de transition empaquette la poignée de ressource sur 16 bits, ce qui borne implicitement le nombre de ressources par graphe à environ 65 000 `[déduit de la structure, non éprouvé]`.

**Fermetures et paramètres.** Chaque passe stocke sa fermeture d'exécution dans l'arène du graphe, la passe est détruite par le registre de passes à la destruction du graphe (destructeur virtuel, donc captures détruites), alors que textures, tampons et vues ne sont jamais détruits individuellement ; la capture est bornée à 1 Ko. Les structures de paramètres sont allouées par le graphe, restent valides jusqu'à sa destruction, sont partagées entre passes si elles ne sont pas modifiées, et ne doivent pas être modifiées après l'ajout. Les objets que la fermeture doit utiliser après la construction doivent être alloués dans l'arène du graphe : un pointeur vers une variable locale de la fonction d'assemblage serait pendant à l'exécution. Les tâches asynchrones non attendues prolongent la vie de l'arène jusqu'à leur fin.

**Ressources transitoires et poolées.** Trois origines :
- ressources externes : appartiennent à l'appelant ;
- poolées : objets réutilisés d'une frame à l'autre via le pool de cibles de rendu (textures) ou le pool de tampons ;
- transitoires : placées par l'allocateur transitoire dans de gros tas de mémoire GPU, avec recouvrement.

Une ressource est transitoire par défaut quand l'allocateur existe et que la ressource n'est ni partagée entre processus, ni refusée explicitement, ni extraite (le comportement des ressources extraites dépend d'un indice posé par l'appelant, par défaut elles restent transitoires sauf refus) ; les tampons d'arguments indirects sont exclus par défaut ; les tampons doivent permettre l'accès non ordonné ; les tampons dont le contenu est téléversé ne sont pas transitoires.

**Pool de cibles de rendu.** Recherche linéaire dans la liste des cibles du pool, filtrée par un hachage de la description ; verrou global pendant l'allocation. Une cible non utilisée plus de deux frames est candidate à la libération si le pool dépasse un budget minimal configurable ; plus de dix frames sans usage la rend libérable immédiatement dans un autre chemin. La libération choisit la plus ancienne.

**Pool de tampons.** Même principe ; un tampon libre est libéré après 30 frames sans demande. Les tailles sont arrondies (page ou puissance de deux) pour augmenter les réutilisations.

**Réutilisation dans le graphe sans allocateur transitoire.** Le pool peut rendre le même objet à deux ressources du graphe dont les durées de vie ne se recouvrent pas : lors de la recherche, un objet libre n'est candidat que si les intervalles de passes (par file, avec la région fork–join du calcul asynchrone) de son occupant précédent ne recoupent pas ceux du nouveau venu ; la recherche est par hachage de la description exacte. Une chaîne « propriétaire précédent » sert ensuite à raccorder les états de barrière : l'état de sortie du premier propriétaire devient l'état d'entrée du suivant, et la dernière transition du premier est supprimée. L'effet est un aliasing au niveau de l'objet entier (même description exacte, même taille), non au niveau de la mémoire : deux ressources de tailles ou de formats différents ne partagent rien.

**Allocateur transitoire : comment le recouvrement est décidé.** La décision est commune à Direct3D 12 et Vulkan : elle vit dans le noyau RHICore ; les deux back-ends ne fournissent que la taille et l'alignement d'une ressource, la création d'une ressource placée à un décalage donné dans un tas, et la politique de tas (Vulkan mélange tampons et textures dans un tas, alignement d'au moins 256 octets ou la granularité tampon/image ; Direct3D 12 ne mélange que sur les matériels de palier 2 et sépare sinon tampons, textures ordinaires et cibles/profondeur). Le noyau gère des tas d'au moins 128 Mo par défaut, qui grandissent selon la première allocation arrondie à la puissance de deux, mis en cache (jusqu'à 64 tampons et 64 textures placées par tas, recyclées par hachage de description et décalage), avec libération d'un tas après 16 cycles sans usage. Un tas tient une liste triée de plages libres, chacune étiquetée par le dernier occupant et par ses « fences » (indices de passes de libération). Pour allouer, on parcourt la liste en premier ajustement : on cherche une suite contiguë de plages dont le total couvre la taille alignée et dont chaque occupant précédent a des fences qui ne « contiennent » pas ceux du nouveau venu. Les fences d'une ressource sont l'indice de première passe (acquisition) et de dernière passe (libération) par file ; pour le calcul asynchrone s'y ajoute l'intervalle de passes graphiques entre la bifurcation et la jonction. Deux ressources sont compatibles si leurs intervalles ne se recoupent pas sur la file graphique et si, sur le calcul asynchrone, leur intervalle fork–join n'englobe pas l'autre. L'acquisition d'une ressource recouverte reçoit une liste de recouvrements (ressources précédentes) et un indice de passe d'acquisition (le max des libérations des anciens occupants) : le graphe y place une barrière d'« aliasing » avant la première passe. En Direct3D 12 la barrière d'acquisition est une barrière d'aliasing générique (la liste des recouvrements n'est pas utilisée, selon la lecture), et la libération émet une instruction de rejet de contenu quand l'état le permet. Dans le noyau, la liste des recouvrements n'est suivie que sous validation RHI. En fin de graphe, la ressource passe à un état « abandonnée » (contenu non défini). Les ressources créées à l'emplacement sont recyclées au graphe suivant si leur hachage correspond, ce qui évite de recréer l'objet GPU.

**Disponibilité par plateforme.** Lu, non seulement recherché : le back-end Metal de la version lue n'implémente pas la création d'un allocateur transitoire (la valeur par défaut de l'interface RHI renvoie « aucun »), n'implémente pas non plus de recouvrement de mémoire de ressources (seuls des tas Metal internes servent à sous-allouer des tampons et textures ordinaires) et, côté transitions, ignore la liste d'aliasing portée par la création d'une transition. Seuls Vulkan et Direct3D 12 (et la couche de validation) créent un allocateur. Nuance : le back-end Metal définit pourtant, sur sa classe de textures, un mécanisme qui rend une texture recouvrable par le pilote, et rien dans le code lu ne l'appelle. Le recouvrement est donc possible côté Apple ; c'est de l'app de référence qui ne l'exploite pas. Sur macOS/Metal, toutes les ressources du graphe passent donc par les pools, avec réutilisation d'objets entiers seulement. Cette lecture compte pour la machine de référence. Le calcul asynchrone a le même statut : voir § 9 (CL-4).

## 8. Invariants

- INV-1 : un seul graphe est actif à la fois dans un contexte de rendu.
- INV-2 : une passe n'accède qu'aux ressources déclarées dans ses paramètres (hors accès externe explicite) ; l'objet RHI d'une ressource créée dans le graphe n'est valide que pendant les passes qui la déclarent.
- INV-3 : les paramètres d'une passe sont immuables après l'ajout et peuvent être partagés par plusieurs passes.
- INV-4 : les passes s'exécutent dans l'ordre d'ajout par file.
- INV-5 : une ressource doit être produite par une passe avant d'être extraite ou lue (vérifié en validation).
- INV-6 : un tampon ne reçoit qu'un seul téléversement par graphe.
- INV-7 : les passes qui écrivent hors cibles de rendu empêchent la fusion avec leurs voisines.
- INV-8 : les ressources vivant sur la file de calcul asynchrone voient leur durée de vie étendue sur toute la région fork–join correspondante (les deux files tournent en parallèle).
- INV-9 : une ressource externe en mode d'accès externe ne peut être touchée que par lecture, dans un état déclaré, pour toutes les passes qui la suivent jusqu'au retour au mode interne.
- INV-10 : un nom est obligatoire pour toute ressource créée ou importée.
- INV-11 : la fermeture d'une passe ne capture qu'une quantité bornée de données (1 Ko) ; tout le reste vit dans l'arène du graphe.
- INV-12 : un tampon uniforme du graphe n'est créé qu'après les vues de toutes les ressources qu'il référence, et seules ses ressources non liées en écriture par la passe sont transitionnées en bloc.

## 9. Cas limites et pièges

- CL-1 **Déclarations à la main.** Le graphe déduit les accès de la structure de paramètres, mais l'auteur de passe doit encore : choisir la nature de la passe (raster / calcul / calcul asynchrone / copie) et donc les états d'accès ; déclarer les accès « sans liaison shader » (copie, lecture par commande, pilote indirect) par des paramètres d'accès spéciaux ; marquer les vues non ordonnées pour sauter les barrières entre écritures superposées ; marquer « ne jamais éliminer » toute passe dont l'effet échappe au graphe ; poser les indices de charge ; appeler les accès directs RHI uniquement dans un mode d'accès externe. Ces déclarations sont invérifiables par le compilateur et reposent sur la validation en débogage.
- CL-2 **Passe sans paramètres.** Autorisée comme pont d'adoption progressive : elle ne déclare rien, est forcée en « ne jamais éliminer » et ne peut pas être asynchrone. Elle ne peut rien toucher du graphe en sûreté.
- CL-3 **Élimination.** L'élimination part des « racines » : passes dont un résultat sort du graphe (ressource externe écrite, extraction) ou marquées « ne jamais éliminer ». Les passes dont aucun résultat n'est consommé disparaissent, avec leurs références. Une passe qui écrit une ressource externe n'est jamais éliminée, même inutile.
- CL-4 **Calcul asynchrone et fusion exclusifs ; calcul asynchrone absent sur Metal.** Le calcul asynchrone est désactivé quand la fusion de passes est active, car les barrières seraient déplacées en bordure du bloc fusionné ; il est aussi désactivé si le back-end ne le déclare pas efficace ou si la copie séparée profondeur/stencil n'est pas supportée. Si la plateforme ne le supporte pas, les passes asynchrones sont rétrogradées en calcul sur la file graphique en silence. Lecture du back-end Metal : l'indicateur d'efficacité du calcul asynchrone n'est jamais positionné (valeur par défaut : non), la fonction de transition Metal exige que les files source et destination soient les mêmes (simple vérification, absente des builds finaux), et les deux files « graphique » et « calcul asynchrone » aboutissent au même contexte de commandes. Le calcul asynchrone est donc inexistant sur Metal. En Direct3D 12 il est activé selon le fabricant (AMD, Intel avec extension, NVIDIA à partir d'une génération testée par une capacité de la carte) et peut être forcé ou interdit par paramètre de ligne de commande ; en Vulkan il l'est dès qu'une file de calcul dédiée existe.
- CL-5 **Fusion limitée aux GPU à tuiles.** Elle n'est active que pour les plateformes déclarées à tuiles dans leurs fichiers de description ; les descriptions lues déclarent à tuiles iOS, tvOS, Android et une configuration Vulkan, et la description macOS ne contient aucune déclaration à tuiles (valeur par défaut : non), bien que les GPU Apple soient à tuiles par architecture. Pour la machine de référence, la fusion est donc inactive, et l'architecte ne doit pas la supposer acquise ; l'optimisation propre aux GPU à tuiles (garder les attachements en mémoire de tuile, éviter les transitions internes) reste à concevoir.
- CL-6 **Barrières UAV.** Deux passes qui écrivent la même ressource non ordonnée sont séparées par une barrière, sauf si leurs vues portent le même marquage d'omission. Entre files, le calcul de dépendance suit un « dernier producteur » distinct pour ces cas ; c'est un code subtil.
- CL-7 **Ressource extraite transitoire.** Une extraction conserve la ressource après le graphe ; rester transitoire exige qu'elle soit ré-enregistrée et relâchée : une extraction conservée longtemps doit être explicitement non transitoire.
- CL-8 **Rappels de taille.** Un tampon peut avoir une taille inconnue à la création, fournie par rappel avant l'exécution de sa dernière passe : la mise en place doit alors être attendue avant la compilation.
- CL-9 **Téléversement de données.** Les données sont copiées par défaut au moment de l'enfilage ; une option permet de ne pas copier si l'appelant garantit leur durée de vie jusqu'à l'exécution.
- CL-10 **Mode immédiat.** Chaque passe est mise en place, compilée, allouée, bornée de barrières puis exécutée à l'ajout. Il désactive le parallélisme, le calcul asynchrone et la fusion. Il sert à retrouver la pile d'appel de l'assemblage dans un crash d'exécution.
- CL-11 **Plusieurs rendus parallèles.** Un lot parallèle ne peut contenir de passe d'avant-plan immédiate ; le lot est alors coupé, ce qui peut fragmenter la parallélisation autour de passes « jamais hors du thread de rendu ».
- CL-12 **Vidage des commandes.** Le vidage complet attend le thread de rendu ; un thread de jeu bloqué sur le rendu ne doit pas émettre de nouvelle commande (vérifié). L'attente d'une barrière a un délai maximal de 120 s avant échec, avec sondage à 1 ms.
- CL-13 **Détection d'accès non déclaré désactivée en parallèle.** En validation, chaque passe n'ouvre l'accès aux objets RHI qu'aux seules ressources de ses paramètres ; une lecture d'un objet RHI non déclaré échoue. Cette ouverture par passe n'est faite qu'en exécution sérielle : dès que l'exécution parallèle est active (c'est le cas par défaut), le drapeau d'accès est ouvert globalement pour toutes les ressources et la détection n'a plus lieu. La vérification la plus importante du système est donc éteinte dans la configuration par défaut.
- CL-14 **Ressources déclarées mais non utilisées.** Toute ressource listée dans les paramètres d'une passe étend sa durée de vie et crée une dépendance, qu'elle soit lue ou non par le shader. La documentation du système demande de ne pas en lister plus que nécessaire. Un utilitaire met à zéro, avant l'ajout, les ressources que le shader ne lie pas (avec liste d'exclusion pour celles utilisées hors liaison, comme les arguments indirects), et une validation vérifie que les paramètres du shader sont tous renseignés. Hors de cet utilitaire, l'auteur doit y penser.
- CL-15 **Sémantique des barrières sur Metal.** Le début d'une transition Metal ne fait rien ; sa fin appelle, pour chaque ressource, une opération de suivi sur l'encodeur courant (utile au suivi d'usage de Metal) et, dès qu'une ressource passe d'ou vers un accès d'écriture non ordonnée, insère, si un encodeur de calcul est actif, une barrière mémoire globale sur tous les tampons et textures. Les barrières fractionnées du graphe n'ont pas d'effet de recouvrement sur cette cible ; l'information d'état fine (par sous-ressource, par accès) calculée par le graphe est largement perdue à ce niveau. La vérification que les deux côtés d'une transition portent sur le même pipeline est absente des builds finaux.
- CL-16 **Racines d'élimination.** Une passe qui écrit une ressource externe est une racine, mais une passe dont la seule sortie est une ressource créée puis jamais lue ni extraite est éliminée sans avertissement : c'est un manque connu du code, non comblé. Une ressource lue sans jamais avoir été produite déclenche seulement un avertissement de validation.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Reconstruction complète du graphe | travail inutile | chaque frame, même scène immobile | nombre de passes, de ressources, de vues |
| Mise en place par passe (lecture des paramètres, états de sous-ressources) | travail + allocation arène | chaque passe, chaque frame | passes × paramètres × sous-ressources |
| Compilation : dépendances, élimination, fusion, fences async, fusion d'états, barrières | travail | chaque frame | passes × ressources |
| Allocations dans l'arène (passes, états, vues, tableaux internes qui croissent) | allocation | chaque frame ; croissance par recopie | idem |
| Destruction des objets du graphe | travail | fin de graphe, async par défaut | nombre d'objets avec destructeur |
| Verrou global sur le pool de cibles et le pool de tampons pendant l'allocation | verrou | à l'allocation, par frame | nombre de ressources poolées |
| Recherche linéaire dans le pool par hachage | indirection | par allocation poolée | taille du pool |
| Commande de rendu : verrou + closure typée effacée + capture de contexte | verrou + allocation | par commande émise du thread de jeu | commandes par frame |
| Sondage du thread de rendu (période déclarée de 1 ms) | thread | seulement si le réglage est modifié en cours d'exécution : au démarrage le sondage est coupé et le thread dort jusqu'au signal (voir `core-taches-threads`, TSK-F16) | — |
| Téléversements : verrouillage, copie, barrières groupées | I/O mémoire | par frame | volume téléversé |
| Création de transitions en parallèle puis soumission | travail | par frame | transitions |
| Événements et noms formatés | allocation de chaînes | par passe, selon le niveau d'événements (copie des chaînes en développement) | passes |
| Statistiques et validation | travail | en développement | passes × ressources |
| Deux tableaux d'états de sous-ressources par passe et par texture touchée, états alloués un à un | allocation + travail | chaque passe, chaque frame | passes × sous-ressources des textures référencées |
| Création d'un tampon uniforme par frame et par tampon du graphe (copie de la structure, création RHI) | allocation + RHI | chaque frame | nombre de tampons uniformes du graphe |
| Mise à zéro des ressources non liées avant l'ajout d'une passe (utilitaire) | travail | chaque passe qui l'utilise | membres graphe de la structure |
| Barrière mémoire globale de calcul à chaque transition touchant une écriture non ordonnée (Metal) | travail GPU | chaque transition concernée | nombre de transitions UAV |
| Formatage des noms de passes dans un tampon de 256 caractères copié dans une chaîne (développement) | allocation de chaînes | chaque passe nommée avec arguments | passes |
| Requêtes d'horodatage GPU pour les budgets de résolution dynamique, relues avec retard | I/O GPU | par frame, si un budget est actif | scopes de budget |
| Verrou sur le pool de cibles pour chaque allocation de texture poolée (en tâche) | verrou | par frame | nombre de textures poolées |

Constats de lecture, non mesurés.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| RDG-F1 | Graphe jeté et reconstruit à chaque frame | pas de cache de graphe compilé ; toutes les phases refont leur travail | coût CPU de mise en place et de compilation constant, indépendant des changements | D16 | haute |
| RDG-F2 | Allocations dynamiques massives dans la phase de construction | arène linéaire mais conteneurs qui croissent par recopie ; objets avec destructeur suivis dans une liste ; fermetures et paramètres alloués par passe | pression mémoire et bande passante CPU chaque frame ; le « zéro allocation » n'est pas atteint | D4 | moyenne |
| RDG-F3 | Verrous globaux sur les pools et sur le tuyau de commandes | mutex à l'allocation de cibles et de tampons poolés ; mutex par enfilage de commande | contention possible entre tâches parallèles et thread de jeu | D2 / hors liste | moyenne |
| RDG-F4 | Recherche linéaire dans le pool | parcours de toutes les cibles filtrées par hachage | coût proportionnel à la taille du pool | hors liste | basse |
| RDG-F5 | Aliasing mémoire absent sur Metal | le back-end Metal ne crée pas d'allocateur transitoire et ignore la liste d'aliasing d'une transition (confirmé par lecture) ; un mécanisme de recouvrement de texture existe côté Metal mais n'est appelé nulle part : la limite vient du moteur étudié, non de la plateforme ; l'allocateur commun existe pour Vulkan et D3D12 | sur la machine de référence, pas de recouvrement de mémoire entre ressources transitoires, au-delà de la réutilisation d'objets de même description exacte | D8 | haute |
| RDG-F6 | Fusion de passes de rendu limitée aux plateformes à tuiles, exclusive du calcul asynchrone | condition de plateforme ; exclusion mutuelle | pas d'optimisation de bandes passantes de tuiles sur desktop ; arbitrage binaire entre deux fonctions | D8 | moyenne |
| RDG-F7 | Déclarations à la main nombreuses | nature de passe, accès sans liaison, omission de barrières UAV, « ne jamais éliminer », mode d'accès externe, indices de charge | erreurs possibles ; certaines détectées seulement en validation de développement | D8 | haute |
| RDG-F8 | Passes sans paramètres, pont d'adoption | forcées en non éliminables, hors graphe pour le suivi | faille dans l'automatisation ; ressources non suivies | D8 | moyenne |
| RDG-F9 | Chemin de commande hétérogène | trois modes (tâche par commande, tuyau principal, tuyaux multiples) ; listes locales | complexité, ordre entre tuyaux à synchroniser explicitement | hors liste | moyenne |
| RDG-F10 | Sondage périodique du thread de rendu : valeur déclarée (1 ms) différente de l'état effectif | le réglage déclare un sondage à 1 ms, mais le rappel qui l'applique n'est exécuté qu'à un changement : au démarrage le thread de rendu dort jusqu'à un réveil explicite ; le sondage ne s'active que si le réglage est modifié | piège de diagnostic : le comportement dépend de l'historique du réglage, pas de sa valeur lue ; une fois activé, réveils périodiques même sans travail `[à vérifier : un chemin de démarrage hors du source lu qui appliquerait le réglage]` | D16 | basse |
| RDG-F11 | Plusieurs réglages globaux comportementaux | une vingtaine de variables globales changent le comportement du graphe | espace de configuration, bogues propres à certaines combinaisons | hors liste | basse |
| RDG-F12 | Ordre des passes figé à l'ajout | le graphe ne réordonne pas | l'auteur doit ordonner à la main pour maximiser le recouvrement asynchrone ; une dépendance utilisateur sert de rustine | D8 | moyenne |
| RDG-F13 | Détection d'accès non déclaré éteinte en exécution parallèle | l'ouverture d'accès par passe n'est faite qu'en exécution sérielle ; en parallèle (défaut) l'accès est ouvert globalement | l'erreur la plus fréquente d'auteur de passe (ressource utilisée mais non déclarée) n'est plus détectée dans la configuration par défaut, avec risque de barrière manquante silencieuse | D8 | haute |
| RDG-F14 | Calcul asynchrone inexistant sur Metal, barrières Metal grossières | indicateur d'efficacité jamais positionné ; transitions Metal à début vide, fin = suivi + barrière globale sur toute écriture non ordonnée | l'ordonnancement asynchrone et les barrières fractionnées du graphe sont sans effet sur la cible de référence ; le travail de calcul de ces états est payé sans bénéfice | D8 | haute |
| RDG-F15 | Cache « inchangé » réimplémenté à la main par chaque système | aucun mécanisme générique ; chaque passe compare ses paramètres à une copie mise en cache et omet ses ajouts | oubli d'un cache = travail complet répété chaque frame ; risque d'incohérence entre cache et graphe | D16 | haute |
| RDG-F16 | États de sous-ressources par passe proportionnels aux sous-ressources de la texture | chaque passe alloue deux tableaux de la taille mips × tranches × plans pour chaque texture touchée | coût mémoire et temps par passe pour les textures à nombreux mips ou tranches, même si la passe n'en touche qu'une | D4 | moyenne |
| RDG-F17 | Ressources déclarées inutilement allongent vies et dépendances | tout membre graphe d'une structure de paramètres compte, utilisé ou non ; correction par un utilitaire facultatif | pression mémoire accrue, recouvrement asynchrone réduit, éliminations manquées | D8 | moyenne |
| RDG-F18 | Garde-fous d'écriture contournés par les passes sans paramètres et par les accès externes | ces chemins échappent au suivi et à la validation d'accès | état de ressource faux possible sans détection | D8 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Mode immédiat comme second modèle d'exécution : double le code (mise en place, compilation, exécution) pour un besoin de débogage.
- Variables globales de comportement pour activer ou désactiver des phases du compilateur (élimination, fusion, aliasing, parallélisme) : utiles à la mise au point, mais fragiles en production.
- Seuils figés (32 ressources avant la compilation parallèle, 32 unités de charge par lot, 30 frames pour les tampons, deux ou dix frames pour les cibles) sans adaptation à la charge : raison historique d'ajustement empirique.
- Passes sans paramètres hors suivi : héritage de la migration progressive du renderer.
- Fermetures qui doivent respecter des règles de durée de vie à la main (objets alloués dans l'arène du graphe) : erreur silencieuse possible.
- Deux pools distincts (cibles de rendu et tampons) avec des politiques de libération différentes.
- Exclusion mutuelle fusion/calcul asynchrone : décision de contournement des barrières déplacées.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Déclaration par structure de paramètres : l'accès déclaré une seule fois suffit à dériver barrières, durées de vie, éliminations et dépendances entre files.
- Passes en deux temps : déclaration (graphe construit), puis exécution différée ; l'ordre d'exécution ne dépend pas de l'ordre de construction des fermetures.
- Élimination des passes inutiles à partir de racines explicites.
- Barrières fractionnées (début à l'épilogue du dernier producteur, fin au prologue du premier consommateur) pour laisser le GPU recouvrir.
- Durées de vie issues du comptage de références de passes, avec extension pour le calcul asynchrone.
- Intervalles de fences par file pour décider du recouvrement mémoire, compatibles avec le calcul asynchrone.
- Statistiques détaillées (passes, éliminations, fusions, transitions, aliasings, mémoire maximale de l'arène) publiées chaque frame.
- Validation riche en développement avec messages qui expliquent comment corriger.
- Portes de débogage : exécution immédiate, extension de durées de vie, désactivation ciblée de l'aliasing, remplissage des sorties avec une valeur reconnaissable, journal des transitions, filtre par graphe, passe ou ressource.
- Parallélisme d'enregistrement par lots avec reprise de l'ordre à la soumission.
- Passes de dispatch pour laisser à l'auteur la maîtrise des tâches d'enregistrement.
- Téléversement groupé avec barrières regroupées.

## 14. Exigences et questions pour le design

**Exigences.**

- EX-1 : toute passe déclare ses ressources et sa nature en un seul endroit, et le graphe en déduit seul barrières, durées de vie et dépendances (D8).
- EX-2 : un graphe compilé, ou ses parties, doit pouvoir être réutilisé quand rien n'a changé ; une scène immobile ne doit coûter presque rien en CPU (D16).
- EX-3 : zéro allocation de tas par frame dans la construction du graphe, vérifié par test (D4).
- EX-4 : l'aliasing mémoire des ressources transitoires doit fonctionner sur Metal (machine de référence) ; la réutilisation d'objets entiers ne suffit pas (D8).
- EX-5 : le calcul asynchrone doit être spécifié avec ses points de synchronisation et ses extensions de durées de vie.
- EX-6 : la validation des déclarations manquantes doit être systématique en développement (accès sans déclaration, ressource lue avant production, fuites de ressources).
- EX-7 : l'envoi de commandes du thread de jeu au thread de rendu doit rester ordonné et à coût par commande faible, sans verrou global à l'enfilage (D2, D3).
- EX-8 : événements nommés hiérarchiques et statistiques par frame disponibles sans coût notable quand aucun outil n'écoute.
- EX-9 : les surfaces de pilotage (§ 16) doivent couvrir réglages, lectures d'état et captures sans interface.
- EX-10 : la validation, les dumps de ressources et le journal des transitions doivent être contrôlables à l'exécution sans recompilation.
- EX-11 : la détection d'accès non déclaré doit rester active quand l'enregistrement est parallèle (D8).
- EX-12 : le modèle de transitions doit refléter ce que Metal offre réellement (suivi d'usage, barrières de portée ciblée, pas de recouvrement de transition) ; le design ne doit pas payer le calcul d'états fins que le back-end ignore.
- EX-13 : aucune fonction du graphe ne doit dépendre du calcul asynchrone sur la cible de référence ; il reste une exigence conditionnelle aux back-ends qui le supportent.
- EX-14 : les ressources inutilisées par une passe ne doivent pas étendre les vies ni créer de dépendances, sans geste volontaire de l'auteur.
- EX-15 : un système de rendu doit disposer d'un moyen générique d'exprimer « mes entrées n'ont pas changé, ma sortie persistante reste valide » (D16).

**Questions.**

- Q-1 : quel est le grain de réutilisation d'un graphe d'une frame à l'autre (graphe entier, sous-graphes, lots de passes) ?
- Q-2 : comment décider qu'« une passe n'a pas changé » (paramètres, ressources, versions) sans refaire la mise en place ?
- Q-3 : le rendu threadé s'appuie-t-il sur une file de commandes séparée, ou le graphe suffit-il à découpler le jeu du rendu (D3) ?
- Q-4 : quelle stratégie d'aliasing sur Metal (tas placés) quand le back-end ne fournit pas d'allocateur transitoire ?
- Q-5 : comment traiter la fusion de passes sur les GPU à tuiles (Apple Silicon) si Metal est considéré comme tel ? La fusion et le calcul asynchrone sont-ils réellement exclusifs sur cette cible ?
- Q-6 : quelle part des déclarations « à la main » (§ 9, CL-1) peut-elle être rendue inutile ou vérifiée à la compilation ?
- Q-7 : les ressources externes et le mode d'accès externe sont-ils nécessaires dans un moteur sans code hérité ?
- Q-8 : l'ordre des passes est-il toujours celui de la déclaration, ou le graphe peut-il le réordonner pour recouvrir le calcul asynchrone ?
- Q-9 : quelle visibilité de profilage (événements, traces, captures) exposer, et à quel coût quand rien n'écoute ?
- Q-10 : quel placement de ressources sur les tas Metal permet un recouvrement sûr entre ressources de vies disjointes, et quelles garanties de synchronisation exige-t-il ?
- Q-11 : une même déclaration doit-elle encore servir à la fois à lier les ressources au shader et à informer le graphe, ou le graphe déduit-il autrement ses accès ?
- Q-12 : jusqu'où autoriser des fermetures d'exécution capturant des données (borne observée : 1 Ko) et comment garantir leur durée de vie ?
- Q-13 : l'ordre des passes reste-t-il l'ordre d'ajout, quitte à contredire l'intention documentée d'UE d'un ordonnancement libre ?

## 15. Limites de cette spec

La lecture complémentaire a levé les lacunes initiales : exécution des passes, structures de ressources et durées de vie, déclaration des paramètres, passes utilitaires, allocateur transitoire Direct3D 12 et Vulkan, back-end Metal, exemples de post-traitement, réutilisation de graphe, calcul asynchrone.

Reste hors d'atteinte ou non lu :
- la mise en œuvre interne de l'enregistrement dans la RHI et la soumission au thread RHI (spec `rhi`) ;
- les détails de visualisation de texture et de dump de ressources (lus uniquement à travers leurs points d'entrée) ;
- le mode multi-GPU et les ressources à allocation réservée (commits partiels) ;
- ce que le pilote Apple fait de la mémoire de tuile quand la description de plateforme ne déclare pas un GPU à tuiles : hors du source lu `[à vérifier]` (la déclaration elle-même est établie, voir CL-5 et la spec `rhi`, section 5) ;
- le sondage du thread de rendu : reste à vérifier qu'aucun chemin de démarrage hors du source lu ne l'active (le constat de lecture est dans la spec `core-taches-threads`, TSK-F16) `[à vérifier]` ;
- les passes graphiques réelles du renderer au-delà de trois exemples de post-traitement (leur contenu relève de `renderer-*`) ;
- les tampons uniformes du graphe dans leurs détails de transition en bloc (lus en en-tête et dans leur création) ; la règle de fusion des passes est lue en détail depuis le 5 décembre 2026 (section 17) ;
- la prise en charge de Metal 4 : le backend lu n'en emploie aucune interface (`rhi`, RHI-F22 ; recherche textuelle confirmée le 5 décembre 2026) ; ce qu'elle apporterait n'est pas lu.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. La plupart des leviers d'UE sur ce système sont des réglages de console ; les actions de rendu elles-mêmes (ajouter une passe, créer une ressource) n'existent qu'en code.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer le mode immédiat | réglage | console | oui | débogage de pile d'assemblage |
| Activer ou non la validation | réglage | console | oui | compilée hors des builds finaux |
| Activer ou non l'élimination des passes | réglage | console | oui | |
| Activer ou non la fusion de passes | réglage | console | oui | effective seulement sur GPU à tuiles |
| Choisir la politique de calcul asynchrone (désactivé, passes marquées, tous les calculs) | réglage | console | oui | |
| Activer le recouvrement des écritures non ordonnées | réglage | console | oui | |
| Activer l'allocateur transitoire, le sort des ressources extraites, l'aliasing sur le calcul asynchrone, les tampons d'arguments indirects | réglage | console | oui | |
| Désactiver l'aliasing pour toutes ou certaines ressources | réglage de débogage | console avec filtre | oui | |
| Étendre les durées de vie de ressources | réglage de débogage | console avec filtre | oui | |
| Remplir les sorties avec une valeur reconnaissable | réglage de débogage | console | oui | |
| Vider le GPU après chaque passe | réglage de débogage | console | oui | désactive parallélisme et calcul asynchrone |
| Journaliser les transitions pour N frames | action | console | oui | désactive aussi le parallélisme |
| Filtrer les événements de débogage par graphe, passe ou ressource | réglage | console | oui | |
| Activer le parallélisme de mise en place, de compilation, d'exécution, de destruction, de la file de mise en place ; régler seuils min/max, mode attendu/asynchrone, biais de priorité | réglage | console | oui | exécution lot par lot, test de charge existant |
| Niveau d'événements (aucun, haut niveau, tous, tous avec noms de passes) | réglage | console | oui | forcé au maximum pendant un dump ou un profil |
| Verbosité des statistiques CSV | réglage | console | oui | |
| Noms de passes complets dans les traces | réglage | console | oui | |
| Dumper toutes les ressources d'une frame | action | console, outil de dump GPU | oui | le détail n'a pas été lu |
| Visualiser le contenu d'une texture du graphe | action / lecture | console, éditeur (visualiseur), code | partiel | détail non lu |
| Journaliser les tailles de création de cibles de rendu ; dumper l'occupation des pools | lecture | console | oui | |
| Budget minimal du pool de cibles de rendu | réglage | console | oui | |
| Mode du tuyau de commandes de rendu ; activer chaque tuyau ; regroupement des barrières ; période de sondage du thread de rendu ; délais d'attente de barrière ; regroupement des destructions | réglage | console | oui | |
| Activer ou désactiver le thread RHI | action | console | oui | traité dans `rhi` |
| Vider la file de commandes de rendu | action | code (appel direct), certains outils | non | appelé en interne aux changements de configuration et à l'arrêt ; aucune commande utilisateur lue |
| Émettre une commande de rendu depuis le jeu | action | code seulement | non | aucune surface de script |
| Ajouter une passe, créer une ressource, importer une ressource, extraire, téléverser | action | code seulement | non | cœur de l'API ; aucune surface de commande |
| Taille de l'arène, nombre de passes, passes éliminées, passes fusionnées, dépendances, textures, tampons, vues, transitions, aliasings, tampons/textures transitoires, mémoire maximale | lecture | statistiques de développement, compteurs de trace, CSV | partiel | accessible par console de stats (interface sur écran) et par trace/CSV (fichier) |
| Allocation de l'allocateur transitoire : nombre de créations, caches, mémoire utilisée/demandée | lecture | compteurs de trace et statistiques | partiel | |
| Statistiques de l'arborescence d'événements GPU | lecture | outils de profil GPU, trace | partiel | l'ancien profileur GPU est supprimé en 5.8 |
| Ajout de passes utilitaires (copie, remplissage, copie de retour GPU, passe de barrière anticipée) | action | code seulement | non | aucune commande ; la copie de retour sert aux lectures asynchrones d'état GPU |
| Lecture d'un résultat GPU de la frame précédente (exposition, timings par budget) | lecture | code seulement | non | retours de lecture avec latence de quelques frames |
| Réglages de l'allocateur transitoire (taille minimale de tas, tailles de caches, latence de libération, création parallèle) | réglage | console | oui | |
| Avertissements de validation (ressource lue sans production, paramètres de shader incomplets, accès incompatibles) | lecture | journal de développement | partiel | pas de sortie structurée ni de code d'erreur stable |
| Ouverture, fermeture d'un graphe, début et fin d'exécution, fin de passe | événement | trace (canal du graphe), rappels de fin d'exécution en code | partiel | pas d'abonnement générique pour un client externe |
| Rappel après exécution du graphe | événement | code seulement | non | |
| Rappels de début/fin de vidage des commandes de rendu | événement | code seulement (délégués) | non | |
| Barrières de commande de rendu | action | code seulement | non | |

**Trous à ne pas reproduire :** (1) l'API de construction du graphe n'existe qu'en code : aucune commande, aucun script, aucune API distante ne peut lancer une passe de test ou en lire l'état ; (2) les lectures statistiques passent surtout par des surcouches écran ou des fichiers de trace, sans lecture structurée ; (3) la visualisation de texture s'appuie sur une interface graphique pour une partie de ses usages `[à vérifier]` ; (4) les événements du graphe (début, fin, élimination) n'ont pas de canal d'abonnement pour un client ; (5) les réglages sont nombreux, sans schéma ni découverte.

## 17. Lectures complémentaires du 5 décembre 2026 (DEC-290) : la règle de fusion des passes de rendu

- **Quand la fusion a lieu.** Le réglage est actif par défaut (valeur du code) mais n'a d'effet que si la plateforme est déclarée à tuiles, hors mode immédiat et hors vidage du GPU de débogage. Le compilateur du graphe parcourt les passes de la file graphique dans l'ordre, après élimination des passes inutiles et sans en réordonner aucune.
- **Ce qui coupe une suite de passes.** Une passe qui gère elle-même sa passe de rendu ou qui porte l'interdiction de fusion ; une passe qui écrit ailleurs que dans ses cibles de rendu (elle introduit des dépendances) ; toute passe non raster de la file graphique (le calcul asynchrone, lui, ne coupe pas, mais il est désactivé quand la fusion est active).
- **Ce que deux passes voisines doivent partager pour fusionner.** Les mêmes textures de couleur, de résolution, de profondeur ; le même niveau de détail et la même tranche de chaque cible ; aucun effacement au chargement dans la seconde passe (couleur, profondeur et pochoir) ; le même accès profondeur-pochoir ; la même zone de résolution ; le même indice de sous-passe ; le même nombre de vues ; la même texture de taux d'ombrage ; le même nombre de requêtes d'occlusion (ou aucune dans la seconde) ; le même masque de GPU.
- **Effet sur les barrières.** Dans une suite fusionnée, la première passe ouvre la passe de rendu et prend toutes les barrières d'entrée de la suite, la dernière la ferme et prend toutes les barrières de sortie ; aucune transition n'a lieu à l'intérieur. C'est ce qui rend la fusion incompatible avec une barrière posée entre deux files.
- **Sur la machine de référence.** Aucune plateforme Mac n'est déclarée à tuiles ; la fusion n'est donc jamais active sur le matériel de mesure, et le calcul asynchrone n'y est pas non plus (section 15 de `rhi`).
