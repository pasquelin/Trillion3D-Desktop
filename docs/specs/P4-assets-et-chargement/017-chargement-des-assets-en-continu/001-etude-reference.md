# Spec — Chargement des assets au runtime et streaming

| | |
|---|---|
| **Chantier** | P4 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16, complétée le 2026-12-05, puis le 2026-12-18 |
| **Modules de l'app de référence parcourus** | Le modèle objet de l'app de référence, Core, PakFile, Engine, RHI, MetalRHI (Apple), configuration de base du moteur ; complément du 2026-12-05 : file de lecture du répartiteur, priorités de threads sur Apple, outil de mise en conteneurs (compression, chiffrement, signature) ; complément du 2026-12-18 : outil de paquetage (scripts d'automatisation) et configuration de paquetage, module de compression Oodle, format de la table des conteneurs, backend de contenu à la demande (téléchargement), chargeur d'éditeur, streaming des maillages à peau, du son et des volumes, gestionnaire expérimental de ressources sans composant |
| **Design associé** | `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` |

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
2. **Cycle de calcul (lu dans le gestionnaire).** Chaque frame, le jeu fournit au gestionnaire la liste des vues (origine, taille d'écran, facteur d'amplification). Le calcul tourne en cycles. Frame 0 du cycle : la photo des vues est prise et une tâche asynchrone (pool de threads d'arrière-plan, par défaut) démarre. Frames 1 à 5 : le thread de jeu met à jour une tranche de la population (un cinquième ; cinq est la valeur du code) et avance l'insertion incrémentale des niveaux. Frame suivante, quand la tâche est finie : le thread de jeu applique les décisions (lance les requêtes) et le cycle recommence. Un cycle dure donc **au moins sept frames**, soit environ 58 ms à 120 images par seconde, avant qu'une demande de mips parte vers l'E/S ; si la tâche n'est pas finie, la frame d'application attend d'autant. Constat de lecture : rien ne saute le cycle quand les vues et la scène ne changent pas (voir STR-F12).
3. **Entrées du calcul.** La tâche asynchrone calcule pour chaque asset un nombre de mips voulu à partir de toutes les liaisons connues (composants statiques rangés par niveau, composants dynamiques, assets enregistrés sans composant) : distance à la boîte englobante (calcul vectoriel par groupes de quatre boîtes), taille d'écran normalisée, plage de distance, visibilité (un composant est « visible » si le rendu l'a dessiné depuis la mise à jour précédente ; un composant caché est traité à demi-résolution, soit un mip de moins, par défaut). Un niveau n'entre dans le calcul que si l'une de ses textures peut atteindre 100 pixels d'écran (valeur du code) ; les composants d'un niveau s'insèrent par tranches de 50 par frame (valeur du code).
4. **Budget et tri.** La même tâche somme les besoins puis compare au budget. Budget de mémoire : le pool, moins la mémoire des assets non streamés, moins une marge de 5 Mo (valeur de la configuration de base). Le pool vaut, quand aucune taille n'est imposée, 70 % de la mémoire graphique totale lue par l'interface graphique (configuration de base de Windows, Linux, macOS et iOS). Quand ce pourcentage est actif, le calcul prend la plus favorable de deux valeurs : « pool moins mémoire non streamée moins marge », ou « le plus petit de pool et de (mémoire utilisable moins mémoire déjà prise moins marge) », où la mémoire utilisable vaut le plus grand de 70 % du total et du total moins 1 Gio. Effet : la mémoire non streamée ne rogne le pool que lorsque l'ensemble approche la mémoire utilisable. Le budget baisse tout de suite quand la mémoire disponible baisse ; il ne monte que si l'excédent dépasse la mémoire temporaire (50 Mo, valeur du code) plus la marge : une hystérésis qui évite les oscillations. Si le total dépasse, la tâche retire des mips par ordre de priorité de rétention, applique un biais de mip propre à chaque texture (de 0 jusqu'au biais global, 0 par défaut) puis garde tous ceux qui rentrent encore. Elle sort une liste de requêtes triée par priorité de chargement : arrêts de mips d'abord (plus rapides, libèrent de la mémoire), puis montées. Un budget séparé pour les maillages est possible ; par défaut maillages et textures partagent le pool.
5. **Une montée de mips sur Metal (et toute interface sans création asynchrone de texture).** Le thread de jeu lance, pour chaque requête retenue, une mise à jour qui alterne les threads. Sur le thread de rendu : création d'une nouvelle texture de plus grand nombre de mips, copie côté GPU des mips partagés depuis l'ancienne (sur la liste de commandes immédiate), puis, pour chaque nouveau mip, **allocation d'un tampon temporaire partagé de la taille du mip** (aucun réemploi : le code note lui-même qu'il faudrait un pool). Le répartiteur d'E/S lit alors les octets directement dans ce tampon (priorité basse, lot par texture, annulable). Au déverrouillage, une copie GPU recopie le tampon dans la texture quand elle est de stockage privé (sinon, une écriture directe par le processeur) et le tampon est détruit en différé. Enfin la nouvelle texture remplace l'ancienne sur le thread de rendu. Aucune vidange du thread de commandes graphiques par défaut. Les étapes sont annulables jusqu'à la substitution. Copies d'une donnée de mip, du disque à la texture : lecture du système dans le tampon de lecture, décompression dans un tampon de contexte, recopie dans le tampon temporaire, copie GPU vers la texture.
6. **Pourquoi pas la résidence partielle.** Le chemin à mips partiellement résidents (mémoire virtuelle) demande une propriété de plateforme à vrai (faux par défaut ; non surchargée pour Mac) ; le chemin à création asynchrone demande une capacité de l'interface graphique (fausse par défaut ; Metal ne l'active pas). Metal n'utilise aucune ressource réservée dans cette version ; seules les interfaces D3D12 et Vulkan en déclarent.
7. Les mips visibles sont chargés avant les non visibles quand le mip non visible est assez gros (le seuil vaut le mip de 512 pixels, valeur du code).

### 4.4 Flux de streaming d'un niveau de détail de maillage

Même gestionnaire, même priorisation. La mise à jour lit les données de niveau de détail par une requête de lecture dispersée, les désérialise sur un thread asynchrone dans les structures CPU, crée les tampons GPU intermédiaires, puis un remplacement de ressource par lot sur le thread de rendu. Le budget peut être partagé avec les textures ou séparé.

### 4.5 Ordre de service de la file de lecture (complété le 2026-12-05)

Lu dans le répartiteur d'E/S et sa configuration.

1. Chaque requête de lecture porte une priorité (entier, la plus haute passe d'abord) et un numéro de séquence (ordre d'arrivée).
2. **Deux modes.** Sans tri par offset, la file est un tas : priorité puis séquence. Avec le tri par offset, il y a une file par niveau de priorité, chacune triée par fichier de conteneur puis par position de début de lecture (l'ordre entre deux fichiers suit l'ordre de leurs poignées, donc arbitraire), et doublée d'une liste par ancienneté. Le tri par offset est actif par défaut (valeur du code) et peut s'activer ou se couper à chaud : les requêtes en attente sont alors redistribuées. L'unité de la file est une lecture brute d'au plus 256 Kio ; plusieurs requêtes de haut niveau se partagent une même lecture brute quand elles visent les mêmes blocs.
3. **Choix de la prochaine lecture.** On prend la file de plus haute priorité. Dans celle-ci, la clé de comparaison est le couple (fichier, position de début) de la dernière lecture servie. On prend la première requête dont la clé est supérieure ou égale, c'est-à-dire la plus proche en avant dans le même fichier. Si le fichier diffère, ou si toutes les requêtes sont en arrière, on prend la plus ancienne : il n'y a pas de balayage circulaire qui repartirait de la position la plus basse. Un réglage, actif par défaut, mémorise la clé même quand la priorité change ; sinon la mémoire ne sert qu'à l'intérieur d'un niveau de priorité. Au tout premier choix, aucune clé n'existe et la plus ancienne passe.
4. **Deux protections contre l'inanition, éteintes par défaut (valeur du code), toutes deux inopérantes dans la version lue.** *Disjoncteur de saut* (distance maximale en avant, en Kio, 0 = éteint). Les positions sont des entiers 64 bits non signés. Le calcul fait « position de la dernière lecture moins position de la candidate ». La candidate étant toujours en avant ou à la même position, le résultat vaut zéro ou boucle vers un nombre immense. Dès que le réglage est positif, toute lecture en avant est donc refusée et la plus ancienne passe : le tri par offset est annulé de fait et la file devient une file par ancienneté dans chaque niveau de priorité. Constat levé par lecture des types et de l'ordre de tri, sans exécution. *Disjoncteur d'âge* (délai en ms, 0 = éteint). Le seuil est calculé en cycles d'horloge par « millisecondes × 1000 divisé par secondes-par-cycle », alors qu'il faudrait « millisecondes divisé par 1000 » : le seuil est un million de fois trop grand (100 ms deviennent environ 28 heures sur la machine lue, dont l'horloge compte en secondes par cycle). Le disjoncteur ne se déclenche donc jamais en pratique. Conséquence : le défaut de la file n'a aucune protection effective contre l'inanition, et les deux réglages existent sans pouvoir servir.
5. La taille de lecture du répartiteur est de 256 Kio par défaut (valeur du code, réglable) ; le pool de tampons de lecture fait 8 Mo, soit 32 tampons ; la lecture fenêtrée par bloc de compression de 64 Kio est décrite plus haut. Un traitement des requêtes annulées avant lecture est actif par défaut.
6. **Changement de priorité.** Une requête de haut niveau peut changer de priorité à tout moment ; la demande passe par une liste d'attente lue par le thread du répartiteur. La priorité d'une lecture brute vaut le maximum des priorités des requêtes qui la partagent. Elle **ne fait que monter** : une baisse de priorité de la requête de haut niveau ne baisse jamais la lecture brute déjà en file. Quand une lecture monte, la file refait son ordre en entier : elle parcourt tous ses niveaux, retire toute lecture dont la priorité ne correspond plus au niveau, les trie par numéro de séquence et les réinsère (coût linéaire dans la taille de la file, sous le verrou de la file). Une requête déjà partie ne se rattrape pas. Une requête non démarrée peut être annulée : sa lecture brute n'est retirée que si aucune autre requête n'en a besoin. Un conteneur qu'on démonte fait échouer ses requêtes en attente.
7. **Coût de la file.** La file entière est protégée par un seul verrou. Insérer, retirer et chercher la plus ancienne sont des opérations linéaires (tableau trié avec décalage, recherche de la tête de la liste d'ancienneté dans le tableau). Le coût croît donc avec le nombre de lectures en attente, que des milliers de petites demandes peuvent gonfler.

### 4.6 Ce que l'outil de mise en conteneurs fait de la compression, du chiffrement et de la signature (complété le 2026-12-05)

Lu dans l'outil de construction des conteneurs et sa configuration.

1. **Compression.** Deux niveaux de défaut, à ne pas confondre. *L'outil de conteneurs seul* prend zlib (valeur du code) si aucun format ne lui est donné ; blocs de 64 Kio, alignés sur 64 Kio ; il prend le premier format valide de la liste reçue, avec repli sur zlib et un avertissement. *Le pipeline de livraison* (scripts d'automatisation du paquetage) lit la configuration de base du projet, et celle-ci dit : compression active ; format Oodle ; méthode Kraken (bon rapport taux et vitesse de décodage) ; niveau 7 (« optimal 3 ») pour une livraison de distribution, niveau 4 (« normal ») pour les builds de test, de livraison interne et de développement ; économie minimale de 1 024 octets et de 5 % par bloc, sinon le bloc reste non compressé (le bloc garde son index de méthode zéro) ; bloc de 64 Kio (un commentaire de la configuration propose 256 Kio, en option). Les cibles Android et iOS imposent la méthode Mermaid (décodage plus rapide). Aucune configuration de Mac ne surcharge ces valeurs ; aucun format matériel de compression n'est défini pour Mac. Les bibliothèques de shaders sont toujours compressées par Oodle, même quand les conteneurs ne le sont pas. Le décodage de lecture appelle Oodle en mode « tolérant aux données corrompues », avec vérification d'un code de contrôle quand il existe, et réutilise un nombre limité de zones de travail verrouillées une à une. À part : la configuration livrée désigne l'encodeur de textures Oodle comme encodeur alternatif, avec la compression à optimisation débit-qualité éteinte (niveau de lambda 30 si elle était allumée). La décision DEC-167 écarte Oodle pour Trillion3D Desktop : ces valeurs sont un point de comparaison, pas un modèle.
2. **Chiffrement.** Les clés symétriques (256 bits) se lisent dans la configuration du projet (valeur encodée en base 64, avec un identifiant) ou sur la ligne de commande ; chaque clé a un identifiant ; une clé principale est choisie, ou un identifiant imposé par conteneur. Un conteneur est chiffré avec la clé de son identifiant ; les clés absentes provoquent une erreur à la construction. Au montage, un conteneur chiffré dont la clé n'est pas fournie est refusé. À la lecture, le déchiffrement (AES) se fait **bloc par bloc sur le bloc brut, dans le tampon de lecture même, avant la décompression** ; la taille d'un bloc chiffré est arrondie au multiple de 16 octets.
3. **Signature.** Une paire de clés asymétriques se lit dans la configuration du projet ; quand la signature est demandée, la table des blocs de chaque conteneur porte une empreinte SHA-1 par bloc brut (aligné), et la table elle-même est signée. À la lecture : l'en-tête du conteneur est vérifié à la lecture bloc par bloc et **un écart fait échouer le montage** ; pour les blocs de données, l'écart **n'arrête rien** : un avertissement est journalisé, un événement est émis (le système de paquets le relaie au jeu) et le bloc corrompu continue son chemin vers la décompression. C'est au jeu de décider de la suite. Le calcul de l'empreinte et le déchiffrement s'ajoutent à la décompression dans la même tâche d'arrière-plan.
4. **Réutilisation.** Les blocs compressés d'un conteneur de référence sont réutilisés si le hash du contenu et la taille de bloc sont les mêmes (décrit dans la spec du cook).
5. **Priorités de threads sur Apple.** Les priorités se traduisent en une échelle numérique du système (de vingt à quarante-sept ; normale trente et un, au-dessus de la normale trente-sept, la plus haute quarante-cinq, temps critique quarante-sept) : le thread du répartiteur et le thread qui lit le fichier, tous deux créés « au-dessus de la normale », reçoivent trente-sept. La traduction passe par l'appel POSIX de priorité d'un thread, en gardant la politique du thread, sans contrôle du résultat. Les masques d'affinité de tous les threads d'E/S et de chargement valent « tous les cœurs » (aucun appel d'affinité n'est fait dans ce cas) ; la plateforme ne surcharge que les priorités du rendu (temps critique) et du thread de commandes graphiques (la plus haute). Aucune classe de qualité de service, aucun choix de cœurs de performance ou d'efficacité n'est exprimé. Placement par le système : source non lisible (l'ordonnanceur d'Apple est fermé et sa documentation ne décrit pas ce cas) ; des ingénieurs tiers (forum d'une bibliothèque audio, 2022) ont mesuré sur puce Apple qu'une priorité POSIX basse (jusqu'à environ 4) cantonne le thread aux cœurs d'efficacité et qu'au-delà de 5 il se répartit sur tous les cœurs, performance d'abord. Toutes les priorités du moteur lu (20 à 47) tombent dans la seconde zone : aucun thread d'E/S ou de chargement n'est cantonné aux cœurs d'efficacité par sa priorité. Le reste `[à vérifier : banc sur machine ; mesure tierce non reproduite ici]`.
6. **Format de la table d'un conteneur.** L'en-tête du fichier de table porte : un nombre magique, une version, le nombre d'entrées (chunks), le nombre d'entrées de la table des blocs compressés, la taille de bloc, le nombre de méthodes de compression nommées (une table de noms de 32 octets chacun), la taille de l'index de répertoire, le nombre de partitions et leur taille maximale, l'identifiant du conteneur, l'identifiant de la clé, des drapeaux (compressé, chiffré, signé, indexé, à la demande), les graines de la table de hachage parfait. Le corps contient, dans l'ordre : les identifiants de chunks (12 octets chacun), les décalages et longueurs (5 octets + 5 octets chacun), les graines du hachage parfait et la liste des chunks qui y échappent, la table des blocs, les noms de méthodes, les signatures (si signé), l'index de répertoire, les métadonnées de chunk (empreinte du contenu, drapeaux « compressé » et « mappable en mémoire »). Une entrée de la table des blocs tient 12 octets : décalage sur 40 bits (un conteneur ne dépasse donc pas 1 Tio par partition), taille compressée sur 24 bits, taille non compressée sur 24 bits, index de méthode sur 8 bits (au plus 255 méthodes). La recherche d'un chunk par identifiant utilise un hachage parfait (actif par défaut), sans comparaison de chaînes. Le conteneur se découpe en partitions de taille maximale réglable.
7. **Disposition des données.** Les paquets sont rangés dans l'ordre d'ouverture enregistré lors d'une partie de test (listes d'ordre avec priorités), regroupés en grappes selon leurs dépendances ; sans liste, un repli par ordre alphabétique existe en option. Le but est que le chargement d'un niveau lise des zones contiguës. L'alignement d'un chunk sur 64 Kio n'est pas systématique : l'outil insère du remplissage seulement pour éviter qu'un chunk franchisse une frontière de 64 Kio (que le chunk soit compressé ou non). Les chunks destinés au mappage mémoire sont alignés sur 16 Kio par défaut (la taille de page des puces Apple).

### 4.7 Le chargeur d'éditeur, à partir de fichiers non cuits (complété le 2026-12-18)

Lu dans le lecteur de paquet par fichier. Ce chemin sert dans l'éditeur et dans les outils ; il n'est pas celui du jeu livré.

1. **Un lecteur par fichier.** Chaque paquet non cuit a son propre lecteur. Il avance par une machine à états sous limite de temps (ouvrir l'archive, lire l'en-tête, les noms, les imports, les exports, les dépendances) et rend la main à l'appelant quand le temps manque.
2. **Lecture.** Si les données cuites ne sont pas exigées, le lecteur de fichier générique est choisi (le code le dit plus rapide dans l'éditeur que le lecteur asynchrone). L'en-tête est préchargé par une lecture de 32 Kio. Chaque objet se charge à la demande : au moment où on en a besoin, le lecteur se place au début des données de l'objet, précharge cette zone et la désérialise (le lecteur asynchrone, lui, précharge sous limite de temps).
3. **Dépendances.** Aucune clôture n'est connue d'avance. Un import se vérifie quand on le rencontre : le lecteur charge alors le paquet importé de façon imbriquée, cherche une redirection si l'objet manque, et remplace par un objet de remplacement les imports qui créeraient une boucle de chargement.
4. **Format.** Propriétés avec étiquettes (nom et type) ; un fichier peut aussi être au format texte. Les mips des textures non cuites viennent du cache de données dérivées, par un fournisseur de mips distinct du fournisseur d'E/S.
5. **Pour le design.** Ce chemin explique plusieurs choix lourds du chemin cuit : vidage global avant ramasse-miettes, rechargement par destruction et remplacement, deux formats de propriétés. Dans le cas du jeu cuit, aucun de ces coûts n'a de raison d'être.

### 4.8 Contenu à la demande : le backend par téléchargement (complété le 2026-12-18)

Lu dans le module expérimental de contenu à la demande. Il s'ajoute au répartiteur d'E/S comme un second backend ; le chargeur ne sait pas d'où viennent les octets.

1. **Principe.** Les chunks d'un conteneur marqué « à la demande » ne sont pas sur le disque. Leur requête devient une requête HTTP par plage vers un point de distribution. Un cache disque et un cache d'installation (rangé par contenu, avec journal et quota lu dans la configuration du projet) gardent des chunks entre deux sessions. Un installeur télécharge d'avance une liste de chunks.
2. **Fusion de plages.** Des requêtes voisines d'un même fichier se fusionnent en une plage de 4 096 Kio au plus, si le trou entre deux requêtes ne dépasse pas 128 Kio (valeurs du code). La taille minimale d'un chunk pour réclamer une plage partielle vaut 128 Kio (valeur du code).
3. **Concurrence.** 4 connexions ouvertes et 8 requêtes lancées à la fois en tout (valeurs du code) ; délai de 10 s par requête, délai d'échec des attentes infinies de 4 s ; nombre d'essais par défaut : un par adresse d'hôte fournie ; débit non limité par défaut ; thread du backend créé « au-dessus de la normale ».
4. **Reprise.** Jusqu'à cinq essais sur les points d'accès distribués (valeur du code) ; un échantillon d'erreurs par hôte écarte un hôte qui échoue trop ; l'attente avant de se reconnecter à un point d'accès disponible vaut 3 s (valeur du code).
5. **Annulation et ordre.** Une requête s'annule en vol (réglage actif) ; le tri de service favorise par défaut les requêtes de la partie en cours (streaming) sur celles de l'installeur qui télécharge d'avance.
6. **Pour le design.** Ce backend montre que le contrat du répartiteur (requête par chunk, priorité, annulation, plages fusionnées) suffit pour ajouter une source réseau. Le périmètre du contenu à la demande pour Trillion3D Desktop n'est pas décidé : voir Q-13.

### 4.9 Autres assets servis en continu (complété le 2026-12-18)

- **Maillages à peau.** Même gestionnaire de streaming, même priorisation et mêmes étapes que les maillages statiques : lecture des niveaux de détail, désérialisation sur un thread asynchrone, création de tampons puis remplacement de ressources par lot sur le thread de rendu. En éditeur, le niveau de détail vient du cache de données dérivées.
- **Volumes de texture.** Montée de mips par réallocation complète : un seul tampon temporaire reçoit tous les mips demandés, fusionnés (allocation sur un thread asynchrone) ; puis, sur le thread de rendu, une nouvelle texture volumétrique est créée, les mips partagés y sont copiés côté GPU depuis l'ancienne, les nouveaux mips y sont écrits (à la création si l'interface accepte des données initiales, sinon par mise à jour région par région) et la nouvelle remplace l'ancienne. Le tampon est libéré ensuite ; une annulation le libère aussi.
- **Son.** Le son en continu passe par un cache de morceaux : un morceau fait 256 Kio au plus par défaut (valeur du code), le cache vaut 64 Mio par défaut (valeur de la configuration), les lectures de lecture à l'avance partent en priorité normale et celles qu'exige une lecture en cours en priorité haute. Quand le cache est plein, le plus ancien morceau non retenu est rogné (réglage actif par défaut) ; attendre un chargement n'est pas imposé par défaut.
- **Textures virtuelles.** Hors périmètre ici (spec `texturing-virtuel`). Un réglage de pool pour le streaming par distance de ces textures existe ; sa valeur par défaut est zéro : le streaming vient alors seulement du retour du GPU.
- **Ressources sans composant (gestionnaire expérimental).** Un gestionnaire suit les primitives de rendu, par poignée, à la place des composants. Il est éteint par défaut et déclaré expérimental ; son en-tête dit qu'un chemin de géométrie rapide, créé sans composants, en a besoin. Son interface et son comportement peuvent changer sans préavis : il montre surtout que le suivi par composants est une contrainte de l'architecture, pas un besoin.
- **Géométrie virtualisée.** Valeurs par défaut des pages : pool de streaming de 512 Mo hors pages racines ; 2 048 pages racines au départ, extensible ; 128 pages en attente d'installation et 128 installations par frame ; trois essais par page en échec ; débit non borné ; ajustement de qualité qui baisse au-dessus de 85 % de remplissage du pool et monte en dessous de 70 %, sans passer sous 0,3 ; calcul asynchrone actif. Le détail est dans la spec `geometrie-virtualisee`.

### 4.10 Valeurs par défaut du streaming de textures et de maillages (complété le 2026-12-18)

Origine : code, sauf mention de la configuration de base.

| Réglage (décrit) | Valeur |
|---|---|
| Frames pour visiter toute la population | 5 |
| Mémoire temporaire maximale pendant les montées et les arrêts | 50 Mo |
| Marge de sécurité (configuration) | 5 Mo |
| Pool | calculé : 70 % de la mémoire graphique (configuration, plateformes de bureau et iOS) |
| Pool dédié aux maillages | partagé avec les textures |
| Biais de mip global | 0 ; biais par texture actif |
| Échelle d'un composant caché | 0,5 (un mip de moins) |
| Amplification de vue maximale prise en compte pour un caché | 1,5 |
| Seuil de biais par texture selon l'amplification de vue | 1,5 |
| Amplification du joueur (configuration) | 3,0 |
| Mip minimal résident (configuration) | 7 |
| Texture « tout charger » | éteint |
| Abandon d'un chargement de mip en vol pour un asset détruit | éteint (gestionnaire d'abandons) |
| Niveaux filtrés sous 100 pixels d'écran | actif |
| Composants statiques insérés par frame | 50 |
| Mip minimal pour scinder « visible puis caché » | 10 (512 pixels) |
| Traitement des assets presque sans mips | ne rien faire |
| Priorité de rétention des niveaux de détail de maillage | active |
| Streaming de textures | actif |
| Délai du thread de chargement avant arrêt fatal | 120 s |
| Budget de temps de chargement asynchrone (tick) | 5 ms ; plus 15 ms en chargement prioritaire (configuration) |
| Budget de mise à jour des acteurs de niveau | 5 ms ; granularité d'enregistrement de composants 10 ; de retrait 5 |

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
- **Thread du répartiteur d'E/S** : un seul, priorité au-dessus de la normale (trente-sept sur Apple) ; reçoit les lots, résout les chunks, collecte les requêtes terminées, lance les tâches de décompression, exécute les rappels de complétion (qui libèrent des barrières du chargeur) ; dans un mode sans threads supplémentaires, tout se fait de façon synchrone dans l'appel d'émission.
- **Thread de lecture de fichier** : un second thread, créé par le backend de conteneurs, priorité au-dessus de la normale (trente-sept sur Apple). Il prend la requête suivante dans la file (verrou unique), acquiert un tampon de lecture de 256 Kio parmi 32, lit et signale. Sur Mac, l'implémentation générique exécute dans ce thread une lecture positionnée bloquante, un bloc à la fois, jusqu'à dix essais en cas d'échec. Quand les 32 tampons sont pris (par des blocs qui attendent la décompression), il s'arrête et attend un signal.
- **Tâches de décompression** : pool d'arrière-plan du planificateur de tâches (priorité d'arrière-plan normale quand le pool existe, sinon priorité normale). Le backend de conteneurs ne dispose que de **quatre zones de décompression** (valeur du code, réglable) : au plus quatre blocs sont décompressés en même temps, chacun avec un tampon non compressé qui grandit à la demande. Une tâche fait, dans cet ordre : vérification de signature, déchiffrement, décompression d'un bloc de 64 Kio, copie vers les tampons des requêtes. Quand les quatre zones sont prises, les blocs lus attendent dans une file ; leurs tampons de lecture restent pris. Si le planificateur est saturé, le thread du répartiteur exécute lui-même la tâche (réglage actif par défaut, pour éviter un interblocage sur peu de cœurs). Un décodeur de blocs distinct, à quatre travailleurs et quatre tâches consécutives au plus (valeurs du code), existe dans le répartiteur pour les répartiteurs propres à une plateforme (il n'en existe pas pour Mac). Deux réglages (taille de lot de résolution, aide du thread inactif à la décompression) sont déclarés sans usage trouvé dans le source lu.
- **Tâches de chargement parallèles** (option, désactivée par défaut) : les nœuds « résumé » et « préchargement des exports » peuvent s'exécuter sur des tâches de l'ordonnanceur, sous garde du ramasse-miettes, sauf pour les classes d'une liste d'exclusion (tables de données, blueprints, structures utilisateur…). Un verrou par paquet sérialise les créations et lectures concurrentes ; la contention est tracée.
- **Thread de rendu / RHI** : substitutions de textures et de tampons de maillages, verrous de texture ; le thread asynchrone de streaming et le thread de rendu coopèrent par un verrou et une machine à états par mise à jour.
- **Tâche asynchrone de streaming** : calcul de priorités et de budget, parallélisé par morceaux ; mise à jour de l'état dynamique des assets répartie en paquets parallèles.

**Propriété des données.** Le thread de chargement possède les paquets en cours et leur graphe d'événements. Le thread de jeu ne voit que les objets de la phase 2 (post-initialisation) ; ils passent de la phase 1 à la phase 2 après la désérialisation. Le magasin global d'imports est une table à verrous répartis, lue par tous. Le tampon d'E/S d'un paquet est compté en références et libéré après la désérialisation.

**Ordre dans la frame.** Mise à jour du streaming de textures (une étape par frame), tick de chargement sous budget (finalisation, post-initialisation différée, rappels), tick de niveaux (budget partagé possible), ramasse-miettes incrémental (2 ms par frame). Le budget unifié, quand il est activé, enchaîne chargement puis niveaux et rend le reste au chargement.

**Parallélisme.** Création et désérialisation d'un paquet sur un seul thread (sauf option) ; post-initialisation sur le thread de jeu pour tout ce qui n'est pas déclaré sûr ; lectures et décompression en parallèle ; calcul de streaming en parallèle ; substitutions de ressources sérialisées sur le thread de rendu.

**Particularités Mac.** Aucun répartiteur de plateforme spécifique : le chemin générique est utilisé. Le répartiteur lit par blocs de 256 Kio avec une lecture positionnée bloquante, sans contourner le cache de pages du système (la demande « sans tampon » retombe sur l'ouverture normale ; aucun drapeau de non-mise-en-cache ni de lecture anticipée n'est posé, donc les octets lus restent aussi dans le cache du système), avec un registre de 192 descripteurs virtuels. Le mappage mémoire existe dans la couche fichier mais est désactivé par une propriété de plateforme qui n'est pas surchargée pour Mac, contrairement à Windows, iOS et Android. Le format de propriétés sans étiquettes n'utilise pas le schéma mis en cache hors famille x86 (le gain annoncé par le code est d'environ deux fois pour la lecture de propriétés, hors valeurs non numériques).

## 7. Mémoire

**Par paquet** : un objet paquet asynchrone ; deux blocs d'un seul tenant (imports, exports, copie de séquence) ; neuf nœuds d'événements incorporés ; un tableau d'arcs alloué dynamiquement par nœud ayant plusieurs dépendants ; la table des noms construite à la lecture de l'en-tête ; le tampon du chunk complet (en-tête + toutes les données d'exports), alloué par requête, conservé jusqu'à la fin de la désérialisation. Les objets eux-mêmes sont alloués individuellement par le modèle d'objets (un graphe d'objets avec ramasse-miettes) ; chaque objet créé est aussi ajouté à une liste du paquet puis à un magasin global d'imports si exporté publiquement.

**Par requête d'E/S** : requête et lot pris dans des allocateurs par blocs, tampons de lecture de 256 Kio tirés d'un pool de 8 Mo (alignement 4 Kio), tampons de décompression réutilisés dans quatre contextes (le tampon d'un contexte grandit au besoin et ne rétrécit pas) ; un bloc qui chevauche plusieurs lectures brutes est d'abord recopié dans un tampon propre, alloué à la demande ; une copie de bloc par recouvrement quand un bloc compressé chevauche plusieurs blocs bruts ; un cache de blocs désactivé par défaut. Le tampon résultat est copié depuis le bloc décompressé, pas mappé.

**Données volumineuses** : une donnée volumineuse peut être chargée en tas (copie, avec risque de double copie quand le contenu déjà résident est recopié puis libéré), mappée mémoire (non disponible sur Mac par la propriété de plateforme), lue à la demande dans un tampon fourni par l'appelant, ou marquée à usage unique. Le verrouillage synchrone d'une donnée non résidente déclenche une lecture bloquante à priorité haute. Le seuil de taille minimale pour le chargement asynchrone de données volumineuses vaut 131 072 octets (128 Kio) : valeur du code, identique dans la configuration de base livrée ; modifiable par réglage de projet et par console. En revanche, la variable qui le porte n'est lue nulle part ailleurs dans le source : le réglage est déclaré et exposé, sans effet constaté dans cette version, et sa description dans le code est une copie de celle d'un autre réglage. À ne pas reprendre comme comportement.

**Textures et maillages** : le budget est un pool exprimé en octets ; sur Mac par défaut 70 % de la mémoire graphique (partagée avec le CPU sur puce Apple), avec marge et plafond de réserve de 1 Go ; une mémoire temporaire (50 Mo par défaut) borne les montées en cours. Le mip initial est copié en tas puis recopié sur le thread de rendu. Sur Metal, chaque mip streamé passe par un tampon partagé temporaire alloué à chaque montée, sur le thread de rendu, et jamais réemployé (voir 4.3) : le coût d'allocation croît avec le nombre de mips montés par frame.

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
- **CL-11 Assets sans référence connue.** Un asset qu'aucune liaison connue ne cite, et dont le dernier rendu date de moins de 90 s, garde sa taille maximale autorisée (réduite d'un niveau comme un élément caché) ; si ce rendu date de moins de 5 s, il compte aussi comme visible. Passé 90 s sans rendu, il n'est plus protégé (heuristique « références inconnues »). Les deux durées sont des constantes du code, sans réglage.
- **CL-12 Géométrie virtualisée sans E/S moderne.** Si les données de pages sont lues par l'ancien chemin d'E/S (pak), le système émet un avertissement de performance et limite le nombre de requêtes par mise à jour.
- **CL-13 Rechargement.** Il n'existe pas pour le chemin cuit (voir section 12) ; dans l'éditeur, le rechargement détruit le paquet, recharge puis remplace les références, avec un ramasse-miettes et une recherche des référenceurs par lot de paquets.
- **CL-14 Signature sur un bloc de données.** Un écart de signature d'un bloc de données ne fait pas échouer la lecture : un avertissement part, un événement est émis, et le bloc corrompu est décompressé puis copié vers le demandeur. Seul l'en-tête d'un conteneur échoue au montage. Le jeu qui n'écoute pas l'événement ne voit rien.
- **CL-15 Baisse de priorité sans effet.** Baisser la priorité d'une requête déjà en file ne change pas la lecture brute en file : seule une hausse est répercutée. Un demandeur qui a surclassé une requête (par exemple pour un vidage) ne peut pas la rendre à la basse priorité tant qu'elle n'est pas partie.
- **CL-16 Saturation des zones de décompression.** Quand les quatre zones de décompression sont prises, les blocs lus attendent avec leurs tampons de lecture : après 32 blocs en attente, la lecture s'arrête, même si le disque est libre.
- **CL-17 Réglage du saut ou de l'âge.** Régler l'un des deux disjoncteurs de la file de lecture désactive de fait le tri par proximité (saut) ou n'a aucun effet (âge) : voir 4.5, point 4.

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
| Passage complet du streaming sur toutes les textures et tous les maillages, en cycles de sept frames dont cinq tranches | travail inutile quand rien ne change | chaque frame | nombre d'assets × nombre de liaisons (composants, niveaux) |
| Recréation de texture à chaque changement de mip (allocation + copie GPU des mips partagés) | allocation, GPU | chaque montée ou descente | taille de la texture ; pics de mémoire temporaire |
| Double copie des mips initiaux (tas puis texture) | travail inutile | création de texture | nombre et taille de textures |
| File de lecture : verrou unique, insertion et retrait linéaires dans un tableau trié, recherche de la plus ancienne linéaire, réordonnancement complet à chaque hausse de priorité | verrou, travail inutile | chaque lecture et chaque hausse de priorité | nombre de lectures en attente |
| Tampon partagé temporaire alloué par mip à chaque montée sur Metal, puis copie GPU | allocation, GPU | chaque montée de mips | nombre de mips montés ; taille des mips |
| Cycle de calcul du streaming : au moins sept frames entre une vue et la première demande | latence, travail inutile | chaque cycle, même scène immobile | nombre d'assets × nombre de liaisons |
| Empreinte SHA-1 et déchiffrement de chaque bloc brut, en plus de la décompression | thread | chaque bloc d'un conteneur signé ou chiffré | volume lu |
| Quatre zones de décompression seulement | thread, file d'attente | chaque lecture compressée | débit de décompression ; arrête la lecture au-delà de 32 blocs en attente |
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
| `STR-F5` | E/S macOS à profondeur de file unitaire | Une lecture positionnée bloquante de 256 Kio à la fois, dans un thread de lecture unique, sans API asynchrone du système, sans contournement du cache de pages ni lecture anticipée demandée ; 32 tampons de lecture au plus ; registre de 192 descripteurs ; la sortie dépend entièrement du débit de ce thread | Débit et latence limités sur la machine de référence ; priorités et tri par offset n'agissent qu'entre blocs ; octets gardés deux fois (cache du système, tampon) | D13 | haute |
| `STR-F6` | Mappage mémoire indisponible sur Mac | La propriété de plateforme qui autorise la mappage n'est pas vraie pour Mac, alors que la couche fichier l'implémente ; les données volumineuses mappées, le catalogue de conteneur mappé et l'archive de shaders mappée retombent sur la lecture avec copie | Copies et mémoire supplémentaires là où le système aurait pu paginer | D13, D4 | moyenne |
| `STR-F7` | Décompression uniquement par CPU, quatre zones, en tâches d'arrière-plan | Aucun chemin de décompression sur GPU dans le code lu ; le backend de conteneurs ne décompresse que quatre blocs à la fois ; la décompression partage le pool d'arrière-plan avec tout le reste ; un repli exécute les tâches sur le thread du répartiteur si le pool est saturé | Latence et risque de famine ou d'interblocage sur peu de cœurs ; débit plafonné sur beaucoup de cœurs ; la lecture s'arrête quand 32 blocs attendent | D13 | moyenne |
| `STR-F8` | Déchargement subordonné au ramasse-miettes | La mémoire d'un asset n'est rendue qu'après marquage global, destruction incrémentale (2 ms/frame) et nettoyage des tables globales ; pas de ramasse-miettes pendant un chargement asynchrone par défaut ; un vidage peut précéder le ramasse-miettes | Mémoire non déterministe, pics en chargement, saccades à chaque cycle ; les poignées de chargement à la demande gardent des références fortes jusqu'au nettoyage préalable | D1, D15 | haute |
| `STR-F9` | Pas de rechargement à chaud d'un asset cuit | Le rechargement de paquets n'existe que dans l'éditeur, qui détruit le paquet, recharge et remplace les références par recherche des référenceurs ; le chargeur cuit n'a ni rechargement ni remplacement | Itération lente hors éditeur ; le chemin d'éditeur est lourd (ramasse-miettes forcé) | D10 | haute |
| `STR-F10` | Allocations nombreuses sur le chemin de chargement | Blocs mémoire, nœuds et tableaux d'arcs, tampons de lecture par requête, objets individuels, copies de mips | Pression sur l'allocateur, fragmentation ; aucune mesure d'allocation par chargement | D4 | moyenne |
| `STR-F11` | Streaming de textures par recréation de ressource | Chaque changement de mip alloue une nouvelle texture, copie les mips partagés puis remplace ; sur Metal le chemin à création asynchrone et le chemin à résidence partielle sont désactivés ; chaque mip passe par un tampon partagé temporaire, alloué à chaque fois et jamais réemployé, puis copié par le GPU | Pics de mémoire temporaire (budget de 50 Mo à respecter), travail et allocations sur le thread de rendu, latence de plusieurs étapes alternées entre threads | D15, D4 | moyenne |
| `STR-F12` | Travail de streaming refait sans changement | Le cycle de calcul (début de tâche, cinq tranches, application) recommence sans condition : aucune détection d'immobilité des vues ni de la scène ; il coûte au moins sept frames de latence entre une vue et une demande | Coût CPU non nul scène immobile ; latence de réaction d'au moins 58 ms à 120 images par seconde avant toute E/S | D16, D15 | moyenne |
| `STR-F13` | Visibilité du streaming dérivée d'un horodatage de rendu | « Visible » = dessiné depuis la mise à jour précédente ; plus des heuristiques empilées (références inconnues, boost de vue, biais par texture, retenue de 5 s et 90 s) | Latence d'une ou plusieurs frames, comportement difficile à prévoir et à régler, saccades de qualité (flou puis netteté) | D15 | moyenne |
| `STR-F14` | Double copie des mips initiaux | Les mips non streamés sont copiés en tas puis recopiés par verrouillage sur le thread de rendu | Pic de mémoire et temps de création de texture | D4, D13 | basse |
| `STR-F15` | Deux chargeurs et deux formats de propriétés coexistent | Chargeur cuit par conteneurs et chargeur d'éditeur par fichiers ; formats avec et sans étiquettes ; la majorité des étapes existe en double | Complexité, surface de bogues, comportements différents entre éditeur et jeu cuit | hors liste | moyenne |
| `STR-F16` | Réglages globaux et nombreux, dispersés | Budgets de temps, granularités, activations par fichier de configuration, ligne de commande et console ; une description de réglage est copiée d'un autre | Difficile à comprendre et à reproduire ; erreurs silencieuses | hors liste | basse |
| `STR-F17` | File de lecture sans protection effective contre l'inanition | Tri par offset actif ; disjoncteur de saut inversé (la différence d'entiers non signés boucle : régler une valeur annule le tri) ; disjoncteur d'âge dont le seuil est un million de fois trop grand ; aucun balayage circulaire (retour à la plus ancienne quand rien n'est en avant) | Une lecture peut attendre tant que d'autres, de même priorité, arrivent en avant de la tête de lecture ; latence de queue non bornée ; les deux réglages sont inutilisables | hors liste | moyenne |
| `STR-F18` | Threads d'E/S et de chargement sans affinité ni classe de service sur Apple | Masques « tous les cœurs » partout, priorité numérique seule par l'appel POSIX | Le système place les threads seul ; une mesure tierce dit que les priorités du moteur (20 à 47) évitent les seuls cœurs d'efficacité, sans aucune garantie de cœurs de performance | D15 | basse |
| `STR-F19` | Signature de bloc non bloquante | Un écart de SHA-1 sur un bloc de données émet un événement et continue ; aucune action par défaut | Un bloc corrompu ou falsifié atteint la décompression et les données du jeu si le jeu n'écoute pas | hors liste | moyenne |
| `STR-F20` | Structures de la file de lecture à coût linéaire sous verrou unique | Tableau trié avec insertions et retraits décalés, recherche de la plus ancienne par parcours, réordonnancement complet à chaque hausse de priorité, verrou unique entre l'insertion (thread du répartiteur) et le retrait (thread de lecture) | Coût de choix croissant avec les lectures en attente ; contention entre les deux threads | D13 | basse |
| `STR-F21` | Réglages déclarés sans effet | Seuil de taille des données volumineuses, taille de lot de résolution, aide à l'inactivité pour la décompression : déclarés et exposés, sans lecture trouvée | Erreurs silencieuses ; l'utilisateur croit régler quelque chose | hors liste | basse |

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
- **Blocs de 64 Kio, déduplication des lectures de blocs communs**, regroupement de lectures contiguës, tri par offset dans un niveau de priorité (voir 4.5 : les deux protections contre l'inanition existent, éteintes par défaut, et toutes deux inopérantes dans la version lue).
- **Données volumineuses séparées** avec lecture dans un tampon fourni, mappage et usage unique, lecture annulable.
- **Contexte de chargement synchrone** qui restreint le travail aux paquets requis.
- **Table de conteneur compacte** : identifiants de 12 octets, hachage parfait sans comparaison de chaînes, blocs de 12 octets, partitions ; disposition des paquets selon un ordre d'ouverture enregistré pour lire des zones contiguës ; remplissage seulement pour éviter de franchir une frontière de 64 Kio.
- **Compression réglée par type de build** (niveau lent et dense pour la distribution, niveau rapide pour le développement ; bloc gardé non compressé quand le gain est sous 1 024 octets ou 5 %).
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
- **EX-13** Le répartiteur d'E/S sert les requêtes par priorité puis par proximité de lecture, et borne l'attente d'une requête par un délai réglable actif par défaut, dont l'unité et le calcul sont prouvés par un test ; le tri par proximité n'est jamais annulé par un réglage de protection ; la mesure de la latence de queue est un critère de réception (4.5, point 4 : les deux protections de l'app de référence sont inopérantes).
- **EX-14** L'outil de construction des conteneurs expose compression, chiffrement et signature comme réglages déclarés (méthode, taille de bloc, alignement, clés, identifiants) avec défauts ; la méthode par défaut est le meilleur compromis mesuré, pas la plus ancienne.
- **EX-15** Les threads d'E/S et de chargement expriment leur classe de service et, quand la plateforme le permet, leur type de cœur, depuis un réglage ; ce que la plateforme ne permet pas est un défaut, pas une erreur.
- **EX-16** Une baisse de priorité d'une requête non démarrée doit se répercuter sur sa lecture, et une annulation ne doit retirer que les lectures dont personne d'autre n'a besoin (4.5, point 6 ; CL-15).
- **EX-17** Un écart de signature sur un bloc de données doit avoir une action par défaut définie et visible (échec de la requête, ou événement impossible à ignorer) ; il ne doit jamais livrer silencieusement des octets douteux (CL-14).
- **EX-18** Une montée de mips ne doit allouer ni tampon temporaire par mip ni ressource par étape sur le thread de rendu ; le cycle de calcul du streaming doit s'arrêter quand ni la vue ni la scène ne changent, et réagir en moins de sept frames quand elles changent (STR-F11, STR-F12).
- **EX-19** Le nombre de blocs décompressés en parallèle doit suivre le nombre de cœurs lus au démarrage, avec un plancher, sans plafond en dur à quatre (STR-F7).
- **EX-20** Un réglage déclaré doit avoir un effet prouvé par un test ; un réglage sans effet est retiré, jamais livré (STR-F21).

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
- **Q-13** Le chargement de contenu par le réseau (chunks téléchargés, cache d'installation, installation d'avance) est-il dans le périmètre de P4, ou renvoyé à un chantier plus tardif ? Quel contrat d'une source de lecture un tel ajout demande-t-il dès maintenant (requête par chunk, priorité, annulation, plages fusionnées) ? (4.8)

**État des questions au 2026-12-18** (recoupement avec les décisions et les techniques retenues, à confirmer par l'architecte) : Q-1 (bloc de 64 Kio, un codec par bloc), Q-4 (interface de lecture unique, Metal IO avec repli sur la lecture positionnée, codecs LZ4, zstd, GDeflate, sans Oodle) : T-IO-6, T-IO-8, DEC-167 ; la combinaison mesurée reste à trancher par banc. Q-3, Q-7, Q-8 (budget en millisecondes, gestionnaire unique, deux chemins de texture virtuelle) : T-IO-9, DEC-167, DEC-142. Q-5 : T-IO-11. Q-6 : T-IO-10. Q-10 : T-IO-6, DEC-295 (deux états, source et version cuite). Q-12 : DEC-142, DEC-148 (tous les chemins écrits, choisis d'après les capacités lues). Ouvertes : Q-2, Q-9, Q-11, Q-13.

## 15. Limites de cette spec

Lectures du 2026-12-18 : les points `[à vérifier]` de la version du 2026-12-05 sont levés, sauf les deux points qui portent « Reste » ci-dessous.

- **Levés par lecture.**
  - Disjoncteur de saut de la file de lecture : défaut établi par la lecture des types (4.5, point 4).
  - Disjoncteur d'âge : défaut d'unité trouvé en lisant l'horloge d'Apple (4.5, point 4).
  - Détail du changement de priorité : lu (4.5, point 6).
  - Compression d'une livraison : format, méthode, niveaux et seuils lus dans la configuration de base et les scripts de paquetage (4.6, point 1).
  - Chiffrement et signature côté lecture : lus (4.6, points 2 et 3).
  - Construction d'un conteneur : format de la table, alignements et ordre des paquets lus (4.6, points 6 et 7).
  - Chargeur d'éditeur : lu (4.7).
  - Contenu à la demande : lu, valeurs par défaut relevées (4.8).
  - Streaming des maillages à peau, des volumes, du son et gestionnaire expérimental : lus (4.9).
  - Cache de données dérivées : sert, par défaut, dans l'éditeur seulement (la cuisson de références vers ce cache est éteinte par défaut).
  - Réallocation asynchrone de texture sous Metal : lue ; Metal n'a ni création asynchrone, ni résidence partielle, ni ressource réservée (4.3, points 5 et 6).
- **Reste `[à vérifier]` : le placement des threads par le système d'Apple.** Raison : l'ordonnanceur est fermé et sa documentation ne décrit pas ce cas ; seule une mesure tierce a été trouvée et non reproduite (4.6, point 5). Un banc sur la machine de mesure est la seule voie.
- **Reste `[à vérifier]` : le comportement réel de macOS sous le tri par offset** (cache de pages, lecture anticipée du système, effet de 256 Kio synchrones). Raison : aucune lecture de code ne le dit ; seul un banc le dit.
- Le chargeur d'éditeur n'a été lu que dans sa création, sa machine à états, ses chargements d'objets et ses imports ; ni la sauvegarde ni les redirections n'ont été relues.
- Le détail interne des pages de la géométrie virtualisée et des textures virtuelles reste dans leurs specs (`geometrie-virtualisee`, `texturing-virtuel`).
- Les valeurs de contenu à la demande sont celles du code lu ; la configuration d'un projet réel les remplace.
- Renvoi pour le design de la scène (P1) : le chargement d'un niveau sans bloquer la frame (étapes d'ajout au monde, budgets de temps et de nombre d'objets, collecte au retrait) est lu dans `core-modele-objet.md`, section 4.10 ; le format de propriétés étiqueté et ses règles de relecture, section 4.7. Aucune des incertitudes ci-dessus ne touche une décision de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ou de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`.
- Aucune mesure : toutes les valeurs de coût sont des constats de lecture ; les valeurs par défaut citées sont celles du code et de la configuration de base lus, et le texte dit laquelle des deux.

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
| Lire un écart de signature d'un bloc de données | événement | code (délégué) ; journal | non | Aucune action par défaut (CL-14) |
| Régler le contenu à la demande (points d'accès, connexions, requêtes simultanées, plages, délais, essais, limitation de débit, quota du cache, annulation en vol) | réglage | console, configuration du projet, ligne de commande | oui | Défauts en 4.8 |
| Régler le tri de la file de lecture (tri par offset, mémoire de position, disjoncteurs) | réglage | console, ligne de commande | oui | Les deux disjoncteurs sont inopérants (4.5) |
| Régler le pool de tampons de lecture, la taille de lecture, les zones de décompression, la taille du cache de blocs | réglage | console, ligne de commande | oui | Pris à l'initialisation |

Trous à ne pas reproduire : l'essentiel du chargement (demandes, priorités, annulation, suspension) n'est pilotable que par code ; les états de chargement ne sont lisibles que par journaux et profileurs, pas par commande structurée ; le rechargement à chaud n'existe qu'en éditeur ; le streaming est réglable par console mais sans retour structuré.

**Valeurs figées dans le code, sans réglage** (à ne pas figer, règle n°4 du moteur) : les durées de l'heuristique « références inconnues » (5 s et 90 s) ; la structure du cycle de calcul du streaming (une frame de début, un nombre réglable de tranches, une frame d'application : seul le nombre de tranches se règle) ; les dix essais de lecture d'un bloc ; la disposition d'une entrée de la table des blocs d'un conteneur (12 octets, décalage sur 40 bits, tailles sur 24 bits).
