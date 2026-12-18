# Spec — Chargement des assets au runtime et streaming

| | |
|---|---|
| **Chantier** | P4 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16, complétée le 2026-12-05 |
| **Modules de l'app de référence parcourus** | Le modèle objet de l'app de référence, Core, PakFile, Engine, RHI, MetalRHI (Apple), configuration de base du moteur ; complément du 2026-12-05 : file de lecture du répartiteur, priorités de threads sur Apple, outil de mise en conteneurs (compression, chiffrement, signature) |
| **Design associé** | `docs/design/io-et-streaming.md` |

## 1. Périmètre

Cette spec décrit comment l'app de référence charge les assets cuits pendant l'exécution et comment il les maintient en mémoire : chargement asynchrone de paquets, chargement bloquant, couche d'entrées/sorties (E/S) par conteneurs, décompression, données volumineuses, désérialisation, streaming des textures et des niveaux de détail de maillages, interface de streaming de la géométrie virtualisée (la géométrie virtualisée de l'app de référence), déchargement par ramasse-miettes, rechargement à chaud.

Elle laisse à d'autres specs :

- la cuisson, le format exact d'écriture des conteneurs et le registre d'assets (`assets-registre-et-cook`) ;
- la partition du monde et le streaming de cellules (`monde`) ;
- les textures virtuelles (`texturing-virtuel`) ;
- les internes de la géométrie virtualisée : organisation des pages, rendu, fixups (`geometrie-virtualisee`) ;
- le ramasse-miettes lui-même et le modèle d'objets (`core-modele-objet`), le planificateur de tâches (`core-taches-threads`).

Plateformes : macOS / Metal d'abord, puis Windows / D3D12, puis Linux / Vulkan. Les chemins réservés aux consoles et au mobile sont ignorés. Le chemin « chargement d'éditeur à partir de fichiers non cuits » n'est décrit que pour ce qu'il révèle (rechargement, section 9 et 12).

## 2. Rôle du système

Le système rend disponible en mémoire, au bon moment et dans le budget mémoire, ce que le jeu référence. Pour cela il :

1. accepte des demandes de chargement depuis n'importe quel thread, avec une priorité entière et un rappel de fin ;
2. résout un nom de paquet en un enregistrement connu avant toute lecture (liste des paquets importés) ;
3. lit, déchiffre et décompresse des blocs de conteneurs sur un thread d'E/S dédié et des tâches d'arrière-plan ;
4. crée les objets d'un paquet, désérialise leurs propriétés, résout les références entre paquets ;
5. termine l'initialisation des objets et publie le résultat sur le thread de jeu, dans un budget de temps par frame ;
6. maintient, pour les textures et les maillages, un sous-ensemble résident de niveaux de détail, choisi d'après la distance, la taille à l'écran, la visibilité et un budget mémoire ;
7. alimente en pages la géométrie virtualisée à partir de requêtes émises par le GPU ;
8. rend la mémoire en s'appuyant sur le ramasse-miettes ;
9. offre un chargement bloquant (vidage) quand l'appelant ne peut pas attendre.

Dépendent de lui : tout le moteur de jeu (chargement de niveaux, de classes, de matériaux), le rendu (textures, maillages), le monde (cellules), les outils de profilage.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Package (paquet) | Unité de chargement : un ensemble d'objets exportés avec leurs imports | Identifié par un hash 64 bits du nom |
| Async Loading Thread | Thread unique dédié à la création et à la désérialisation | Activé par défaut sur plateformes cuites |
| IoStore (conteneurs) | Format de stockage cuit en blocs indexés par identifiant de chunk | Remplace les fichiers pak pour les assets |
| Chunk | Unité adressable dans un conteneur : données d'exports d'un paquet, données volumineuses, code de shader… | Identifiant de 12 octets typé |
| I/O Dispatcher | Répartiteur de requêtes de lecture vers des backends montés par priorité | Un thread de résolution, callbacks sur ce thread |
| Bulk Data | Données volumineuses d'un asset, stockées hors du chunk principal | Texture : mips ; maillage : LOD ; options : optionnelle, mappée mémoire |
| Unversioned properties | Format de propriétés sans étiquettes ni noms, décrit par le schéma de la classe | En-tête de fragments + masque de zéros |
| Tagged properties | Format de propriétés avec étiquettes (nom, type) | Tolère l'évolution du schéma ; utilisé hors cuisson |
| Asset Manager (chargement par références douces) | Gestionnaire de chargement d'assets à la demande | Poignées avec priorité, annulation et rappels |
| Texture Streaming | Gestion des mips résidents de textures | Décide d'après distance, taille d'écran, visibilité, budget |
| Mesh LOD streaming | Même chose pour les niveaux de détail de maillages statiques | Pool séparable de celui des textures |
| La géométrie virtualisée de l'app de référence streaming | Chargement de pages de géométrie sur requêtes du GPU | Voir spec `geometrie-virtualisee` |
| Garbage Collection | Libération des objets inaccessibles | Incrémentale pour la purge, marquage global |
| Hotfix | Correctif de contenu appliqué au moment du chargement d'une classe d'asset enregistrée | N'est pas un rechargement |

## 4. Flux de bout en bout

### 4.1 Flux principal : demande asynchrone d'un paquet cuit

1. **Demande.** N'importe quel thread demande un paquet par nom, avec une priorité entière (zéro par défaut), un rappel de fin et éventuellement un rappel de progression. Le système attribue tout de suite un identifiant de requête et le note comme requête en attente. La requête est poussée dans une file multi-producteurs, des compteurs globaux (en file, en cours de chargement, travail restant) sont incrémentés et le thread de chargement est réveillé.
2. **Résolution.** Le thread de chargement dépile les requêtes. Le nom est converti (adresse normalisée, redirections, localisation) puis en un identifiant 64 bits par hachage. Le magasin de paquets, alimenté par l'en-tête de chaque conteneur monté, rend une entrée avec un statut (présent, absent, non installé, en attente) et, surtout, la liste des identifiants des paquets importés et des hashes de bibliothèques de shaders. Un paquet absent ou non installé traverse tout de même les états du chargeur pour que le rappel d'échec soit livré dans l'ordre. Si le paquet est déjà en cours de chargement, la nouvelle requête s'y rattache ; une priorité plus haute est propagée récursivement aux imports et aux lectures d'E/S en vol.
3. **Création du paquet asynchrone.** Pour chaque paquet, deux blocs mémoire sont alloués (imports, tableaux d'exports, copie de la séquence de création/désérialisation) et neuf nœuds d'événements sont créés : résumé, traitement des dépendances, dépendances prêtes, création des exports, résolution des imports, préchargement des exports (désérialisation), exports terminés, post-initialisation, post-initialisation différée. Chaque nœud a un compteur de barrières ; un nœud devient exécutable quand son compteur tombe à zéro. Une seule requête de lecture est émise : le chunk « données d'exports » du paquet entier (en-tête compris), avec la priorité du paquet ; le nœud « résumé » attend sa complétion.
4. **Lecture.** Les imports du paquet sont connus par l'entrée du magasin avant même la lecture de l'en-tête : leurs paquets sont créés récursivement et leurs lectures lancées dans le même lot. La lecture traverse le répartiteur (section 6) : résolution du chunk dans un conteneur, découpe en blocs compressés, lecture des blocs bruts, décompression et copie dans le tampon destinataire, signalement sur le thread de résolution, qui exécute le rappel : il libère la barrière du nœud « résumé » et réveille le thread de chargement.
5. **Résumé.** L'en-tête du paquet est lu en place : le tampon décompressé est interprété directement comme tables (noms, imports, exports, séquence de création/désérialisation, dépendances d'export), sans copie, sauf la table des noms qui est construite. L'objet « paquet » est créé, ses drapeaux et versions positionnés, les exports publics sont préinscrits dans un magasin global d'imports.
6. **Dépendances.** Le chargeur attend que tous les paquets dont dépend celui-ci (transitivement) aient atteint l'état « dépendances prêtes ». L'attente repose sur un parcours de graphe qui détecte les cycles et regroupe leurs composantes pour ne pas s'interbloquer. Une même attente est répétée à trois étapes : avant la création des exports, avant la résolution des imports, avant la post-initialisation.
7. **Création des exports.** Le paquet porte une séquence précalculée à la cuisson qui entrelace « créer l'objet i » et « désérialiser l'objet i » dans un ordre qui respecte les dépendances. Pour chaque création, le chargeur résout la classe, l'objet englobant, la super-structure et le modèle (archétype) à partir de références d'un type compact (export local, import d'un autre paquet identifié par paquet + hash de l'export, import de code natif identifié par hash de chemin), cherche si l'objet existe déjà en mémoire (sous-objets créés par constructeur, valeurs par défaut), sinon le construit via la construction d'objet standard avec les drapeaux « à charger / à post-initialiser ». Les objets créés sont marqués comme appartenant à la phase de chargement 1, invisibles des recherches du thread de jeu.
8. **Préchargement des exports (désérialisation).** Chaque objet est lu dans le tampon par un flux qui recopie les octets demandés ; les références d'objets lues sont décodées en index puis traduites en pointeurs (export local ; import : recherche dans le magasin global par paquet et hash ; script : table des objets natifs). Les propriétés se lisent soit au format sans étiquettes (en-tête de fragments + masque de zéros, aucune écriture pour une valeur nulle, schéma de la classe), soit au format avec étiquettes ; le format sans étiquettes est le réglage par défaut des plateformes cuites. La taille lue est comparée à la taille cuite : un écart est fatal.
9. **Exports terminés.** La fin de désérialisation attend, au besoin, des lectures externes (par exemple bibliothèques de shaders). Quand toutes les dépendances ont fini leur désérialisation, la post-initialisation devient possible : ainsi aucun objet n'est post-initialisé alors qu'une dépendance est encore à moitié lue.
10. **Post-initialisation.** Dans l'ordre de la séquence, chaque objet dont l'étape est requise est post-initialisé. Sur le thread de chargement, uniquement si la classe déclare cette étape sûre hors thread de jeu et si le réglage correspondant est actif ; sinon, le nœud suivant (post-initialisation différée) s'exécute sur le thread de jeu, objet par objet, avec contrôle du budget de temps après chaque objet.
11. **Finalisation sur le thread de jeu.** Les drapeaux de chargement sont retirés, une étape d'initialisation d'instances propre aux classes non natives s'exécute (sous budget), les groupes de ramasse-miettes (clusters) sont éventuellement construits, le paquet quitte la table des paquets actifs, ses rappels de fin et de progression sont appelés en lot après tout le reste (ils peuvent eux-mêmes demander un vidage). Le nettoyage mémoire du paquet asynchrone est différé sur le thread de chargement.
12. **Sortie.** Les objets existent et sont visibles. Aucune relecture des paquets importés n'est nécessaire : ils sont dans le magasin global tant que le ramasse-miettes ne les a pas libérés.

### 4.2 Flux secondaire : chargement bloquant (vidage) et chemins « rien à faire » et « erreur »

**Chargement synchrone d'un objet.** Il est implémenté comme une requête asynchrone de priorité maximale suivie d'un vidage ciblé sur son identifiant. Le thread appelant (jeu, thread de chargement ou worker) exécute ou attend le travail jusqu'à complétion. Sur le thread de jeu, le vidage tourne sans limite de temps, et exécute lui-même la file du thread de jeu. Un contexte de chargement synchrone restreint le travail aux seuls paquets requis et à leurs imports : les autres paquets en vol sont mis de côté tant que le contexte est actif. En attente, le thread de jeu dort au plus 16 ms puis revient lire l'état.

**Vidage complet.** Un début de chargement par chemin ancien et, selon réglage, un déclenchement du ramasse-miettes vident tous les chargements asynchrones en cours (le réglage est forcé actif dans l'éditeur lorsque le thread de chargement est utilisé). Vider pendant la création, la désérialisation ou la post-initialisation d'un objet est fatal pour un vidage complet.

**Détecteur de blocage.** Si aucune activité n'est observée sur le thread de chargement pendant le délai configuré (120 s par défaut, nombre minimal de tours inactifs aussi) et qu'aucune E/S n'est en cours, le vidage s'arrête par erreur fatale. Un contexte synchrone peut aussi avertir qu'un paquet reste coincé à un état.

**Erreurs.** Paquet absent, non installé, lecture en échec, bloc corrompu, taille de désérialisation divergente : le paquet passe en échec mais traverse les états, les imports marquent l'échec, le rappel reçoit un code distinct (réussi, échec, annulé, absent, non installé). Une dépendance manquante est consignée dans les journaux et les exports concernés sont ignorés.

**Rien ne change.** Aucun travail de chargement n'est fait sans requête : le thread de chargement dort (attente d'un sémaphore) quand rien ne reste. Le streaming de textures et de maillages, lui, tourne toutes les frames même sans mouvement (voir 4.3 et défauts).

### 4.3 Flux de streaming d'une texture

1. À la création, la ressource GPU d'une texture reçoit ses mips non streamés (inclus dans le paquet), copiés en tas puis recopiés dans la texture sur le thread de rendu. Les mips supérieurs restent dans des données volumineuses séparées.
2. Chaque frame, le jeu fournit au gestionnaire de streaming la liste des vues (origine, taille d'écran, facteur d'amplification). Une tâche asynchrone, répartie sur cinq frames par défaut, calcule pour chaque asset un nombre de mips voulu à partir de toutes les liaisons connues (composants statiques par niveau, composants dynamiques, assets enregistrés sans composant) : distance à la boîte englobante, taille d'écran normalisée, plage de distance, visibilité (un composant est « visible » si le rendu l'a dessiné depuis la mise à jour précédente).
3. La même tâche somme les besoins, retire des mips par ordre de priorité de rétention si le total dépasse le budget (pool de textures moins mémoire non streamée moins marge), puis garde tous ceux qui rentrent encore. Elle sort une liste de requêtes triée par priorité de chargement : arrêts de mips d'abord (plus rapides, libèrent de la mémoire), puis montées.
4. Le thread de jeu lance, pour chaque requête retenue, une mise à jour : sur Metal, comme sur les autres interfaces graphiques sans création asynchrone de texture, il crée une nouvelle texture de plus grand nombre de mips, copie côté GPU les mips partagés depuis l'ancienne, verrouille les nouveaux mips pour écriture, fait lire les données par le répartiteur d'E/S directement dans la mémoire verrouillée (priorité basse, lot par texture, annulable), déverrouille et substitue la texture sur le thread de rendu. Les étapes alternent entre thread asynchrone et thread de rendu et sont annulables jusqu'à la substitution.
5. Les mips visibles sont chargés avant les non visibles quand le mip non visible est assez gros.

### 4.4 Flux de streaming d'un niveau de détail de maillage

Même gestionnaire, même priorisation. La mise à jour lit les données de niveau de détail par une requête de lecture dispersée, les désérialise sur un thread asynchrone dans les structures CPU, crée les tampons GPU intermédiaires, puis un remplacement de ressource par lot sur le thread de rendu. Le budget peut être partagé avec les textures ou séparé.

### 4.5 Ordre de service de la file de lecture (complété le 2026-12-05)

Lu dans le répartiteur d'E/S et sa configuration.

1. Chaque requête de lecture porte une priorité (entier, la plus haute passe d'abord) et un numéro de séquence (ordre d'arrivée).
2. **Deux modes.** Sans tri par offset, la file est un tas : priorité puis séquence. Avec le tri par offset, il y a une file par niveau de priorité, chacune triée par fichier de conteneur puis par position de lecture, et doublée d'un ordre par ancienneté. Le tri par offset est actif par défaut (valeur du code) et peut s'activer ou se couper à chaud : les requêtes en attente sont alors redistribuées.
3. **Choix de la prochaine lecture.** On prend la file de plus haute priorité. Dans celle-ci, on prend la requête dont la position est la plus proche, en avant, de la dernière lecture faite, dans le même fichier. Si le fichier change, ou s'il n'y a plus de requête en avant dans le fichier courant, on prend la plus ancienne. Un réglage, actif par défaut, mémorise la dernière position même quand la priorité change ; sinon la mémoire ne sert qu'à l'intérieur d'un niveau de priorité.
4. **Deux protections contre l'inanition, éteintes par défaut (valeur du code).** Un disjoncteur d'âge : si la plus ancienne requête attend depuis plus d'un délai réglable, elle passe avant. Un disjoncteur de saut : si le saut en avant dépasse une distance réglable, la plus ancienne passe avant. Le calcul du saut est fait sur des entiers non signés dans le sens « dernière position moins position demandée » ; comme la requête choisie est, par construction, en avant de la dernière lecture, la différence s'inverse et le test paraît vrai dès que le réglage est positif `[à vérifier : lecture littérale, sans exécution]`. Cette option étant éteinte, le défaut de la file n'a aucune protection contre l'inanition entre requêtes de même priorité.
5. La taille de lecture du répartiteur est de 256 Kio par défaut (valeur du code) ; la lecture fenêtrée par bloc de compression de 64 Kio est décrite plus haut.
6. Une requête déjà partie ne se rattrape pas ; une requête non démarrée peut changer de priorité (la file recalcule son ordre) `[à vérifier : détail du recalcul]` ou être annulée ; un conteneur qu'on démonte fait échouer ses requêtes en attente.

### 4.6 Ce que l'outil de mise en conteneurs fait de la compression, du chiffrement et de la signature (complété le 2026-12-05)

Lu dans l'outil de construction des conteneurs et sa configuration.

1. **Compression.** La méthode par défaut de l'outil est la compression zlib (valeur du code), par blocs de 64 Kio alignés sur 64 Kio. La méthode réelle d'une livraison est donnée par la ligne de commande (une liste de formats ; le premier format valide est pris, avec repli sur la méthode par défaut et un avertissement si aucun ne convient). Le format que le pipeline de livraison passe en pratique (Oodle, le compresseur commercial que l'app de référence fournit, est le candidat) n'est pas établi par cette lecture `[à vérifier]`. À part : la configuration livrée désigne l'encodeur de textures Oodle comme encodeur alternatif, avec la compression à optimisation débit-qualité éteinte.
2. **Chiffrement.** Les clés symétriques (256 bits) se lisent dans la configuration du projet (valeur encodée en base 64, avec un identifiant) ou sur la ligne de commande ; chaque clé a un identifiant ; une clé principale est choisie, ou un identifiant imposé par conteneur. Un conteneur est chiffré avec la clé de son identifiant ; les clés absentes provoquent une erreur à la construction.
3. **Signature.** Une paire de clés asymétriques se lit dans la configuration du projet ; quand la signature est demandée, les conteneurs, et la table globale, portent des signatures par bloc ; elles sont vérifiées au décodage des blocs (déjà décrit pour le chemin de lecture).
4. **Réutilisation.** Les blocs compressés d'un conteneur de référence sont réutilisés si le hash du contenu et la taille de bloc sont les mêmes (décrit dans la spec du cook).
5. **Priorités de threads sur Apple.** Les priorités se traduisent en une échelle numérique du système (de vingt à quarante-sept ; normale trente et un, au-dessus de la normale trente-sept, la plus haute quarante-cinq, temps critique quarante-sept) : le thread du répartiteur, créé « au-dessus de la normale », reçoit trente-sept. Les masques d'affinité de tous les threads d'E/S et de chargement valent « tous les cœurs » ; la plateforme ne surcharge que les priorités du rendu (temps critique) et du thread de commandes graphiques (la plus haute). Aucune classe de qualité de service, aucun choix de cœurs de performance ou d'efficacité n'est exprimé : c'est le système qui place les threads `[à vérifier : comportement de l'ordonnanceur d'Apple pour ces threads]`.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Demande de chargement asynchrone d'un paquet (nom, priorité, rappels) | gameplay, niveaux, gestionnaire de chargement à la demande | à la demande, tous threads | Renvoie un identifiant de requête ; plusieurs requêtes par paquet |
| entrée | Demande de chargement synchrone d'un objet | gameplay, constructeurs, scripts | ponctuelle | Passe par le même chargeur avec priorité maximale |
| entrée | Vidage (complet ou ciblé) | boucle de jeu, ramasse-miettes, chargement de niveau | ponctuelle | Bloque le thread appelant |
| entrée | Tick de chargement avec budget de temps | boucle de jeu | 1 fois/frame | Budget par défaut 5 ms, 15 ms de plus en chargement prioritaire |
| entrée | Suspension/reprise, annulation | code d'initialisation et d'arrêt | rare | Vider pendant une suspension est fatal |
| entrée | Informations de vue (origine, taille d'écran, boost) | rendu, caméras, cinématiques | 1/frame par vue | Alimente le streaming de textures/maillages |
| entrée | Réglages de budget (pool, marge, biais de mip, temps) | configuration, console, éditeur | au démarrage et à chaud | Voir section 16 |
| entrée | Requêtes de pages renvoyées par le GPU | rendu de la géométrie virtualisée | 1/frame (avec latence) | Retour asynchrone par tampon GPU |
| sortie | Objets chargés + rappel de fin (thread de jeu) | demandeur | par paquet | Rappels groupés en fin de tick |
| sortie | Rappel de progression par étape | demandeur | optionnel | Interne au chargeur |
| sortie | Mips/LOD résidents mis à jour | rendu | continue | Substitution sur thread de rendu |
| sortie | Statistiques de chargement, compteurs, traces | profileurs | continue | CSV, traces d'événements, journaux |
| sortie | Notification de classes « hotfixables » chargées | système de correctifs | par objet | Hors thread de chargement |

Contrat attendu par les autres systèmes : un objet publié est entièrement désérialisé et post-initialisé, ses dépendances aussi ; les rappels arrivent sur le thread de jeu ; une demande déjà en cours se fusionne ; une priorité plus haute doit pouvoir rattraper une demande déjà en vol ; une annulation doit libérer les lectures.

## 6. Modèle d'exécution

**Threads en jeu.**

- **Thread de jeu** : appelle le tick de chargement, exécute la post-initialisation différée, la finalisation, les rappels et tous les vidages.
- **Thread de chargement (un seul)** : crée les paquets, crée et désérialise les exports, résout les imports, exécute la post-initialisation des classes sûres, nettoie les paquets finis. Il prend une garde contre le ramasse-miettes à chaque itération de sa boucle et se suspend dès qu'un ramasse-miettes attend.
- **Thread du répartiteur d'E/S** : un seul, priorité au-dessus de la normale ; reçoit les lots, résout les chunks, collecte les requêtes terminées, exécute les rappels de complétion (qui libèrent des barrières du chargeur) ; dans un mode sans threads supplémentaires, tout se fait de façon synchrone dans l'appel d'émission.
- **Lecture de fichier** : un thread dédié par implémentation de plateforme ; sur Mac, l'implémentation générique exécute une lecture positionnée bloquante, un bloc à la fois.
- **Tâches de décompression** : pool d'arrière-plan du planificateur de tâches, sans plafond propre dans le backend de conteneurs (un décodeur de blocs à quatre travailleurs existe pour le chemin de plateforme) : déchiffrement, vérification de signature, décompression par bloc de 64 Kio, copie vers la destination. Si le planificateur est saturé, le thread d'E/S exécute lui-même la tâche pour éviter un interblocage.
- **Tâches de chargement parallèles** (option, désactivée par défaut) : les nœuds « résumé » et « préchargement des exports » peuvent s'exécuter sur des tâches de l'ordonnanceur, sous garde du ramasse-miettes, sauf pour les classes d'une liste d'exclusion (tables de données, blueprints, structures utilisateur…). Un verrou par paquet sérialise les créations et lectures concurrentes ; la contention est tracée.
- **Thread de rendu / RHI** : substitutions de textures et de tampons de maillages, verrous de texture ; le thread asynchrone de streaming et le thread de rendu coopèrent par un verrou et une machine à états par mise à jour.
- **Tâche asynchrone de streaming** : calcul de priorités et de budget, parallélisé par morceaux ; mise à jour de l'état dynamique des assets répartie en paquets parallèles.

**Propriété des données.** Le thread de chargement possède les paquets en cours et leur graphe d'événements. Le thread de jeu ne voit que les objets de la phase 2 (post-initialisation) ; ils passent de la phase 1 à la phase 2 après la désérialisation. Le magasin global d'imports est une table à verrous répartis, lue par tous. Le tampon d'E/S d'un paquet est compté en références et libéré après la désérialisation.

**Ordre dans la frame.** Mise à jour du streaming de textures (une étape par frame), tick de chargement sous budget (finalisation, post-initialisation différée, rappels), tick de niveaux (budget partagé possible), ramasse-miettes incrémental (2 ms par frame). Le budget unifié, quand il est activé, enchaîne chargement puis niveaux et rend le reste au chargement.

**Parallélisme.** Création et désérialisation d'un paquet sur un seul thread (sauf option) ; post-initialisation sur le thread de jeu pour tout ce qui n'est pas déclaré sûr ; lectures et décompression en parallèle ; calcul de streaming en parallèle ; substitutions de ressources sérialisées sur le thread de rendu.

**Particularités Mac.** Aucun répartiteur de plateforme spécifique : le chemin générique est utilisé. Le répartiteur lit par blocs de 256 Kio avec une lecture positionnée bloquante, sans contourner le cache de pages du système, avec un registre de 192 descripteurs virtuels. Le mappage mémoire existe dans la couche fichier mais est désactivé par une propriété de plateforme qui n'est pas surchargée pour Mac, contrairement à Windows, iOS et Android. Le format de propriétés sans étiquettes n'utilise pas le schéma mis en cache hors famille x86 (le gain annoncé par le code est d'environ deux fois pour la lecture de propriétés, hors valeurs non numériques).

## 7. Mémoire

**Par paquet** : un objet paquet asynchrone ; deux blocs d'un seul tenant (imports, exports, copie de séquence) ; neuf nœuds d'événements incorporés ; un tableau d'arcs alloué dynamiquement par nœud ayant plusieurs dépendants ; la table des noms construite à la lecture de l'en-tête ; le tampon du chunk complet (en-tête + toutes les données d'exports), alloué par requête, conservé jusqu'à la fin de la désérialisation. Les objets eux-mêmes sont alloués individuellement par le modèle d'objets (un graphe d'objets avec ramasse-miettes) ; chaque objet créé est aussi ajouté à une liste du paquet puis à un magasin global d'imports si exporté publiquement.

**Par requête d'E/S** : requête et lot pris dans des allocateurs par blocs, tampons de lecture de 256 Kio tirés d'un pool de 8 Mo (alignement 4 Kio), tampons de décompression réutilisés dans un petit ensemble de contextes ; une copie de bloc par recouvrement quand un bloc compressé chevauche plusieurs blocs bruts ; un cache de blocs désactivé par défaut. Le tampon résultat est copié depuis le bloc décompressé, pas mappé.

**Données volumineuses** : une donnée volumineuse peut être chargée en tas (copie, avec risque de double copie quand le contenu déjà résident est recopié puis libéré), mappée mémoire (non disponible sur Mac par la propriété de plateforme), lue à la demande dans un tampon fourni par l'appelant, ou marquée à usage unique. Le verrouillage synchrone d'une donnée non résidente déclenche une lecture bloquante à priorité haute. Le seuil de taille minimale pour le chargement asynchrone de données volumineuses vaut 131 072 octets (128 Kio) : valeur du code, identique dans la configuration de base livrée ; modifiable par réglage de projet et par console. En revanche, la variable qui le porte n'est lue nulle part ailleurs dans le source : le réglage est déclaré et exposé, sans effet constaté dans cette version, et sa description dans le code est une copie de celle d'un autre réglage. À ne pas reprendre comme comportement.

**Textures et maillages** : le budget est un pool exprimé en octets ; sur Mac par défaut 70 % de la mémoire graphique (partagée avec le CPU sur puce Apple), avec marge et plafond de réserve de 1 Go ; une mémoire temporaire (50 Mo par défaut) borne les montées en cours. Le mip initial est copié en tas puis recopié sur le thread de rendu.

**Magasin global d'imports** : tables réservées à 32 768 entrées ; nettoyées à chaque ramasse-miettes pour les objets devenus inaccessibles (travail proportionnel au nombre d'objets libérés).

## 8. Invariants

- **INV-1** Un paquet n'est publié (visible, rappel appelé) que lorsque tous les paquets dont il dépend ont fini leur désérialisation et leur post-initialisation.
- **INV-2** Aucun objet n'est post-initialisé tant qu'il porte encore l'indicateur « à charger » ou qu'une de ses dépendances n'est pas désérialisée.
- **INV-3** Les objets en cours de création ou de désérialisation ne sont pas trouvables depuis le thread de jeu (visibilité par phases).
- **INV-4** Un identifiant de paquet est unique et dérivé du nom par hachage ; deux requêtes pour le même paquet partagent un seul chargement.
- **INV-5** Les rappels de fin s'exécutent sur le thread de jeu, hors de toute création d'objet ou post-initialisation en cours, en lot.
- **INV-6** Un ramasse-miettes ne s'exécute jamais pendant l'exécution d'un nœud de chargement ; le chargeur se suspend sur demande.
- **INV-7** La taille lue pour un objet égale la taille cuite, sinon le résultat est considéré corrompu.
- **INV-8** Une mise à jour de mips ne substitue la texture qu'à la dernière étape ; avant, elle est annulable sans effet sur la texture résidente.
- **INV-9** Le nombre de mips résidents reste entre le nombre de mips non streamés et le maximum ; le nombre demandé n'est modifié que si aucune mise à jour n'est en cours.
- **INV-10** Le budget mémoire de streaming n'est jamais dépassé de façon permanente (un seul chargement de taille arbitraire est toujours autorisé, afin de ne pas bloquer le système).

## 9. Cas limites et pièges

- **CL-1 Création et désérialisation indivisibles.** Une fois que la séquence d'un paquet démarre, aucun contrôle du budget n'intervient avant la fin de ses créations ou de ses désérialisations. Un paquet volumineux occupe son thread sans interruption ; avec un thread de chargement, seuls le ramasse-miettes (qui attend) et les vidages le ressentent ; sans thread de chargement (plateformes mono-cœur, ligne de commande), c'est le thread de jeu qui est bloqué.
- **CL-2 Post-initialisation lourde non découpable.** Le budget est testé entre objets, pas dans un objet. Un seul objet lent dépasse le budget d'autant.
- **CL-3 Chargement synchrone imbriqué.** Un vidage appelé depuis une création, désérialisation ou post-initialisation est interdit ; un vidage ciblé depuis une post-initialisation est toléré. Le chargeur gère la pile de contextes et suspend les paquets non requis.
- **CL-4 Constructeurs et début d'initialisation.** Demander un chargement asynchrone depuis un constructeur ou avant la fin de l'amorçage force un chargement synchrone avec vidage global.
- **CL-5 Priorités.** Une priorité de lecture est un entier signé ; la priorité d'un paquet est celle de sa demande la plus haute, propagée aux imports mais jamais abaissée ; le vidage utilise le maximum.
- **CL-6 Dépendances circulaires.** Les attentes de dépendances sont des composantes fortement connexes : deux paquets qui s'importent mutuellement avancent ensemble, ce qui complique les arrêts de diagnostic.
- **CL-7 Ramasse-miettes pendant un chargement.** Par défaut, le ramasse-miettes périodique n'est pas lancé tant qu'un chargement asynchrone est actif ; un chargement long retarde donc la libération (pic mémoire). Le ramasse-miettes forcé vide d'abord les chargements si le réglage associé est actif.
- **CL-8 Chargement de niveaux.** Le budget de temps de niveau (acteurs) et le budget de chargement asynchrone sont séparés ou unifiés selon réglage ; la désactivation du chargement de niveaux en arrière-plan fait bloquer le thread de jeu.
- **CL-9 Montée de mips et références.** Une mise à jour de texture est verrouillée pendant ses étapes ; une suspension du streaming attend ce verrou, avec un délai d'abandon de 3 s signalé par une erreur ; un asset détruit par le ramasse-miettes avec une mise à jour en cours attend sa fin (ou la livre à un gestionnaire d'abandons, désactivé par défaut).
- **CL-10 Mips optionnels et non optionnels.** Ils viennent de fichiers différents ; le streaming ne mélange pas leurs requêtes (il plafonne la demande aux mips non optionnels tant qu'ils ne sont pas installés).
- **CL-11 Assets sans référence connue.** Un asset dont toutes les références ont disparu depuis plus de cinq secondes, mais qui a été rendu il y a moins de 90 s, est maintenu à sa taille maximale (réduite d'un niveau par l'échelle appliquée aux éléments cachés) ; passé 90 s sans rendu, il n'est plus protégé (heuristique « références inconnues »).
- **CL-12 Géométrie virtualisée sans E/S moderne.** Si les données de pages sont lues par l'ancien chemin d'E/S (pak), le système émet un avertissement de performance et limite le nombre de requêtes par mise à jour.
- **CL-13 Rechargement.** Il n'existe pas pour le chemin cuit (voir section 12) ; dans l'éditeur, le rechargement détruit le paquet, recharge puis remplace les références, avec un ramasse-miettes et une recherche des référenceurs par lot de paquets.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Lecture et décompression d'un chunk complet par paquet | E/S, thread | à chaque chargement | taille du paquet ; un paquet qui contient plusieurs gros objets paie tout avant de pouvoir désérialiser |
| Copie des octets dans les propriétés de chaque objet | travail inutile (copie champ à champ) | désérialisation | nombre de propriétés non nulles et d'objets |
| Construction d'objet individuelle (allocation, initialisation à partir de l'archétype, drapeaux, insertion dans les tables) | allocation, indirection | création d'exports | nombre d'exports ; l'initialisation par archétype recopie les valeurs par défaut |
| Résolution des références inter-paquets par table globale à verrous répartis | indirection, verrou | désérialisation, imports | nombre d'imports ; contention si chargement parallèle |
| Attente transitive des dépendances, répétée trois fois, avec détection de cycles | travail inutile | à chaque paquet | profondeur et densité du graphe de paquets |
| Création d'un tableau d'arcs par nœud à dépendants multiples | allocation | à chaque paquet | nombre de paquets simultanés |
| Post-initialisation sur thread de jeu par objet | thread | chaque frame de chargement | nombre d'objets non thread-safe ; coût du pire objet |
| Rappels de complétion en lot | thread | fin de paquet | nombre de demandeurs |
| Lecture synchrone bloquante d'un bloc de 256 Kio à la fois sur un thread unique (Mac) | E/S | toute lecture | débit disque ; aucune profondeur de file |
| Décompression par blocs de 64 Kio en tâches d'arrière-plan | thread | chaque lecture compressée | nombre de blocs ; compétition avec d'autres tâches d'arrière-plan |
| Réveils d'un thread à l'autre (E/S → chargement → jeu) | thread | chaque requête | nombre de requêtes |
| Vidage : boucle d'attente avec réveils à 16 ms | thread bloquant | chargement synchrone | nombre de paquets dans la clôture de dépendances |
| Passage complet du streaming sur toutes les textures et tous les maillages, étalé sur cinq frames | travail inutile quand rien ne change | chaque frame | nombre d'assets × nombre de liaisons (composants, niveaux) |
| Recréation de texture à chaque changement de mip (allocation + copie GPU des mips partagés) | allocation, GPU | chaque montée ou descente | taille de la texture ; pics de mémoire temporaire |
| Double copie des mips initiaux (tas puis texture) | travail inutile | création de texture | nombre et taille de textures |
| Magasin global d'imports nettoyé à chaque ramasse-miettes | travail proportionnel | ramasse-miettes | nombre d'objets inaccessibles |
| Purge incrémentale du ramasse-miettes (2 ms par frame) | thread | à chaque cycle | nombre d'objets à détruire |
| Streaming de pages de géométrie virtualisée : copie dans un tampon de transit puis téléversement | E/S, GPU | continue sous requêtes | pages demandées ; plafond de 128 pages en attente et par frame |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `STR-F1` | Désérialisation par recopie, sans accès direct aux données | L'en-tête est lu en place, mais chaque objet est ensuite reconstruit : lecture champ par champ avec copie dans l'instance, y compris au format sans étiquettes ; construction d'objet individuelle depuis un archétype | Le coût de chargement est proportionnel au nombre d'objets et de propriétés ; aucune donnée n'est utilisable sans copie, même quand le contenu cuit pourrait être lu tel quel | D13 | haute |
| `STR-F2` | Création et désérialisation d'un paquet sans point d'interruption | Les boucles d'une séquence ne contrôlent pas le budget de temps ; seuls les passages entre nœuds et la post-initialisation le font | Hitch proportionnel à la taille du paquet sans thread de chargement ; sinon le ramasse-miettes et les vidages attendent la fin du nœud | D15 | haute |
| `STR-F3` | Post-initialisation sur le thread de jeu | Seules les classes qui se déclarent sûres sont post-initialisées sur le thread de chargement ; les autres attendent le thread de jeu, avec un budget testé entre objets | Gros objets non découpables, budget dépassé, dépendance forte à l'unique thread de jeu | D2, D15 | haute |
| `STR-F4` | Le chargement bloquant est un mécanisme courant | Chargement synchrone = demande asynchrone prioritaire + vidage ; début de chargement ancien = vidage global ; vidage avant ramasse-miettes ; amorçage forcé | Gel du thread de jeu, imprévisible : durée = clôture de dépendances ; interblocages guettés par un détecteur fatal | D13 | haute |
| `STR-F5` | E/S macOS à profondeur de file unitaire | Une lecture positionnée bloquante de 256 Kio à la fois sur un seul thread, sans API asynchrone du système, sans contournement du cache de pages, registre de 192 descripteurs ; la sortie dépend entièrement du débit de ce thread | Débit et latence limités sur la machine de référence ; priorités et tri par offset n'agissent qu'entre blocs | D13 | haute |
| `STR-F6` | Mappage mémoire indisponible sur Mac | La propriété de plateforme qui autorise la mappage n'est pas vraie pour Mac, alors que la couche fichier l'implémente ; les données volumineuses mappées, le catalogue de conteneur mappé et l'archive de shaders mappée retombent sur la lecture avec copie | Copies et mémoire supplémentaires là où le système aurait pu paginer | D13, D4 | moyenne |
| `STR-F7` | Décompression uniquement par CPU en tâches d'arrière-plan | Aucun chemin de décompression sur GPU dans le code lu ; la décompression partage le pool d'arrière-plan avec tout le reste ; un repli exécute les jobs sur le thread d'E/S si le pool est saturé | Latence et risque de famine ou d'interblocage sur peu de cœurs | D13 | moyenne |
| `STR-F8` | Déchargement subordonné au ramasse-miettes | La mémoire d'un asset n'est rendue qu'après marquage global, destruction incrémentale (2 ms/frame) et nettoyage des tables globales ; pas de ramasse-miettes pendant un chargement asynchrone par défaut ; un vidage peut précéder le ramasse-miettes | Mémoire non déterministe, pics en chargement, saccades à chaque cycle ; les poignées de chargement à la demande gardent des références fortes jusqu'au nettoyage préalable | D1, D15 | haute |
| `STR-F9` | Pas de rechargement à chaud d'un asset cuit | Le rechargement de paquets n'existe que dans l'éditeur, qui détruit le paquet, recharge et remplace les références par recherche des référenceurs ; le chargeur cuit n'a ni rechargement ni remplacement | Itération lente hors éditeur ; le chemin d'éditeur est lourd (ramasse-miettes forcé) | D10 | haute |
| `STR-F10` | Allocations nombreuses sur le chemin de chargement | Blocs mémoire, nœuds et tableaux d'arcs, tampons de lecture par requête, objets individuels, copies de mips | Pression sur l'allocateur, fragmentation ; aucune mesure d'allocation par chargement | D4 | moyenne |
| `STR-F11` | Streaming de textures par recréation de ressource | Chaque changement de mip alloue une nouvelle texture, copie les mips partagés puis remplace ; sur Metal le chemin à création asynchrone et le chemin à résidence partielle sont désactivés | Pics de mémoire temporaire (budget de 50 Mo à respecter), travail sur le thread de rendu, latence de plusieurs étapes alternées entre threads | D15, D4 | moyenne |
| `STR-F12` | Travail de streaming refait sans changement | Le calcul des tailles d'écran et du budget est relancé en continu sur toute la population, et chaque frame traite une tranche même caméra immobile | Coût CPU non nul scène immobile | D16 | moyenne |
| `STR-F13` | Visibilité du streaming dérivée d'un horodatage de rendu | « Visible » = dessiné depuis la mise à jour précédente ; plus des heuristiques empilées (références inconnues, boost de vue, biais par texture, retenue de 5 s et 90 s) | Latence d'une ou plusieurs frames, comportement difficile à prévoir et à régler, saccades de qualité (flou puis netteté) | D15 | moyenne |
| `STR-F14` | Double copie des mips initiaux | Les mips non streamés sont copiés en tas puis recopiés par verrouillage sur le thread de rendu | Pic de mémoire et temps de création de texture | D4, D13 | basse |
| `STR-F15` | Deux chargeurs et deux formats de propriétés coexistent | Chargeur cuit par conteneurs et chargeur d'éditeur par fichiers ; formats avec et sans étiquettes ; la majorité des étapes existe en double | Complexité, surface de bogues, comportements différents entre éditeur et jeu cuit | hors liste | moyenne |
| `STR-F16` | Réglages globaux et nombreux, dispersés | Budgets de temps, granularités, activations par fichier de configuration, ligne de commande et console ; une description de réglage est copiée d'un autre | Difficile à comprendre et à reproduire ; erreurs silencieuses | hors liste | basse |
| `STR-F17` | File de lecture sans protection par défaut contre l'inanition | tri par offset actif ; disjoncteur d'âge et disjoncteur de saut éteints ; test de saut qui semble inversé | une lecture peut attendre tant que d'autres, de même priorité, arrivent en avant de la tête de lecture ; latence de queue non bornée | hors liste | basse |
| `STR-F18` | Threads d'E/S et de chargement sans affinité ni classe de service sur Apple | masques « tous les cœurs » partout, priorité numérique seule | le système peut placer l'E/S sur des cœurs d'efficacité ou la mélanger au rendu ; variation de débit non maîtrisée | D15 | basse |

## 12. Comportements discutables à ne pas reproduire

- **Chargement synchrone via le chargeur asynchrone.** Raison historique : une seule implémentation du graphe de dépendances ; coût : attente active, vidage, dépendance transitive.
- **Graphe de paquets bâti à la volée à chaque chargement.** Raison : le contenu cuit ne porte pas le plan d'exécution complet ; coût : attentes transitives répétées, détection de cycles à l'exécution.
- **Objets alloués individuellement par désérialisation.** Raison : modèle d'objets dynamique avec ramasse-miettes ; coût : allocation, indirections, libération non déterministe.
- **Visibilité par horodatage de rendu comme entrée du streaming.** Raison : indépendance entre rendu et streaming ; coût : latence, heuristiques de compensation.
- **Recréation de texture à chaque changement de mip.** Raison : portabilité entre interfaces graphiques ; coût : pics de mémoire et copie GPU.
- **Mappage mémoire conditionné à une propriété globale de plateforme.** Raison : prudence par plateforme ; coût : désactivé sur Mac sans raison technique visible dans la couche fichier.
- **Budget de temps en millisecondes fixes par frame et par système.** Raison : simplicité ; coût : pas d'adaptation à la charge réelle.
- **Marquage de phases de visibilité (1, 2) sur les objets pour masquer les chargements.** Raison : modèle d'objets partagé ; coût : complexité de synchronisation.
- **Chemin pak historique conservé à côté des conteneurs.** Raison : compatibilité ; coût : avertissements et ralentissement de la géométrie virtualisée.
- **Suivi du streaming par composants de scène.** Un chemin expérimental, désactivé par défaut, existe pour les assets sans composant : cela montre que le suivi par composants est une contrainte d'architecture et non un besoin.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Identité par hachage stable** des paquets, des chunks et des exports publics : pas de recherche par chaîne sur le chemin chaud, références inter-paquets sous forme de couples (identifiant, hash).
- **En-tête lisible en place** (tables relatives à un tampon, sans copie) et **plan d'exécution écrit à la cuisson** (séquence de création/désérialisation, dépendances d'export) : une partie du travail est déplacée hors ligne.
- **Imports connus avant la lecture** (liste dans l'entrée du magasin) : lectures d'imports lancées en parallèle de celle du paquet racine.
- **Priorités modifiables en vol, annulation et lots** à toutes les couches ; priorité propagée aux dépendances.
- **Format de propriétés sans étiquettes** avec en-tête de fragments et masque de zéros ; schéma de classe mis en cache.
- **Blocs de 64 Kio, déduplication des lectures de blocs communs**, regroupement de lectures contiguës, tri par offset dans un niveau de priorité (voir 4.5 : les protections contre l'inanition existent mais sont éteintes par défaut).
- **Données volumineuses séparées** avec lecture dans un tampon fourni, mappage et usage unique, lecture annulable.
- **Contexte de chargement synchrone** qui restreint le travail aux paquets requis.
- **Détecteur de blocage** avec dump d'état, et **état de chaque paquet journalisable**.
- **Budget de temps partagé** avec cession du temps inutilisé aux niveaux ; **mode prioritaire** qui prend le budget entier.
- **Streaming** : séparation « mips voulus » / « budget » / « requêtes », priorités de rétention et de chargement, chargement préférentiel du visible, arrêts avant montées, budget temporaire, annulation des mises à jour, forçage « tout résident » pour les cinématiques.
- **Géométrie virtualisée** : requêtes issues du GPU, pages en LRU, borne de bande passante, tampon de transit, installation plafonnée par frame.
- **Observabilité** : compteurs, groupes de statistiques, traces, CSV, commandes de diagnostic et tests de stress du streaming (latence injectée, mips aléatoires).

## 14. Exigences et questions pour le design

**Exigences.**

- **EX-1** Un chargement ne doit jamais bloquer le thread de rendu ou de jeu au-delà du budget configuré ; toute étape lourde est découpable ou hors thread de jeu.
- **EX-2** Les paquets doivent pouvoir se lire sans désérialisation (consultation directe du contenu) pour les données plates ; la copie champ par champ est réservée aux cas où elle est nécessaire (D13).
- **EX-3** Les lectures doivent être asynchrones avec profondeur de file supérieure à un sur macOS, priorisées, annulables, regroupées en lots ; le mappage mémoire doit être utilisable sur macOS là où le système le permet.
- **EX-4** La décompression doit pouvoir s'exécuter hors CPU (GPU) ou en parallèle sans concurrencer le reste ; l'architecte doit documenter le coût sur la machine de référence.
- **EX-5** La clôture de dépendances d'un chargement doit être connue avant lecture et calculable hors ligne.
- **EX-6** Le chargement bloquant doit rester exceptionnel, mesuré et journalisé, avec une file de dépendances restreinte aux paquets requis.
- **EX-7** Le déchargement doit être déterministe et indépendant d'un ramasse-miettes global (D1) ; l'ordre et le moment de libération sont prévisibles.
- **EX-8** Un asset cuit doit pouvoir être rechargé à chaud au runtime, avec remplacement des références (D10).
- **EX-9** Le streaming de textures et de maillages doit être au repos quand rien ne change (D16), avec un budget mémoire strict, une priorité fondée sur la taille à l'écran projetée et sur la visibilité réelle, et une latence mesurable.
- **EX-10** Les chemins chauds de chargement ne doivent pas allouer par objet ; les allocations doivent être vérifiables par test (D4).
- **EX-11** Les réglages de budget, de priorité et d'activation doivent être déclarés une fois, lisibles et modifiables à chaud, avec journal des changements.
- **EX-12** Les rappels de fin doivent avoir un ordre et un thread définis ; une annulation doit libérer toutes les lectures et références.
- **EX-13** Le répartiteur d'E/S sert les requêtes par priorité puis par proximité de lecture, et borne l'attente d'une requête par un délai réglable actif par défaut ; la mesure de la latence de queue est un critère de réception.
- **EX-14** L'outil de construction des conteneurs expose compression, chiffrement et signature comme réglages déclarés (méthode, taille de bloc, alignement, clés, identifiants) avec défauts ; la méthode par défaut est le meilleur compromis mesuré, pas la plus ancienne.
- **EX-15** Les threads d'E/S et de chargement expriment leur classe de service et, quand la plateforme le permet, leur type de cœur, depuis un réglage ; ce que la plateforme ne permet pas est un défaut, pas une erreur.

**Questions.**

- **Q-1** Quelle granularité pour l'unité de chargement : paquet entier ou sous-ensembles lisibles indépendamment ? Quel compromis entre latence du premier octet et surcoût de lecture ?
- **Q-2** Quel degré de dépendance statique (clôture connue à la cuisson) accepte-t-on, face à des références douces découvertes à l'exécution ?
- **Q-3** Comment exprimer les budgets de temps : durée fixe, part de frame, ou pilotée par la charge mesurée ?
- **Q-4** Sur macOS, quelle combinaison de lecture asynchrone, de mappage et de décompression (CPU ou matériel Apple) offre le meilleur débit sans cohabiter mal avec le cache du système ?
- **Q-5** Le rechargement à chaud doit-il remplacer en place, ou mettre en place un nouvel exemplaire puis permuter les références ?
- **Q-6** Quelle politique de visibilité pour le streaming : entrée du rendu (latence d'une frame) ou prédiction par le monde ?
- **Q-7** Streaming de textures : garder une texture par niveau de qualité (recréation) ou une allocation à pages partielles ? Que permet Metal ?
- **Q-8** Comment unifier, côté pilotage, le chargement d'objets, de textures, de maillages et de pages de géométrie virtualisée sous un même budget mémoire ?
- **Q-9** Comment tracer la cause d'un chargement bloquant jusqu'à l'appelant (propriétaire de la dépendance) ?
- **Q-10** Quelle part du format de propriétés doit rester évolutive (étiquettes) face au format fixé par le schéma cuit ?
- **Q-11** Un répartiteur d'E/S doit-il trier par proximité de lecture sur un disque à mémoire flash où la proximité compte peu, ou seulement sur un disque à plateau et sur le réseau ?
- **Q-12** Quelle classe de service et quel type de cœur convient à chaque thread (E/S, décompression, chargement), sur les plateformes qui les distinguent, sans prendre les propriétés de la machine du moment pour la règle (règle d'or de la machine de référence) ?

## 15. Limites de cette spec

- Non lu : cache de données dérivées, variante « à la demande » (téléchargement). Cuisson et écriture des conteneurs : lues dans `assets-registre-et-cook.md` pour le déroulement et ici (4.6) pour la compression, le chiffrement et la signature ; la construction des blocs d'un fichier (alignement, index de répertoire) n'est pas relue ici.
- Compression Oodle : l'outil de conteneurs a pour défaut zlib ; le format effectivement passé par un pipeline de livraison n'est pas lu `[à vérifier]` (voir 4.6). Le détail du chiffrement et de la signature des blocs côté lecture n'est pas relu au-delà de ce qui est dit plus haut.
- Le chargeur par liens de fichiers (éditeur) n'a été lu que par ses branches dans le chargeur cuit.
- Les chemins de streaming de volumes, d'audio, d'animation, de peau et de textures virtuelles n'ont pas été lus (autres specs ou hors budget).
- Le gestionnaire expérimental d'assets enregistrés sans composant est seulement mentionné.
- Le tri par offset de la file de lecture est lu (4.5). Reste `[à vérifier]` : l'exécution du disjoncteur de saut, et le comportement réel du système sur macOS sous ce tri, que seul un banc dirait.
- L'affinité et les priorités des threads sur Apple sont lues (4.6) ; reste `[à vérifier]` le placement que fait réellement le système d'Apple.
- Renvoi pour le design de la scène (P1) : le chargement d'un niveau sans bloquer la frame (étapes d'ajout au monde, budgets de temps et de nombre d'objets, collecte au retrait) est lu dans `core-modele-objet.md`, section 4.10 ; le format de propriétés étiqueté et ses règles de relecture, section 4.7. Aucune des incertitudes ci-dessus ne touche une décision de `scene.md` ou de `ecs.md` : elles relèvent du streaming et de l'E/S (P4) et restent marquées.
- Aucune mesure : toutes les valeurs de coût sont des constats de lecture ; les valeurs par défaut citées sont celles du code et de la configuration de base lus.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les noms de commandes ne sont pas recopiés.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Charger un ou plusieurs paquets (synchrone ou asynchrone) | action | console (builds non finaux), code | oui | Pas de retour structuré ; pas d'API distante dédiée |
| Demander un chargement asynchrone avec priorité et rappel | action | code seulement | non | Le contrat principal est une API C++ ou scriptable par script visuel |
| Vider (flush) le chargement, complet ou ciblé | action | code, console de diagnostic partielle | partiel | Bloquant ; interdit depuis certaines étapes |
| Suspendre / reprendre le chargement | action | code seulement | non | Fatal si combiné à un vidage |
| Annuler le chargement | action | code seulement | non | |
| Lire le nombre de paquets en file et en vol | lecture | code, statistiques, traces | partiel | Compteurs, CSV, traces d'événements |
| Lire l'état détaillé des paquets d'une requête bloquée | lecture | journaux, dump sur détection de blocage | partiel | Seulement sur blocage ou activation du suivi par nom de paquet |
| Régler les budgets de temps (asynchrone, prioritaire, niveaux, unifié) | réglage | console, fichier de configuration, réglages de projet de l'éditeur | oui | Modifiable à chaud |
| Activer le thread de chargement, la post-initialisation asynchrone, le chargement multi-thread | réglage | fichier de configuration, ligne de commande, console pour une partie | oui | Pris au démarrage |
| Régler le répartiteur d'E/S (taille et mémoire de lecture, travailleurs de décompression, tri, cache, limites) | réglage | console, ligne de commande | oui | Plusieurs valeurs fixées à l'initialisation |
| Forcer le chemin d'E/S générique, désactiver le chemin de plateforme | réglage | ligne de commande, console | oui | Réservé aux builds non finaux |
| Monter / démonter un conteneur | action | code, ligne de commande au démarrage | partiel | Aucun contrôle utilisateur à l'exécution |
| Lire les statistiques d'E/S (octets chargés, requêtes, cache de blocs, attentes) | lecture | traces, statistiques, CSV | partiel | Outils externes de profilage |
| Charger un asset à la demande par référence douce (poignée, priorité, annulation, libération) | action | code, script visuel | non | Pas d'accès par terminal |
| Activer/désactiver le streaming de textures ; pause ; arrêt forcé de mips ; annulation des requêtes | action / réglage | console | oui | |
| Régler pool de textures, pool de maillages, biais de mip, boost, mémoire temporaire, mode de réduction de mips | réglage | console, échelle de qualité, profils d'appareil, fichiers de configuration | oui | |
| Forcer « tout résident » pour des assets ou groupes | action | console, code, cinématiques | partiel | |
| Lister les assets streamés, tracer / investiguer une texture, vider des statistiques | lecture | console | oui | Sortie texte uniquement |
| Test de stress du streaming (latence injectée, mips aléatoires) | réglage | console | oui | |
| Régler le streaming des pages de géométrie virtualisée (pool, bande passante, plafonds par frame, mise à jour asynchrone) | réglage | console | oui | |
| Forcer un ramasse-miettes, régler son cadencement et la purge incrémentale | action / réglage | console, code | oui | |
| Recharger un paquet | action | console et éditeur (non disponible hors éditeur) | partiel | Éditeur seulement |
| S'abonner aux événements de chargement terminé ou de classes « hotfixables » chargées | événement | code (délégués) | non | |
| Voir la mémoire de streaming et les files dans l'interface de debug | lecture | console (stats à l'écran), éditeur | partiel | Aucune sortie JSON |

Trous à ne pas reproduire : l'essentiel du chargement (demandes, priorités, annulation, suspension) n'est pilotable que par code ; les états de chargement ne sont lisibles que par journaux et profileurs, pas par commande structurée ; le rechargement à chaud n'existe qu'en éditeur ; le streaming est réglable par console mais sans retour structuré.
