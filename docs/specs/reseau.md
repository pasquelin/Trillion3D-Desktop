# Spec — Réseau de jeu (transport, réplication classique, Iris, prédiction côté client)

| | |
|---|---|
| **Chantier** | P9 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | Engine (pilote réseau, connexions, canaux, réplication de propriétés et d'appels distants, composant de mouvement de personnage), Net/Core, Net/Common, Net/Iris, CoreUObject (types réseau), PacketHandlers, Sockets (survol), OnlineSubsystemUtils (transport IP), Replication Graph, Network Prediction, Mover (survol), Iris (greffon) |
| **Design associé** | `docs/design/reseau.md` |

## 1. Périmètre

Cette spec décrit le réseau de jeu d'Unreal tel que le reste du moteur le vit : le modèle serveur autoritaire, les connexions, les canaux, les paquets et leurs fragments, la fiabilité et l'ordre, la poignée de main, la réplication classique des acteurs (propriétés et appels distants), le Replication Graph, le système Iris, la prédiction côté client (mouvement de personnage, Network Prediction, interpolation), la synchronisation du temps, la bande passante et, en survol, le chiffrement. Elle dit aussi comment le réseau s'appuie sur la réflexion du modèle objet, et ce que cela révèle d'un réseau ajouté après coup (défaut D12).

Hors périmètre, renvoyé aux autres specs : la simulation physique (`physique`) ; la réplication et la prédiction de la physique ne sont portées par aucune spec (voir section 15) ; le monde, ses niveaux et le streaming (`monde`), l'identité, la réflexion et le ramasse-miettes (`core-modele-objet`), l'ordonnancement de la frame (`core-boucle-de-frame`), les tâches et threads (`core-taches-threads`). Le rejeu serveur, le canal vocal, les balises, le voyage transparent et la migration d'hôte ne sont pas lus. Les plateformes non ciblées sont ignorées.

## 2. Rôle du système

Le réseau fait voir le même monde de jeu à plusieurs machines. Ses responsabilités :

1. Établir et fermer des connexions entre un serveur et ses clients, en se protégeant des usurpations d'adresse.
2. Découper l'état et les messages en paquets de taille bornée, les numéroter, détecter les pertes et assurer la fiabilité là où le jeu la demande.
3. Choisir, à chaque tour d'envoi, quels objets répliquer à quelle connexion : pertinence, fréquence, priorité, dormance, budget de bande passante.
4. Détecter et envoyer les changements d'état des objets autoritaires vers leurs copies distantes, avec des conditions par propriété.
5. Transporter les appels de fonctions distantes, fiables ou non, du client vers le serveur, du serveur vers un client ou vers tous.
6. Faire créer, mettre à jour et détruire les copies d'objets côté client, et résoudre les références entre objets.
7. Laisser le joueur local agir sans attendre le serveur : prédire, vérifier, corriger, rejouer.
8. Fournir un temps commun approximatif, de la bande passante mesurée et des outils de diagnostic.

Dépendent de lui : le gameplay (rôles, propriété, appels distants), l'animation et le mouvement (états simulés distants), l'éditeur (lancer plusieurs joueurs), le chargement de niveaux (visibilité de niveau par client).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|---|---|---|
| (pas de terme public) | pilote réseau : instance de réseau pour un monde : possède les connexions, le tour d'envoi, les caches communs. | Un pilote par usage (jeu, rejeu, balise). |
| (pas de terme public) | connexion : lien logique entre le serveur et un client, avec ses séquences, son budget de débit, ses canaux. | Les écrans partagés créent des connexions enfants. |
| (pas de terme public) | canal : flux logique dans une connexion : contrôle, un par acteur répliqué, vocal, fichier. | Numéroté, fiabilité et ordre propres à chaque canal. |
| (pas de terme public) | lot de données d'un canal : message logique écrit dans un canal, fiable ou non. | Peut être fragmenté en parties. |
| (pas de terme public) | paquet : datagramme réellement envoyé, 1024 octets au plus, avec en-tête de séquence et d'acquittements. | Transporte plusieurs lots de données. |
| Réplication de propriétés | Envoi des changements de champs marqués répliqués. | Comparaison avec un état de référence. |
| Condition de réplication | Règle par propriété : initial seulement, propriétaire seulement, simulé seulement… | Évaluée par connexion. |
| Pertinence | Décision « ce client doit-il connaître cet acteur ». | Distance, propriétaire, toujours pertinent, propriétaire seul. |
| Dormance | État où un acteur n'est plus considéré tant qu'il ne change pas. | Déclarée par le code de jeu. |
| Rôle (local / distant) | Autorité, proxy autonome, proxy simulé, aucun. | Le serveur est autorité ; le client du joueur est autonome ; les autres copies sont simulées. |
| Appel distant (RPC) | Fonction appelée ici, exécutée ailleurs. | Fiable ou non fiable, ciblé serveur, client ou diffusion. |
| Replication Graph | Greffon qui remplace la sélection d'acteurs par des listes persistantes (grille spatiale, nœuds). | Optionnel ; pensé pour les très grands nombres d'acteurs. |
| Iris | Nouveau système de réplication : descripteurs d'état, tampons quantifiés, suivi de changements, filtrage et priorité en lots. | Greffon bêta, non activé par défaut ; cohabite avec le système classique. |
| Descripteur d'état | Description d'un état répliqué (membres, sérialiseurs, masque de changement). | Construit à partir des propriétés réfléchies. |
| Quantification | Passage d'une valeur de jeu à une forme compacte, une fois par objet et par frame. | Côté Iris. |
| Compression delta | Envoi des différences par rapport à un état de référence acquitté. | Iris : états de référence communs à plusieurs connexions. |
| Network Prediction | Greffon de prédiction générique : commande d'entrée, état de synchronisation, état auxiliaire, tick de simulation. | Pas fixe ou indépendant. |
| Mover | Composant de mouvement expérimental, successeur annoncé du mouvement de personnage ; s'appuie sur Network Prediction. | Survol. |
| Mouvement de personnage | Composant historique de déplacement avec prédiction intégrée. | Environ 14 000 lignes. |
| (pas de terme public) | coup enregistré : entrée et résultat d'un pas de mouvement conservé côté client pour rejeu. | |

## 4. Flux de bout en bout

### Flux 1 — Une propriété change sur le serveur et apparaît chez un client (réplication classique)

1. **Début de tick du monde (thread de jeu).** Le pilote lit les paquets reçus : connexion par connexion, dispatch des lots vers les canaux ; côté client, les canaux d'acteur appliquent les propriétés reçues et appellent les notifications de réplication ; les appels distants reçus s'exécutent.
2. **Pendant le tick du gameplay.** Le code de jeu modifie une propriété répliquée de l'acteur. Rien n'est envoyé : aucune alerte n'est levée (sauf mode à marquage explicite, voir plus bas).
3. **Fin de tick du monde (thread de jeu), tour d'envoi.** Le pilote prépare les connexions (vue : cible de vue du joueur), puis construit **une liste de considération** unique : tous les acteurs actifs dont l'heure de prochaine mise à jour est atteinte, filtrés (acteur initialisé, niveau visible, pas dormant au démarrage). Chaque acteur retenu reçoit un crochet de pré-réplication.
4. **Pour chaque connexion**, dans l'ordre, sur le même thread : liste de points de vue (connexion + enfants) ; envoi d'une éventuelle correction de mouvement ; **priorisation** : pour chaque acteur considéré, vérification de niveau chargé chez le client et de pertinence quand il n'y a pas encore de canal, filtrage « propriétaire seul », gestion de la dormance, calcul d'une priorité (temps depuis le dernier envoi × priorité de base, modulé par la distance et le sens du regard) ; tri décroissant.
5. **Traitement de la liste triée** tant que la connexion n'est pas saturée : revérification de pertinence au plus une fois par seconde environ pour un acteur déjà connu ; création du canal si besoin ; sinon fermeture du canal d'un acteur plus pertinent depuis plus de 5 secondes (avec une marge aléatoire) ; **réplication de l'acteur**.
6. **Réplication d'un acteur.** Une première fois par trame, les propriétés de l'objet sont comparées à une copie de référence ; les changements forment une liste de changements. Cette liste de changements est **partagée entre les connexions de la même trame** : la comparaison coûteuse n'est pas refaite. Ensuite, par connexion : fusion des listes depuis le dernier envoi, filtrage par conditions, sérialisation des champs, écriture dans un lot du canal. L'acteur, ses composants et ses sous-objets enregistrés passent chacun dans le même lot.
7. **Écriture dans la connexion.** Le lot est découpé en parties s'il dépasse la taille maximale d'un lot ; il est placé dans le tampon du paquet courant ; quand le tampon est plein ou en fin de tour, le paquet part au transport (éventuellement chiffré). Le budget de la connexion (octets par seconde) est débité.
8. **Acquittements.** Chaque paquet porte un numéro et l'historique des paquets reçus de l'autre côté. Un paquet perdu entraîne le renvoi des lots fiables et la reprise des listes de changements non acquittées pour les données non fiables d'état (on renvoie le dernier état, pas l'ancien message).
9. **Réception (client, début du tick suivant).** Le canal retrouve l'acteur (ou le crée à l'ouverture), désérialise les champs, résout les références d'objets (en différé s'ils ne sont pas encore connus), puis appelle les notifications de réplication.

### Flux 2 — Rien ne change, ou le client est saturé

- Acteur à fréquence basse ou dormant : absent de la liste de considération ; seul un test d'heure de prochaine mise à jour est payé pour les acteurs non dormants. Les acteurs dormants par connexion sont sautés dès la priorisation.
- Acteur éligible mais aucune propriété ne change : la comparaison a lieu quand même, sauf en mode à marquage explicite où un acteur sans marque est sauté après quelques vérifications d'indicateurs.
- Connexion saturée (budget épuisé) : le traitement s'arrête à l'acteur courant ; les acteurs pertinents non traités sont marqués pour être considérés à la trame suivante. Une correction de mouvement n'est envoyée qu'une fois par paquet.
- Perte de paquet : voir étape 8.

### Flux 3 — Le même changement avec Iris

1. **Le gameplay modifie l'état.** Un objet répliqué par Iris signale son changement par marquage (poussé) ou est sondé selon sa fréquence ; les objets dormants ne sont pas sondés.
2. **Fin de tick, mise à jour d'Iris** (thread de jeu) : appels de démarrage/arrêt de réplication différés exécutés ; mise à jour de la liste d'objets sales ; positions mondiales ; **filtrage** (pertinence par connexion, via une grille spatiale et des groupes, avec hystérésis de quelques trames) ; crochet de pré-réplication des acteurs sales ; **sondage et copie** de l'état des objets sales (réparti en 32 tâches par défaut quand les tâches parallèles sont autorisées) ; calcul des conditions ; **quantification** de l'état sale (un seul exemplaire par objet, séquentiel) ; mise à jour des portées par connexion ; propagation des masques de changement à chaque connexion ; **priorisation** par lots (calcul vectoriel, priorité accumulée à chaque trame) ; préparation des états de référence de la compression delta.
3. **Envoi** : un flux de données de réplication par connexion, qui est un canal de la connexion classique. À chaque tour, l'écrivain planifie les objets dont la priorité accumulée dépasse un seuil, trie partiellement les 128 plus prioritaires, écrit des lots d'objets jusqu'à remplir le paquet, enregistre dans un registre par paquet ce qu'il a écrit.
4. **Pertes et acquittements.** Le registre permet, en cas de perte, de remettre à « sale » exactement les membres perdus, avec un bonus de priorité ; il n'y a pas de renvoi du message, seulement du dernier état.
5. **Côté client** : lecture, résolution des références (avec file des références non résolues), copie vers les objets de jeu sur le thread de jeu, notifications de réplication.

### Flux 4 — Un déplacement prédit (mouvement de personnage)

1. Le client calcule son déplacement tout de suite (prédiction), enregistre le coup (entrée, durée, résultat), puis l'envoie au serveur avec horodatage et position estimée ; les coups proches sont combinés ; l'envoi est limité en cadence (environ 60 par seconde, 45 en charge) ; le client joint le coup important précédent pour compenser les pertes.
2. Le serveur rejoue le coup avec l'entrée du client et la durée déduite de l'horodatage, compare sa position à celle du client ; si l'écart dépasse une tolérance (la valeur par défaut 3 est une **distance au carré** : le test compare le produit scalaire de l'écart par lui-même à 3, soit un écart d'environ 1,7 unité de monde, des centimètres dans la convention d'Unreal ; le désaccord de mode de mouvement déclenche aussi une correction), il prépare une **correction** ; sinon il acquitte le bon coup, au plus tous les quelques instants.
3. Le serveur envoie au plus une correction par paquet ; le client l'applique, jette les coups acquittés, **rejoue** les coups restants à partir de la position corrigée, puis lisse visuellement l'écart.
4. Les copies simulées d'un personnage reçoivent la position répliquée et la **lissent** (interpolation linéaire par défaut) sans prédire.

### Flux 5 — Prédiction générique (Network Prediction)

1. À chaque début de tick du monde, le gestionnaire accumule le temps réel et exécute autant de pas fixes (60 par seconde par défaut) que nécessaire ; pour chacun, il produit l'entrée locale, exécute le tick de simulation, et envoie les 6 dernières commandes d'entrée au serveur.
2. À la réception de l'état serveur d'une trame passée, il compare l'état prédit de cette trame à l'état reçu ; en cas d'écart, il **revient en arrière** à la plus ancienne trame fautive et **resimule** toutes les trames jusqu'au présent, pour tous les services concernés en lockstep.
3. Les copies simulées des objets non contrôlés par le joueur ont un niveau de détail réseau parmi trois : interpolé (entre états reçus, avec un tampon de 100 ms ; si le tampon est vide, on garde le dernier état), extrapolé (prévu dans l'énumération mais non implémenté, donc masqué dans l'éditeur) et prédit vers l'avant (le client fait tourner la simulation de la copie en avance, avec des règles de rejeu `[à vérifier]` : le détail du rejeu des copies prédites n'a pas été suivi). **Le défaut est la prédiction vers l'avant**, aussi bien dans la configuration de base du greffon que dans la structure de configuration par simulation. L'interpolation est un choix par simulation ou par réglage de projet ; les simulations à tick indépendant déclarent les niveaux qu'elles supportent (l'interpolation et l'extrapolation y sont admises). Un lissage du tick fixe, désactivé par défaut, peut s'ajouter aux objets simulés localement.
4. Le serveur suggère au client de ralentir ou d'accélérer légèrement sa simulation pour que sa file d'entrées côté serveur reste d'une longueur raisonnable.

### Flux 6 — Ce qu'un objet répliqué porte, et comment ses changements sont connus (lecture ciblée pour le modèle de données, P1)

Ce flux ne suit pas un envoi : il rassemble les propriétés du système qui conditionnent le modèle de données.

1. **Identité réseau.** Chaque objet répliqué a, côté Iris, une poignée réseau faite d'un bit « statique ou dynamique » et d'un numéro de série sur 53 bits ; une valeur paire désigne un objet dynamique, une valeur impaire un objet nommé de façon stable (présent dans le niveau chargé des deux côtés). Les numéros de série ne sont jamais réutilisés : ils sont attribués par un compteur qui croît (un compteur par catégorie ; pour plusieurs serveurs, une partie des bits porte l'identifiant du serveur). Cette poignée circule sur le réseau. À côté, chaque objet reçoit un **indice interne**, petit entier qui sert à adresser des tableaux de bits contigus : il est pris au premier emplacement libre et **est réutilisé**. Entre les deux, une table de correspondance. Un objet détruit reste connu dans une liste « en cours de destruction » tant que la destruction n'est pas acquittée par chaque connexion concernée ; un avertissement est journalisé après 256 mises à jour sans issue (valeur du code, réglable par une variable de console). Le même objet peut être re-répliqué pendant cette attente, sous la même poignée, tant que le réglage qui l'autorise est actif (il l'est par défaut dans le code) ; la description de ce réglage déclare ce cas incomplet côté client et source de problèmes. Le système classique, lui, désigne l'objet par une identité dans un cache de références par pilote, dont la valeur est stable pour les objets nommés et attribuée par le serveur pour les dynamiques.
2. **Autorité.** Seul le serveur crée et détruit les objets dynamiques et leur attribue leur identité ; le client crée sa copie quand le serveur le lui demande et l'attache à l'identité reçue. L'autorité est portée par l'acteur sous forme de rôles (local et distant) ; le système d'envoi n'a pas de notion d'autorité propre.
3. **Ce qui est répliqué.** Une propriété l'est parce que sa déclaration la marque, avec une condition de cycle de vie ; le descripteur d'état d'Iris est construit une fois par type à partir de ces déclarations. Les objets se rangent en objets racines et en sous-objets (composants, objets rattachés) : un sous-objet suit la condition et la pertinence de sa racine, et, selon le réglage de l'émetteur, la destruction d'une racine détruit tous ses sous-objets en un seul geste côté client. L'ordre d'envoi d'un sous-objet par rapport à son parent (avant ou après) est choisi à l'enregistrement. Deux objets peuvent en outre être liés de deux manières : **dépendance d'envoi** (l'objet dépendant est envoyé quand son parent l'est, ou seul ; le code ne donne aucune garantie de même paquet [à vérifier : placement réel des deux objets dans les paquets]) et **dépendance de création** (l'enfant n'est créé chez le client qu'après son parent, et n'est jamais pertinent sans lui).
4. **Détection de ce qui a changé, côté Iris.** L'état d'un objet est découpé en membres ; un masque de changement, avec un bit par membre, dit lesquels ont changé. Trois sources l'alimentent : le **marquage explicite** (le code de jeu signale qu'une propriété a changé : un bit de l'objet est levé dans un suivi global partagé entre systèmes de réplication, puis recopié dans la liste des objets sales de la trame), le **sondage** (le système compare l'état courant de l'objet de jeu à la copie qu'il garde), et la **mise à jour forcée** (liste à part). Un objet dont toutes les propriétés sont en marquage explicite et qui n'est ni sale, ni touché par un ramassage d'objets, est **sauté** : aucun sondage. Les autres sont sondés, soit sur tout l'état, soit sur les seules propriétés marquées ; les objets à plusieurs propriétaires sont toujours sondés en entier. Les listes d'objets sales s'accumulent d'une trame à l'autre tant que l'objet n'a pas été effectivement sondé. Le coût d'un marquage est un appel qui lève un bit ; le coût d'un sondage est une comparaison membre par membre, proportionnelle à la taille de l'état et au nombre d'objets non sautés. Le gain réel du marquage explicite n'est pas mesuré [à vérifier : à mesurer] ; la granularité du marquage est la propriété répliquée de premier niveau : un bit par propriété, et une propriété marquée est comparée en entier, membres imbriqués compris (lu dans la comparaison du système classique et dans l'indexation du marquage côté Iris). Le marquage est un choix par propriété : une propriété non déclarée ainsi est toujours tenue pour sale. Plusieurs classes de base du moteur l'emploient ; la part des propriétés répliquées qui le fait n'a pas été comptée [à vérifier : à compter dans le source].
5. **Détection de ce qui a changé, côté classique.** Aucun suivi : à chaque trame et par objet éligible, les propriétés sont comparées à la copie de référence, et la liste de changements obtenue est partagée entre connexions (flux 1, étape 6). Un type de tableau à marquage manuel des éléments existe ; son fonctionnement n'a pas été lu [à vérifier].
6. **Ordre et atomicité, classique.** Tout ce qui est écrit dans un lot d'un canal d'acteur (acteur, composants, sous-objets) est lu puis appliqué ensemble ; un lot peut toutefois être mis en file puis traité plus tard (références en attente de résolution, temps de traitement par trame épuisé), l'ordre des lots d'un même canal restant conservé ; les notifications de réplication ne partent qu'après l'application complète de ce lot, et l'initialisation de l'acteur nouvellement créé (début de jeu) n'arrive qu'après l'application de toutes ses propriétés initiales. Deux acteurs différents n'ont **aucune atomicité** entre eux : leurs canaux sont indépendants, et rien ne garantit qu'un acteur arrive avant l'autre. Les paquets reçus dans le désordre passent par un cache de réordonnancement, actif par défaut, qui attend jusqu'à 3 paquets manquants avant de les traiter comme perdus (valeurs du code de variables de console : activation 1, seuil de déclenchement 1, manquants admis 3).
7. **Ordre et atomicité, Iris.** Le client lit tous les objets d'un paquet, accumule les données de la trame, résout les références, puis applique tout ensemble. Un membre qui contient une référence à un objet encore inconnu est mis de côté : le reste de l'objet s'applique tout de suite, et le membre en attente s'applique plus tard quand la référence se résout, grâce au bit de masque gardé avec la référence. Une mise à jour d'objet n'est donc pas atomique au sens strict. Les objets énormes sont réassemblés avant application. L'ordre entre objets suit la priorité et les dépendances décrites plus haut, jamais un ordre de création global.
8. **Pertinence.** Voir le flux 1 pour le classique et le flux 3 pour Iris : filtrage par connexion, hystérésis de quelques trames, groupes d'objets. Un objet filtré pour une connexion n'a ni priorité ni état d'envoi pour elle ; ses sous-objets suivent sa racine ; un objet dépendant ne peut pas être filtré tant que son parent ne l'est pas.
9. **Positions et grandes coordonnées dans les messages.** La position répliquée d'un acteur est exprimée dans un repère **commun à toutes les machines** (l'origine zéro) : chaque machine, qui peut avoir déplacé sa propre origine locale (voir spec `monde`), convertit à l'envoi et à la réception. Le format de position le plus courant est un entier à pas fixe écrit avec un nombre de bits qui suit la grandeur (un en-tête dit la largeur, puis trois composantes de même largeur) ; trois pas sont disponibles : l'unité (un centimètre, valeur par défaut du code), le dixième et le centième d'unité. Un format historique, gardé en lecture pour les anciennes versions du protocole, bornait le nombre de bits par composante, donc la distance ; le format actuel n'a pas de plafond de distance : il n'applique l'échelle que si elle améliore la précision, et il retombe sur la valeur complète (64 bits par composante si le type est en double précision) quand l'échelle dépasserait 2 puissance 62. Le pas et le niveau de quantification de la position, de la vitesse et de la rotation d'un acteur se règlent par acteur (valeurs par défaut du code : entier pour la position et la vitesse, un octet par composante pour la rotation). Côté Iris, un vecteur sans quantification particulière s'écrit en pleine précision de son type (32 ou 64 bits par composante).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|---|---|---|---|---|
| entrée | Paquets du transport | Sockets / transport IP | Début de tick | Un fil de réception dédié existe mais est désactivé par défaut. |
| sortie | Paquets vers le transport | Transport, composants de traitement de paquets (compression, chiffrement) | Fin de tick | Chaîne de composants ; sortie parallélisable si tous les composants le permettent. |
| entrée | Création, destruction, propriété et rôle d'acteurs | Gameplay / monde | Événementiel | Enregistrement dans les listes de réplication. |
| entrée | Réglages par acteur : fréquence, fréquence minimale, priorité, distance de culling, dormance, toujours pertinent, propriétaire seul | Gameplay | À la conception, modifiable | Défauts lus : 100 Hz, 2 Hz mini, priorité 1, culling 15 000 unités. |
| sortie | Mises à jour de propriétés et notifications de réplication | Gameplay (client) | À chaque réception | Appelées après application complète d'un lot. |
| entrée/sortie | Appels distants | Gameplay | Événementiel | Les appels de diffusion non fiables sont mis en file et envoyés avec la réplication de l'acteur. |
| entrée | Vue du joueur (position, direction, cible de vue) | Contrôleur du joueur | Chaque tour d'envoi | Sert à la pertinence, la priorité, la dormance partielle. |
| sortie | Correction de mouvement, acquittement de coup | Mouvement de personnage | Au plus une fois par paquet | |
| sortie | Métriques et analytique réseau | Outils | Continu | Paquets, octets, saturation, pertes, acteurs répliqués, temps passé. |
| entrée | Temps serveur répliqué | État de partie | Toutes les 0,1 s | Voir section 9. |
| interface | Pont entre Iris et les acteurs | Iris / moteur | Début et fin de réplication | Traduit fréquence, priorité, culling, dormance, filtres. |

Ce que les autres systèmes attendent : un acteur marqué répliqué finit par exister chez les clients pertinents avec le même état ; les appels distants arrivent dans l'ordre pour les fiables ; le joueur contrôlé ne voit jamais son entrée attendre un aller-retour.

## 6. Modèle d'exécution

- **Thread de jeu** : en classique, tout y passe : lecture, application, comparaison, priorisation, sérialisation, écriture, appels distants, tick des connexions. Un seul pilote par monde.
- **Place dans la frame** : la réception a lieu au tout début du tick du monde, avant les fonctions de tick ; l'envoi a lieu après les groupes de tick, avant la fin de frame. Le temps utilisé pour l'envoi est le temps réel non dilaté.
- **Parallélisme classique** : aucun pour la sélection et la sérialisation. La seule parallélisation est dans les composants de paquets en sortie, quand tous la déclarent possible.
- **Parallélisme Iris** (si activé, serveur seulement) : sondage et copie répartis en tâches (32 par défaut, par paquets de 16 mots de bits entrelacés entre tâches pour équilibrer) ; **tick des connexions en tâches parallèles**, une tâche par connexion, au-delà d'un seuil de nombre de connexions, avec un verrou partagé sur certaines statistiques du pilote. Restent séquentiels : filtrage, calcul des conditions, quantification, mise à jour des portées, priorisation, crochets de pré-réplication, appels de démarrage/arrêt.
- **Iris et la connexion classique** : Iris n'a pas son propre transport ; son flux de données est un canal dans la connexion. Le pilote peut basculer entre classique et Iris selon ce que le pair annonce à la poignée de main (mise à niveau en cours de connexion).
- **Propriété des données** : l'état de comparaison classique appartient au canal de chaque connexion et à un gestionnaire de listes de changements partagé par objet ; l'état quantifié d'Iris appartient à un tampon interne par objet, partagé par toutes les connexions, plus un écrivain par connexion.
- **Prédiction** : tout sur le thread de jeu ; le rejeu se fait dans le tick (mouvement de personnage) ou en début de tick du monde (Network Prediction).
- **Transactions** : une variante de réplication transactionnelle existe (code conditionnel, expérimental) ; non lue en détail.

## 7. Mémoire

- **Classique** : une copie de référence (ombre) par objet répliqué, plus un historique de listes de changements (64 entrées) par objet côté serveur et un historique par connexion et par objet (32 entrées) ; un objet répliqué à N connexions porte donc N états d'envoi. Un répliqueur par objet et par canal ; un canal par acteur et par connexion (jusqu'à 32 767 canaux par connexion).
- **Par trame** : les listes de priorité sont allouées dans une pile temporaire par connexion et par trame ; une liste de considération est allouée puis libérée ; chaque réplication d'acteur écrit d'abord dans des tampons temporaires (dont un de 8192 bits pour les propriétés) avant la copie dans le lot.
- **Par paquet** : un tampon de bits ; les lots fiables non acquittés sont conservés jusqu'à l'acquittement (tampon de 512 lots).
- **Iris** : listes d'objets en tableaux de bits de 65 536 entrées par défaut (croissance par 16 384), tampons d'état préalloués par morceaux ; un tampon d'état quantifié par objet ; un registre d'enregistrements par paquet et par connexion ; 2 états de référence au plus par objet pour la compression delta, sur 2 048 objets par défaut. Les descripteurs d'état et les protocoles sont partagés entre instances d'un même type.
- **Indirections** : acteur → composants → sous-objets enregistrés → répliqueur → disposition de réplication → état d'ombre ; côté Iris, accès par indices internes contigus plutôt que par pointeurs, ce qui donne des parcours en tableaux de bits.
- **Références d'objets** : un cache d'identités réseau (ou de poignées de référence côté Iris) par pilote ; des identités stables pour les objets nommés de façon stable, dynamiques pour les autres.

## 8. Invariants

- INV-1. Le serveur est la seule autorité sur l'état répliqué : une copie cliente n'envoie jamais d'état d'acteur autoritaire, seulement des appels distants ou des entrées.
- INV-2. Un paquet n'excède pas 1024 octets, en-têtes de connexion et de composants compris ; un lot plus gros est fragmenté.
- INV-3. Les lots fiables d'un même canal arrivent dans l'ordre et sans perte ; au-delà de 512 en attente d'acquittement, la connexion est fermée.
- INV-4. Les données d'état non fiables ne sont jamais renvoyées telles quelles : c'est l'état courant qui est renvoyé.
- INV-5. Une propriété n'est envoyée à une connexion que si sa condition le permet pour cette connexion à cet instant.
- INV-6. Le numéro de séquence d'un paquet est sur 14 bits avec un historique d'acquittement de 256 : une fenêtre pleine suspend l'envoi.
- INV-7. Un acteur ne peut pas être répliqué pendant qu'il est déjà en train de l'être ; un appel distant appelé pendant la réplication de ses propriétés est refusé.
- INV-8. Une connexion non vue depuis le délai de connexion (60 s par défaut, 2 s en fermeture) est fermée.
- INV-9. Le client d'un joueur est autonome pour ses propres acteurs ; il peut contredire temporairement le serveur sur son mouvement, jamais durablement : toute divergence au-delà de la tolérance est corrigée par le serveur.
- INV-10. Une correction de mouvement n'est jamais empilée : une par paquet au plus.

## 9. Cas limites et pièges

- CL-1. **Acteur pertinent mais non traité faute de budget.** UE le marque « à considérer à la trame suivante ». Piège : sous charge soutenue, les acteurs de faible priorité peuvent ne jamais passer ; la priorité grandit avec le temps depuis le dernier envoi, ce qui limite la famine sans la supprimer.
- CL-2. **Acteur qui quitte la pertinence.** Son canal reste ouvert 5 secondes avant fermeture ; les appels fiables de diffusion peuvent encore l'atteindre. Piège : les appels de diffusion non fiables ne l'atteignent plus, d'où des états client incohérents pendant la période.
- CL-3. **Premier envoi d'un acteur.** Le premier lot est fiable, l'acteur est créé chez le client à sa réception ; en attendant l'acquittement d'ouverture, certaines propriétés non fiables sont rafraîchies. Piège : un appel distant sur un acteur dont le canal n'est pas encore ouvert force une réplication immédiate de l'acteur.
- CL-4. **Lot énorme.** Au-delà de 8 parties fragmentées, le lot devient fiable et la réplication du canal est suspendue jusqu'à acquittement ; au-delà d'une taille maximale cumulée (64 kio par défaut), le lot est refusé. Piège : une grosse mise à jour gèle l'acteur.
- CL-5. **Références d'objets non encore connus.** Le client range la propriété en « non résolue » et la ré-évalue à chaque nouvel import ; un parcours des réplicateurs concernés a lieu à chaque tick. Piège : un objet qui n'arrive jamais maintient un coût récurrent.
- CL-6. **Acteur dormant.** Le jeu doit déclarer lui-même quand un acteur peut dormir ; il se réveille par une demande explicite ; une fermeture de canal de dormance garde un état pour reprise. Piège : oublier de réveiller laisse l'état figé chez le client sans erreur ; modifier une propriété d'un acteur dormant sans le réveiller est silencieusement perdu.
- CL-7. **Cadence d'envoi.** Un pilote d'hôte d'écoute peut limiter le nombre de clients servis par trame ; les non servis sont servis la trame suivante. Piège : la variable de report est partagée entre pilotes (note de l'auteur dans le source).
- CL-8. **Appel distant fiable en rafale.** Plus de 512 appels fiables en attente ferme la connexion.
- CL-9. **Temps serveur.** Le client calcule son décalage au serveur à partir d'un temps répliqué toutes les 0,1 s, moyenné ; il ne retranche pas la latence aller. Piège : le temps serveur estimé est en retard d'un demi-aller-retour environ ; ce biais n'est pas corrigé dans la fonction lue.
- CL-10. **Détection d'écart de temps du joueur.** Existe mais est désactivée par défaut : un client qui accélère son horloge n'est pas rappelé à l'ordre sans réglage explicite.
- CL-11. **Collision dans un coup combiné.** Si le coup précédent combiné serait en collision à sa position de départ, la combinaison est refusée ; après un rejeu, le coup en attente est marqué non combinable.
- CL-12. **Correction pendant la chute.** Une tolérance supplémentaire d'autorité client à l'atterrissage existe (désactivée par défaut) pour éviter des corrections visibles.
- CL-13. **Iris et classique ne parlent pas la même langue.** Un client et un serveur qui n'ont pas le même mode se renégocient à la connexion ; un décalage de protocole entre descripteurs est détecté et signalé par message d'erreur au serveur.
- CL-14. **Iris et dormance initiale.** Les acteurs de niveau dormants au départ ne commencent à répliquer que lorsqu'on les réveille.

## 10. Coûts observés

Constats de lecture, pas de mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|---|---|---|---|
| Parcours de la liste d'acteurs actifs et test d'heure de prochaine mise à jour | travail inutile | Chaque trame serveur | Nombre d'acteurs répliqués non dormants |
| Pertinence + priorité + tri par connexion | indirection, travail inutile | Chaque trame et chaque connexion | Acteurs considérés × connexions (tri en n log n par connexion) |
| Comparaison des propriétés à l'état de référence | travail inutile | Par objet et par trame, partagée entre connexions | Nombre de propriétés répliquées, nombre d'objets |
| Fusion des listes de changements et filtrage par condition | indirection | Par objet, par connexion, à chaque envoi | Objets × connexions |
| Sérialisation de chaque objet dans chaque connexion | allocation, travail refait | Par objet, par connexion | Objets × connexions (pas de sérialisation partagée en dehors des appels de diffusion) |
| Tout sur le thread de jeu | thread | Fin de chaque frame | Tout |
| Appels de pré-réplication par acteur considéré | indirection | Par acteur, par tour | Acteurs |
| Parcours des réplicateurs à références non résolues | travail inutile | Chaque tick client | Objets non résolus |
| Sondage des objets Iris non marqués | indirection | Par trame | Objets Iris en mode sondage (fréquence = fréquence de mise à jour) |
| Quantification d'état sale (Iris) | thread | Chaque trame | Objets sales, séquentielle |
| Priorisation Iris | calcul vectoriel | Chaque trame et chaque connexion | Objets sales × connexions (vectorisé) |
| Tick des connexions Iris | thread | Chaque trame | Parallèle par connexion au-delà d'un seuil |
| Rejeu de coups après correction | thread | À chaque correction | Nombre de coups non acquittés (latence × cadence) |
| Resimulation de Network Prediction | thread | À chaque écart | Trames entre l'état fautif et le présent × nombre de simulations |
| Débit client par défaut | I/O | Permanent | 15 000 octets/s par connexion dans le code (10 000 pour un client Internet) ; 100 000 octets/s dans la configuration de base livrée, qui l'emporte |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| `NET-F1` | Le réseau est une couche posée sur le modèle objet | La description de l'état répliqué est la liste des champs réfléchis d'une classe de jeu, avec leurs conditions ; les acteurs, composants et sous-objets sont répliqués comme des objets du graphe ; les rôles et la propriété sont des champs de l'acteur | Le réseau ne peut pas être pensé sans le graphe d'objets ; tout autre modèle d'objets exige un pont complet | D12, D1 | haute |
| `NET-F2` | Trois systèmes de réplication coexistent (classique, Replication Graph, Iris) avec négociation à la connexion | Le pilote porte les trois chemins ; le pont Iris traduit à la volée les réglages d'acteur (fréquence, priorité, culling, dormance) ; l'en-tête du système de conditions d'Iris dit être pour l'essentiel de la compatibilité arrière | Trois jeux de comportements à tester, réglages qui ne se correspondent pas exactement, le meilleur système est bêta | D12 | haute |
| `NET-F3` | Sélection et envoi entièrement sur le thread de jeu en classique | Pertinence, priorité, tri, comparaison, sérialisation, écriture se font sur le thread de jeu, par connexion ; la comparaison seule est partagée | Coût CPU serveur ≈ acteurs × connexions sur un seul cœur ; plafond de joueurs et d'acteurs | D2 | haute |
| `NET-F4` | Parallélisme d'Iris partiel | Sondage et tick de connexion sont en tâches ; filtrage, conditions, quantification, priorisation, appels de pré-réplication et de démarrage restent séquentiels ; verrou partagé sur les statistiques du pilote en phase parallèle | Le gain s'arrête au premier goulot séquentiel ; le sondage reste lié à des objets de jeu non thread-safe | D2 | moyenne |
| `NET-F5` | Allocations dans la boucle d'envoi | Listes de considération et de priorité par trame et par connexion, tampons temporaires par objet, lots temporaires par acteur, ensembles et tableaux par connexion | Pression d'allocation proportionnelle aux acteurs × connexions, par trame | D4 | moyenne |
| `NET-F6` | Travail refait quand rien ne change | Parcours de tous les acteurs actifs à chaque trame, vérification de pertinence au moins une fois par seconde par canal, comparaison de toutes les propriétés sauf marquage explicite ; la dormance est une déclaration manuelle du code de jeu ; le marquage explicite se fait par propriété de premier niveau, une propriété marquée étant comparée en entier (voir flux 6, étape 4) ; son gain réel n'est pas mesuré [à vérifier : à mesurer] | Une scène immobile à beaucoup d'acteurs coûte du CPU serveur ; réduire ce coût exige de la discipline manuelle du gameplay | D16 | haute |
| `NET-F7` | La priorité et la pertinence reposent sur des constantes en unités de monde | Seuils de distance en dur (500, 2000, 3162, 8000 unités), distance de culling par défaut de 15 000 unités, test « devant/derrière » du regard ; la grille spatiale d'Iris demande une taille de cellule à régler | Comportement dépendant de l'échelle du jeu ; pas de notion de coordonnées étendues dans la pertinence | D12 | moyenne |
| `NET-F8` | Paquet de 1024 octets et fiabilité par canal | Limite basse de taille de paquet, en-tête de lot jusqu'à 256 bits, tampon de 512 lots fiables ; fermeture de la connexion en cas de dépassement ; réplication d'un canal suspendue pendant un envoi fragmenté fiable | Les grosses mises à jour gèlent l'acteur ; un abus d'appels fiables coupe le client | hors liste | moyenne |
| `NET-F9` | Quatre modèles de prédiction non unifiés | Mouvement de personnage (prédiction écrite à la main dans un composant de milliers de lignes), Network Prediction (générique, rollback), Mover (expérimental), physique prédite en cours de développement ; chacun a sa propre notion de coup, d'horloge, de correction | Le gameplay choisit un modèle et ne peut pas le combiner aux autres ; le déterminisme n'est garanti par aucun contrat | D12 | haute |
| `NET-F10` | Synchronisation du temps approximative | Temps serveur répliqué comme propriété toutes les 0,1 s et moyenné ; pas de compensation de latence ; détection des écarts d'horloge client désactivée par défaut | Biais de temps d'un demi-aller-retour ; triche sur l'horloge possible sans réglage | hors liste | moyenne |
| `NET-F11` | État global statique partagé entre pilotes | Compteur de report de la limite de clients par trame et plusieurs compteurs globaux statiques, signalés dans le source comme sources de conflits entre pilotes | Interférences entre pilotes simultanés (jeu + rejeu) | hors liste | basse |
| `NET-F12` | Rôle local/distant permuté à la volée | Option de permutation des rôles pendant la réplication d'un acteur et abaissement temporaire de rôle selon le pilote | La valeur d'un champ du modèle objet est modifiée pendant l'écriture pour tromper une condition ; le sens de la valeur dépend du contexte réseau | D12 | basse |
| `NET-F13` | Références d'objets dépendantes de noms | Chemins d'objets et identités réseau avec pending et réimport, tri des « sous-objets de nom stable » ; d'après la lecture, le cache d'Iris doit rester synchronisé à la main avec l'ancien | Le coût et la complexité de la résolution des références ne se voient qu'à l'exécution | D1, D12 | moyenne |
| `NET-F14` | Opérations de réplication transactionnelle expérimentale entrelacée avec le chemin principal | Branches conditionnelles dans la boucle d'envoi | Code ramifié, difficile à tester | hors liste | basse |
| `NET-F15` | Identité et indice interne séparés sans garantie d'atomicité entre objets, et marquage explicite à granularité de propriété | Deux identités par objet (poignée circulant sur le réseau, indice interne recyclé) à garder synchrones ; destruction acquittée par connexion ; aucune atomicité entre objets, seulement des dépendances lâches ; marquage explicite qui se fait par propriété de premier niveau, la part des propriétés qui l'emploient n'étant pas comptée [à vérifier : à compter dans le source] | Les exigences de cohérence entre objets (un véhicule et son conducteur, un objet et ses accessoires) retombent sur le code de jeu ; la détection de changement garde un coût de sondage qui augmente avec le nombre d'objets | D12, D16 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Réplication par comparaison de propriétés réfléchies : choix historique, rendu supportable par le partage de la comparaison et le marquage explicite ; un moteur neuf n'a pas à découvrir les changements en comparant.
- Obligation de réveiller manuellement les objets dormants.
- Deux ou trois systèmes concurrents de sélection d'objets avec des réglages d'acteur qui ne s'appliquent pas partout (le Replication Graph ignore la pertinence et la priorité par acteur).
- Paquets de 1024 octets avec en-têtes de lot larges, par prudence vis-à-vis de l'Internet des années 2000.
- Tolérance d'erreur de position et seuils de distance en constantes magiques.
- Temps serveur propagé comme simple propriété sans estimation de latence.
- Correction du joueur en annulant puis rejouant des actions sur des objets de jeu non déterministes.
- Fermer la connexion lorsqu'un tampon fiable déborde plutôt que de refuser l'appel.
- Un sérialiseur par type de champ, avec un cas particulier pour chaque type de gameplay.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Serveur autoritaire** avec des rôles clairs : autorité, autonome, simulé ; la propriété du joueur sur ses objets ; ces concepts structurent bien les jeux.
- **Conditions de réplication par propriété** (initial, propriétaire, simulé, rejeu…) : peu coûteuses et très utiles.
- **Partage de la comparaison entre connexions** dans une trame, et historique de changements par connexion qui permet de ne renvoyer que ce qui a été perdu.
- **Priorité qui croît avec le temps** + budget de débit par connexion : élégant et robuste sous saturation.
- **Pertinence, hystérésis et dormance** comme leviers de réduction de la charge.
- **Fiabilité à la carte** : état non fiable et recalculé, évènements fiables, ordre des fiables par canal.
- **Poignée de main sans état** côté serveur, avec jeton, contre l'usurpation d'adresse et l'amplification de réflexion.
- **Chiffrement et compression comme chaîne de composants**, interchangeables.
- **Idées d'Iris** : descripteurs d'état partagés par type, état quantifié une fois par objet, masques de changement en tableaux de bits, priorisation vectorielle, compression delta contre un état acquitté, registre par paquet pour réémettre exactement ce qui est perdu, objets énormes séparés des paquets normaux, mode minimal sans connexion.
- **Replication Graph** : listes persistantes plutôt que balayage complet, grille spatiale, dormance par cellule, voie rapide partagée.
- **Prédiction du mouvement** : coups enregistrés, correction légère, rejeu, lissage visuel séparé de l'état simulé ; chemin de combinaison des coups.
- **Network Prediction** : séparation entre le code de gameplay et le réseau (entrée, état de synchronisation, état auxiliaire), tick à pas fixe, rollback groupé, trois niveaux de détail réseau pour les copies simulées (interpolé, prédit vers l'avant par défaut ; extrapolé non implémenté), dilatation douce du temps client.
- **Outillage** : émulation de pertes et de latence, trace réseau par bit, métriques, analytique de saturation.

## 14. Exigences et questions pour le design

### Exigences

- EX-1. Le serveur est seule autorité sur l'état répliqué ; toute divergence d'un client est corrigée.
- EX-2. La description de l'état répliqué d'un composant doit être disponible sans parcourir une hiérarchie d'objets du graphe : elle doit pouvoir servir le réseau, la sauvegarde et l'éditeur.
- EX-3. La découverte des changements ne doit pas dépendre d'une comparaison de tout l'état à chaque trame : un objet immobile coûte quasi rien (D16).
- EX-4. Le coût CPU serveur par connexion doit être indépendant du nombre total d'objets du monde : seuls les objets pertinents et modifiés pour cette connexion sont examinés.
- EX-5. Le travail d'envoi doit pouvoir s'exécuter en parallèle, par connexion et par objet, sans passer par le thread de gameplay au-delà d'un point de synchronisation unique par frame (D2).
- EX-6. Aucune allocation dans la boucle d'envoi chaude : les tampons de priorité, de listes de changements et de lots sont réutilisés (D4).
- EX-7. Conditions par propriété et par connexion au moins aussi riches que : initial seulement, propriétaire seulement, propriétaire exclu, autonome, simulé, rejeu, dynamique.
- EX-8. Fiabilité choisie par message : état non fiable avec réémission du dernier état, évènement fiable ordonné, évènement non fiable ; refus et non fermeture en cas de débordement d'une file fiable.
- EX-9. Budget de débit par connexion, priorité croissante avec le temps écoulé depuis le dernier envoi, bonus pour l'état perdu ; garantie anti-famine.
- EX-10. Pertinence spatiale avec hystérésis, indépendante de l'échelle du monde, compatible avec des coordonnées en double précision et un rendu relatif à la caméra (D12).
- EX-11. Dormance déclarée par le jeu mais également déduite automatiquement de l'absence de changement.
- EX-12. Références entre objets exprimées par une identité stable et générationnelle, résolue en différé, sans balayage récurrent des objets non résolus.
- EX-13. Poignée de main sans état serveur avant validation du client, jeton lié à l'adresse, réponse minimale aux paquets inconnus.
- EX-14. Chiffrement authentifié du transport de bout en bout, optionnel mais disponible en production ; compression en composant.
- EX-15. Taille de paquet et en-têtes dimensionnés pour le réseau actuel ; fragmentation et reprise des gros états sans geler l'objet.
- EX-16. Prédiction du joueur local avec rejeu d'entrées, séparation stricte entre état simulé et état affiché ; pas fixe pour les simulations prédites.
- EX-17. Le comportement des copies simulées d'objets que le joueur local ne contrôle pas est explicite et réglable : on peut savoir, et choisir, par type d'objet et pour l'ensemble du projet, comment leur état affiché est produit entre deux états reçus du serveur. Aucune extrapolation ni aucune anticipation ne se fait en silence. Le défaut du moteur est justifié par une mesure qui met en regard la latence perçue et le coût de calcul et de correction. Les trois niveaux d'Unreal sont décrits dans le flux de prédiction.
- EX-18. Un temps réseau partagé, avec estimation d'aller-retour, utilisé par la prédiction, la détection de triche d'horloge et la gameplay.
- EX-19. Mode sans connexion : un monde à un seul joueur ne paie quasi rien du réseau.
- EX-20. Tout réglage et toute commande listés en section 16 sont pilotables sans interface graphique, et un banc de saturation, de latence et de pertes est reproductible en ligne de commande.
- EX-21. Le réseau est conçu dans l'ECS dès le départ (D12) : les composants à répliquer sont déclarés avec leurs conditions, la détection de changement est un service du monde, pas un module greffé.
- EX-22. Une entité répliquée a une identité réseau qui n'est jamais réutilisée pendant la vie d'une session, et qui ne change pas quand l'entité change d'emplacement en mémoire ; une entité détruite puis recréée n'est jamais confondue avec l'ancienne. L'identité d'une entité présente dans le niveau chargé est la même des deux côtés sans échange.
- EX-23. L'autorité est connaissable pour chaque machine, entité et composant : qui peut créer, détruire et modifier. Elle peut différer d'un composant à l'autre d'une même entité.
- EX-24. Le moteur sait, pour chaque composant répliqué, quels membres le sont et sous quelle condition, sans que cela soit répété ailleurs. Aucun changement d'un membre répliqué n'est perdu parce que le code de jeu a oublié de le signaler.
- EX-25. Chaque destinataire (chaque connexion, la sauvegarde) reçoit exactement ce qui a changé depuis ce qu'il a lui-même reçu, rien d'autre ; rien n'est perdu et rien n'est renvoyé inutilement (D16). Le coût de la détection et la mutualisation de l'information entre usages restent à Q-16.
- EX-26. Le modèle dit ce qui est appliqué d'un bloc chez le client : au minimum les composants d'une même entité ; un ensemble d'entités peut être déclaré devoir arriver ensemble. Un membre dont la référence n'est pas encore résolue n'empêche pas d'appliquer le reste.
- EX-27. La précision d'une position répliquée ne se dégrade pas avec la distance à l'origine du monde, sur toute la plage de position du jeu. La précision de quantification est un réglage (par type d'entité ou par zone), pas une constante. Une position répliquée a le même sens sur toutes les machines, même si l'une d'elles déplace son origine locale.
- EX-28. La pertinence se calcule à partir des seules données du monde de l'entité (position, zone, groupe), sans passer par des objets de jeu.

### Questions

- Q-1. L'état répliqué est-il un sous-ensemble de composants déclaré, ou toute donnée de composant avec exclusions ? Quel est l'impact sur l'éditeur ?
- Q-2. Comment la détection des changements se partage-t-elle avec la détection de changement exigée par D16 pour le rendu et l'éditeur ?
- Q-3. Un seul mécanisme de sélection d'objets (grille, graphe, filtres) ou plusieurs composables ? Qui choisit, le jeu ou le moteur ?
- Q-4. Quelle granularité d'envoi : composant, groupe de composants, entité ? Les sous-objets existent-ils ?
- Q-5. La compression delta contre un état acquitté vaut-elle la mémoire des états de référence au-delà de quelques classes d'objets ?
- Q-6. Quelle unité de temps du réseau : temps réel, trames de simulation à pas fixe, ou les deux ? Le serveur est-il à pas fixe ?
- Q-7. Un seul modèle de prédiction pour tout (personnage, véhicules, physique) ou plusieurs spécialisés ? Quel contrat de déterminisme ?
- Q-8. Combien de coups ou de commandes d'entrée conserver côté client et côté serveur, et que faire quand la file serveur est vide ?
- Q-9. Que doit faire le serveur lorsqu'un joueur est durablement corrigé ou en retard : lui ralentir son horloge, l'ignorer, le déconnecter ?
- Q-10. Comment répliquer un monde partitionné : un client reçoit-il l'état de cellules plutôt que d'acteurs ? Comment cela interagit-il avec la spec `monde` ?
- Q-11. Quel transport : UDP maison, bibliothèque, QUIC ? Quelle gestion de la traversée de NAT et des plateformes ?
- Q-12. Comment exposer la répartition du coût par classe, par propriété et par connexion pour guider les réglages sans outil externe ?
- Q-13. Les rôles local et distant restent-ils des champs de l'entité ou deviennent-ils des informations de connexion ?
- Q-14. Quelle politique de sécurité pour les appels distants : limitation de débit, validation, rejet, par défaut ou sur demande ?
- Q-15. Quel format de position dans les messages : entier à pas fixe de largeur variable (comme ici), relatif à une cellule du monde, ou delta contre l'état acquitté ? Quelle précision réelle exige chaque usage (affichage, tir, collision) ?
- Q-16. Un marquage de changement produit par le stockage coûte-t-il moins qu'un sondage membre par membre, pour des composants de quelques octets ? À partir de quelle taille d'état ?
- Q-17. Le suivi de changement par connexion garde-t-il un historique de versions, ou un seul repère de dernière trame acquittée ?

## 15. Limites de cette spec

- **Non tracés dans un flux, alors qu'annoncés au périmètre** (section 1 et section 2, responsabilité 1) : la poignée de main et le **cycle de vie d'une connexion** (ouverture, jeton, validation du client, acceptation ou refus, fermeture, expiration, reprise). La poignée de main n'apparaît qu'en passant (négociation entre réplication classique et Iris, exigence de jeton) ; aucun flux de bout en bout n'a été suivi. `[à vérifier]`
- **Appels distants sans flux** : seuls des constats isolés existent (file des appels de diffusion non fiables, limite de 512 appels fiables en attente, refus pendant la réplication). Ni l'ordre d'un appel par rapport à la réplication de propriétés, ni sa validation côté serveur, ni la manière dont il est résolu à l'arrivée ne sont tracés. `[à vérifier]`
- **Pertinence et zones du monde** : le lien entre la pertinence (distance, propriétaire, visibilité de niveau par client) et les zones ou cellules du monde n'est décrit ni ici ni dans `monde`. Aucune des deux specs ne dit comment le découpage du monde nourrit ou borne ce qu'un client reçoit.
- **Ces trois manques sont décisifs pour le design** : le choix du transport (la poignée de main, la fermeture et les appels distants en dépendent) et « l'intérêt par zones » du brief de P9 s'appuient sur des comportements non lus. Il faut les lire avant le design P9.
- **Manque : réplication et prédiction de la physique.** Aucune spec ne porte ce sujet : ici, seule l'existence d'un mode de réplication physique par résimulation est relevée ; `physique` ne décrit que l'interface de rembobinage et de resimulation, sans la politique de réplication ni la correction côté client. À lire avant le design de réseau (P9) pour la réplication, et, pour la resimulation, avant le design de physique (P5). `[à vérifier]`
- **Non lus** : rejeu serveur, canal vocal, balises, voyage transparent, migration d'hôte, transports autres qu'IP, services en ligne, cryptographie en détail (composants de chiffrement vus au niveau de leurs paramètres : clé de 256 bits, étiquette de 16 octets).
- **Lus en surface** : la grille interne et les cellules dormantes du Replication Graph ; la file d'entrée côté serveur de Network Prediction (via commentaires) ; Mover (liste des en-têtes) ; la réplication physique par résimulation, signalée « en cours de développement » dans le source (`[à vérifier]`) ; le mode de réplication transactionnelle.
- **Network Prediction, niveaux de détail réseau** : l'énumération, les valeurs par défaut (configuration de base et structure de configuration) et le réglage de projet sont lus ; le comportement exact de la prédiction vers l'avant des copies simulées et des simulations à tick indépendant n'est pas suivi `[à vérifier]`.
- **Provenance des valeurs par défaut de débit et de cadence** : la valeur du code et celle de la configuration de base sont distinguées partout ; la cadence serveur n'a pas de valeur dans le code `[à vérifier]` si un autre chemin l'initialise.
- **Précision des quantifications de position** : levé par la relecture P1. Les appels de mouvement envoient la position au centième d'unité, l'accélération au dixième, et le mouvement répliqué d'un acteur à l'unité par défaut ; le format de position n'a plus de plafond de distance (voir flux 6, étape 9). Reste non lu : le pas utilisé par chaque composant de mouvement hors personnage.
- **Relecture P1 (2026-11-17)** : lues pour les décisions du modèle de données : l'identité réseau (poignée, indice interne, attribution), les sous-objets et les dépendances d'Iris, le suivi des objets sales et le sondage, l'application des données côté client classique et Iris, le format des positions. Non lues, car de P9 : le détail du sérialiseur de chaque type, les tableaux à marquage manuel des éléments, la résolution des références par noms.
- **Valeurs de CPU et de bande passante** : aucune mesure ; seuls des défauts lus.
- **Iris** : lu sur les flux principaux (mise à jour, sondage, écrivain, lecteur, priorisation, filtrage, delta, pont) ; les sérialiseurs par type, les objets énormes en détail et les fragments personnalisés non étudiés un par un.
- **Dépendances vers d'autres specs** : le tick et la place de la frame (`core-boucle-de-frame`), les threads et tâches utilisés par Iris (`core-taches-threads`), la réflexion qui décrit l'état (`core-modele-objet`), la visibilité de niveaux et le streaming (`monde`), la simulation physique (`physique`, hors réplication et prédiction, voir le manque ci-dessus), la surface de commande (`pilotage-et-automatisation`).

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Héberger un serveur, rejoindre un serveur, quitter | action | console, ligne de commande, API de jeu | oui | Par commande d'ouverture de carte avec option d'écoute. |
| Lancer plusieurs joueurs et un serveur dédié en édition | action | éditeur (réglages de lancement), ligne de commande | partiel | Pilotage principal depuis l'éditeur. |
| Débit maximal par client, cadence maximale du serveur, délais de connexion, expiration de pertinence | réglage | fichiers de configuration, variables de console | oui | Valeurs lues : débit client 100 000 octets/s et cadence serveur 30 Hz dans la configuration de base ; dans le code, le débit par défaut est de 15 000 octets/s (10 000 pour un client Internet) et la cadence serveur n'a pas de valeur propre (elle vient de la configuration). |
| Fréquence, priorité, distance de culling, dormance, propriétaire seul, toujours pertinent d'un acteur | réglage | éditeur (propriétés de classe), code | partiel | Pas de commande pour les modifier à chaud en dehors du code. |
| Réveiller un acteur dormant, forcer une mise à jour | action | code de jeu | non | Code seulement. |
| Activer Iris, paramètres d'Iris (tâches, delta, sondage, hystérésis) | réglage | fichiers de configuration, variables de console | oui | Le plugin doit être activé dans le projet. |
| Choisir le Replication Graph | réglage | fichier de configuration (classe de pilote de réplication) | oui | Nœuds et grille en code. |
| Simulation de perte, de latence, de duplication de paquets | réglage | variables de console, configuration | oui | Sert aux bancs. |
| Forcer pertes et corrections de mouvement | réglage | variables de console | oui | Utile pour tester la prédiction. |
| Afficher corrections, statistiques et acteurs répliqués | lecture | console (statistiques, débogage), profileur réseau, trace réseau | partiel | Trace bit-par-bit pilotable en ligne de commande ; affichages à l'écran graphiques. |
| Statistiques de réplication, de saturation et de paquets | lecture | métriques réseau, analytique, fichiers de profil | oui | Export en journaux. |
| Listes d'acteurs et de canaux d'une connexion, liste des connexions | lecture | console, code | partiel | |
| Fermer une connexion, expulser un joueur | action | console, code de jeu | oui | |
| Activer le chiffrement, choisir les composants de paquets | réglage | fichiers de configuration, code (clé) | partiel | Échange de clé applicatif. |
| Réglages de Network Prediction (pas, tampons, interpolation, nombre d'entrées renvoyées) | réglage | éditeur (réglages de projet), variables de console | oui | |
| Forcer une réconciliation, journaliser les réconciliations | action | variables de console | oui | |
| Temps serveur répliqué, fréquence de mise à jour | état, réglage | propriétés de l'état de partie, code | partiel | |
| Niveau de quantification de la position, de la vitesse et de la rotation d'un acteur | réglage | éditeur (propriétés de classe), code | partiel | Par acteur ; défauts du code : entier, entier, un octet par composante. |
| Cache de réordonnancement des paquets (activation, seuil, manquants admis) | réglage | variables de console | oui | Valeurs du code : activé, 1, 3. |
| Détection d'écart d'horloge du joueur | réglage | configuration du gestionnaire réseau | oui | Désactivée par défaut. |
| Appel distant d'un acteur | action | code, Blueprint | non | Aucune commande générique pour envoyer un appel distant ; pas d'inventaire des appels distants exposé. |
| Émission d'événements réseau (connexion, déconnexion, erreur de réseau) | événement | délégués de code | non | Pas de flux d'événements externe. |

Trous à ne pas reproduire : l'inventaire des appels distants et des acteurs répliqués n'est lisible que par outil graphique ou code ; les réglages d'un acteur ne sont modifiables à chaud que par code ; les événements réseau ne sont pas abonnables depuis l'extérieur.
