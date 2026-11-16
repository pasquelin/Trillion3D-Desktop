# Spec — Pilotage et automatisation

| | |
|---|---|
| **Chantier** | P1 (transverse) |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | Core, CoreUObject, Engine, Launch, RHI, NullDrv, Slate, Messaging, EngineMessages, SessionServices, HTTPServer, AutomationController, AutomationWorker, UnrealEd, Blutility, ToolMenus, SlateNullRenderer ; greffons : script Python d'éditeur, utilitaires de script d'éditeur, Remote Control (et son interface WebSocket), serveur MCP, registre d'outils, assistant intégré, une vingtaine de greffons de jeux d'outils pour agents, client MCP, serveur de liaison de commandes, contrôleur d'automatisation à distance, boîte à outils utilisateur, messagerie (UDP, TCP) |
| **Design associé** | `docs/design/commandes.md` et `docs/design/reglages.md` |

Cette spec est la référence côté Unreal de la règle « tout est pilotable » (terminal, MCP, UTCP). Elle décrit ce qu'Unreal offre pour être piloté sans interface graphique, et surtout où cela s'arrête. Elle ne propose aucune architecture : les exigences et les questions pour le design sont en section 14.

## 1. Périmètre

Couvert : les moyens de piloter Unreal par programme.

- La console : commandes, variables, enregistrement, priorités des sources de valeur, aide, découverte, thread d'exécution, forme des sorties.
- La ligne de commande, les modes sans fenêtre (rendu nul, serveur dédié, programmes de traitement par lots appelés « commandlets »).
- Les fonctions qu'une commande textuelle peut appeler et leur lien avec la réflexion.
- Le scripting d'éditeur en Python et les bibliothèques d'utilitaires d'éditeur.
- Les API de contrôle à distance (HTTP, WebSocket) et leur sécurité.
- Le cadre d'automatisation et de tests, le bus de messages entre processus, les traces et la télémétrie, les captures d'image.
- Les commandes d'interface de l'éditeur (listes de commandes, raccourcis).
- Les intégrations pour assistants IA et pour le protocole MCP présentes dans cette version.

Laissé à d'autres specs : l'architecture de l'éditeur et les transactions (spec `editeur`), le système de build (`modules-et-build`), la réflexion elle-même (`core-modele-objet`). Les transactions sont citées ici seulement comme propriété d'un canal de pilotage. Le détail des programmes de traitement par lots eux-mêmes (cuisson, localisation, partition du monde) relève des specs de leurs systèmes.

## 2. Rôle du système

Il n'existe pas « un système de pilotage » dans Unreal : il existe une dizaine de canaux apparus à des époques différentes, qui ne partagent ni déclaration, ni schéma, ni permissions. Ensemble, ils servent à :

- lire et régler des paramètres du moteur pendant son exécution ;
- déclencher des actions de développement (statistiques, captures, changements de niveau, tricheries de test) ;
- lancer des traitements hors ligne sans fenêtre (cuisson, import, vérifications) avec un code de sortie ;
- écrire des scripts d'éditeur qui manipulent assets, niveaux et acteurs ;
- exposer des propriétés et des fonctions à un client distant (régie, tablette, outil web) ;
- lancer des suites de tests et en tirer un rapport lisible par machine ;
- relier plusieurs processus (éditeur, jeu, outils) par messages ;
- enregistrer et transmettre des traces de performance ;
- depuis peu, exposer un catalogue d'outils typés à des assistants IA, par un serveur MCP et par un registre d'outils interne.

Le reste du moteur en dépend peu au runtime ; en revanche toute la chaîne de production (intégration continue, cuisson, tests de non-régression, outillage d'équipe) repose sur la console, les programmes de traitement par lots et le cadre de tests.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Console variable (cvar) | Réglage nommé, typé (booléen, entier, flottant, texte), avec une source de valeur prioritaire | Des milliers de réglages [à vérifier : nombre exact] ; le nom est la seule clé |
| Console command | Action nommée, arguments textuels libres, aide en texte libre | Pas de schéma d'arguments |
| (pas de terme public) | fonction d'objet appelable par texte : fonction d'un objet de jeu appelable depuis la console, arguments lus dans une ligne de texte | Liée à la réflexion |
| Commandlet | Programme de traitement par lots : un processus sans fenêtre, un point d'entrée, un code de sortie | Environ 120 dans le moteur et les greffons |
| NullRHI | Mode « rendu nul » : le moteur tourne sans GPU | Aucune image produite |
| Dedicated server | Serveur de jeu sans rendu ni audio | Voir spec réseau |
| Automation Framework | Cadre de tests : déclaration de tests, filtres, contrôleur, rapport | Tourne dans l'éditeur, le jeu, un commandlet ou un programme |
| Python Editor Script | Interpréteur Python intégré à l'éditeur | Greffon bêta, désactivé par défaut |
| Remote Control | Greffon qui expose propriétés et fonctions par HTTP et WebSocket | Principalement conçu pour la production virtuelle |
| Model Context Protocol (MCP) | Protocole JSON-RPC pour exposer des outils à un assistant IA | Version de spécification la plus récente gérée : 2025-11-25 |
| Jeu d'outils | Groupe d'outils typés destinés aux assistants IA | Greffons expérimentaux, éditeur seulement |
| Message Bus | Bus de messages typés, requête-réponse et publication-abonnement, entre threads et processus | Documenté sans authentification |
| Trace / Unreal Insights | Flux binaire d'événements de performance et son outil d'analyse | Piloté par console et par service de sessions |
| UI Command / Slate | Commande d'interface avec nom, contexte, raccourcis, action liée | Non appelable par nom hors interface |
| Transaction | Groupe d'actions annulable dans l'éditeur | Hors périmètre sauf comme propriété d'un canal |

## 4. Flux de bout en bout

### Flux 1 — Une commande console tapée ou différée

1. L'origine est variable : champ de saisie de la console, ligne de commande de démarrage (option de commandes différées, absente des builds de livraison), message distant, appel d'une fonction de script « exécuter commande console », ou fichier de macro.
2. Les commandes de démarrage et les commandes distantes ne s'exécutent pas tout de suite : elles sont ajoutées à une file du moteur. Cette file est vidée sur le thread de jeu, une fois par frame, avant le reste du tick. Si un joueur local existe, la ligne passe par lui ; sinon par le moteur directement. Le résultat est écrit dans le journal global : l'appelant ne reçoit rien.
3. Lorsqu'une ligne arrive par un joueur, elle est d'abord découpée sur le caractère barre verticale en plusieurs commandes. Point important : si ce joueur n'est lié à aucun contrôleur, la boucle ne fait rien et n'écrit aucune erreur. Pour chaque commande reconnue par personne, le texte « commande non reconnue » est ajouté à la sortie.
4. La résolution suit une chaîne ordonnée où le premier qui prend la ligne gagne. Les gestionnaires du moteur passent en premier (traitements spéciaux d'éditeur, de développement, puis de runtime), puis une longue liste de sous-systèmes : outils de débogage, allocateur, réglages système, audio, plateforme, mémoire. Viennent ensuite des commandes codées en dur (statistiques, journal, capture d'écran, scalabilité…), puis seulement le gestionnaire de console, puis le gestionnaire de streaming. Pour une ligne venant d'un joueur, on essaie en plus, dans cet ordre : le monde, l'entrée du joueur, le contrôleur, le pion, l'affichage tête haute, le mode de jeu, le gestionnaire de triche, l'état de jeu, la caméra.
5. Dans le gestionnaire de console : on isole le premier mot, on retire un point d'interrogation final (mode aide), on traite une éventuelle cible « autre plateforme » (valeur d'un réglage telle qu'elle serait sur une autre plateforme, lecture seule). Si le nom désigne une commande, les arguments restants sont découpés en mots et la commande s'exécute ; si c'est un réglage, un argument absent affiche l'état courant, un argument présent l'écrit.
6. L'écriture d'un réglage passe par la source « console », la plus prioritaire de toutes : elle écrase toute valeur issue d'un fichier de configuration, du profil d'appareil, de la ligne de commande ou du code. Un réglage en lecture seule refuse l'écriture avec un message texte.
7. L'effet : le réglage change ; ceux qui sont marqués sûrs pour le thread de rendu sont propagés au thread de rendu par une file ordonnée avec les commandes de rendu, les autres sont écrits tout de suite ; les « observateurs » enregistrés sont notifiés une fois par frame (pas une fois par changement). L'appelant reçoit une ligne de texte avec la valeur finale.

Le résultat d'ensemble : une commande peut être reconnue, ignorée sans bruit, ou échouer avec un texte ; aucun code d'erreur, aucune valeur typée.

### Flux 2 — Un script Python lancé sans fenêtre

1. Le lancement se fait soit par un programme de traitement par lots dédié au script (processus sans fenêtre, quitte avec un code de sortie 0 ou -1), soit par une option de démarrage de l'éditeur complet (le script s'exécute sur le thread de jeu quand l'interpréteur est prêt ; une option rend les erreurs fatales).
2. Le greffon force l'activation de Python, joue les scripts de démarrage, puis exécute la commande en mode « non surveillé » qui supprime certaines boîtes de dialogue.
3. Le script appelle des types générés automatiquement à partir de la réflexion : tout ce qui est marqué appelable depuis les graphes de scripts visuels ou visible depuis ceux-ci est exposé, sauf exclusion explicite.
4. Les sorties du script (information, avertissement, erreur) sont capturées en liste ; en cas d'exception, une trace texte est renvoyée.
5. Le script quitte l'éditeur lui-même, ou le processus est arrêté de l'extérieur : il n'existe pas de fin de session « propre » imposée.

### Flux 3 — Un appel d'outil par un assistant IA via MCP

1. Un client MCP ouvre une session par une requête d'initialisation HTTP. Le serveur négocie la version (trois versions supportées), renvoie un identifiant de session à reporter dans un en-tête.
2. En mode par défaut (« recherche d'outils »), le client ne voit que trois outils : lister les jeux d'outils, décrire un jeu d'outils (schéma complet), appeler un outil par nom de jeu d'outils et nom d'outil. En mode alternatif, chaque outil est enregistré comme outil MCP natif. Une notification de changement de liste est diffusée aux sessions ayant un flux d'événements ouvert, au tick suivant.
3. L'appel d'un outil passe par le registre d'outils : le nom « jeu.outil » est coupé, le jeu d'outils trouvé (sinon erreur « introuvable »), les motifs de blocage et d'autorisation vérifiés, le JSON des arguments converti vers les paramètres typés de la fonction réfléchie (champs requis vérifiés, valeurs par défaut du schéma appliquées).
4. La fonction s'exécute sur le thread de jeu. Les exceptions des scripts visuels sont capturées en texte. Le résultat est sérialisé en JSON puis renvoyé comme un bloc de texte MCP.
5. Si le client a demandé un jeton de progression, la réponse devient un flux d'événements avec des notifications de progression ; sinon une seule réponse JSON. Le client peut annuler une requête en cours.
6. Aucune transaction n'enveloppe l'appel dans ce chemin : annuler l'effet est à la charge de l'outil ou du client.

### Flux 4 (chemin « rien ne change » et chemin d'erreur) — Appel HTTP distant vers un objet

1. Un client envoie une requête HTTP de type PUT au greffon de contrôle à distance pour changer une propriété d'un objet désigné par son chemin.
2. Les contrôles : adresse du client dans la liste autorisée, si et seulement si la restriction d'accès est activée (elle ne l'est pas par défaut) ; mot de passe haché, seulement dans le même cas ; l'objet ne doit pas être la bibliothèque Python ni les réglages du greffon.
3. Pour une fonction : elle doit figurer dans une liste blanche, sauf si « tout autoriser » est coché. L'exécution de commandes console et de Python à distance a chacune un interrupteur séparé, éteint par défaut.
4. L'application sur le thread de jeu : sans demande explicite de transaction, la modification n'est pas annulable.
5. Si le contrôle échoue : un code HTTP d'erreur et un corps texte. Si la valeur est identique : la requête réussit sans événement distinct [à vérifier].

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Ligne de texte de console | Console intégrée, tube nommé (Windows), message distant, script, HTTP | À la demande | Résultat : booléen « reconnu » + texte |
| entrée | Réglage (nom, valeur, source, étiquette) | Fichiers de configuration, profils d'appareil, ligne de commande, code, console | Démarrage et à la demande | Seize niveaux de priorité |
| entrée | Arguments de ligne de commande | Lanceur, CI | Démarrage | Pas de manuel, pas de validation centrale ; chaque module lit les siens |
| sortie | Code de sortie du processus | CI | Fin du processus | Programmes de traitement par lots et tests : 0 ou valeur choisie ; sinon -1 si une erreur critique a été posée |
| sortie | Journal texte (fichier, sortie standard, console) | Humain, scripts de CI | Continu | Format texte ; journalisation structurée existe mais n'est pas le format de sortie standard |
| entrée/sortie | Appels de fonctions réfléchies avec JSON | Remote Control (HTTP, WebSocket) | À la demande | Aucun schéma publié ; description d'objet à la demande |
| entrée/sortie | Appels d'outils JSON-RPC | Serveur MCP (HTTP, port 8000 par défaut) | À la demande | Schémas JSON ; sorties en bloc de texte |
| entrée | Commandes Python | Greffon Python (console, fichier, option de démarrage, exécution distante) | À la demande | Éditeur seulement |
| entrée/sortie | Messages typés | Bus de messages, services de session, autres processus | Continu | Pas d'authentification native |
| sortie | Rapport d'automatisation (JSON) + code de sortie | CI | Fin de série | Chemin d'export en option |
| sortie | Flux binaire de trace | Fichier ou serveur d'analyse | Continu une fois activé | Piloté par console et par service de sessions |
| sortie | Image (capture de viewport ou d'asset) | Console, Python, outils IA | À la demande | Impossible en rendu nul |
| événement | Changements de propriétés exposées, liste d'outils modifiée, progression d'outil, fin de tests | WebSocket, flux MCP, contrôleur de tests | Variable | Pas de bus d'événements commun |

## 6. Modèle d'exécution

- **Thread de jeu partout.** Les commandes console, les gestionnaires HTTP (le serveur HTTP est tické par le thread de jeu), les appels Python, les outils IA et l'écriture de la plupart des réglages s'exécutent sur le thread de jeu. Plusieurs de ces chemins vérifient explicitement qu'ils y sont. Un appel long bloque donc le frame.
- **Réglages.** L'écriture d'un réglage n'est autorisée que depuis le thread de jeu ; depuis un autre thread la modification est rejetée avec un message. La lecture a trois variantes (jeu, rendu, n'importe quel thread). Les réglages marqués sûrs pour le thread de rendu ont deux copies (une par thread) ; la copie du rendu est mise à jour par une commande de rendu en file, donc avec un retard. L'enregistrement des commandes et réglages est protégé par un verrou et peut se faire depuis n'importe quel thread au démarrage.
- **Asynchrone.** Un outil IA peut renvoyer un résultat futur. Le serveur MCP accepte que le résultat soit fourni depuis n'importe quel thread, mais le ramène sur le thread de jeu avant de répondre. Un cadre d'automatisation distinct a sa machine à états ticke par le thread de jeu ; un outil de simulation d'entrées d'interface évite le pilote d'interface standard parce que celui-ci se bloque quand il est appelé depuis le thread de jeu.
- **Séquentialité.** Les appels d'outils d'un assistant intégré sont traités un par un. Une seule série de tests peut être en file à la fois.
- **Observateurs de réglages** : appelés une seule fois par frame, au premier tick après un changement.
- **Journal** : le routeur de sortie accepte les écritures de tous les threads, avec mise en tampon.
- **Messages** : le bus gère des threads, y compris pour la remise ; les handlers de messages de commandes d'ingénierie ajoutent la commande à la file du thread de jeu.

## 7. Mémoire

- Chaque commande, chaque réglage est un objet alloué une fois à l'enregistrement, indexé par nom dans une table protégée par verrou. Leur nombre se compte en milliers.
- L'historique de priorité d'un réglage (qui l'a posé, à quelle priorité, avec quelle étiquette) est alloué à la demande, la première fois qu'un remplacement l'exige.
- Les commandes console du chemin joueur copient la ligne de texte dans deux tampons alloués par appel.
- Les chemins JSON (HTTP, MCP, outils) allouent un arbre de valeurs par requête, des chaînes pour les schémas, et reconstruisent le schéma complet de tout le catalogue à chaque demande de description [à vérifier pour la mise en cache côté jeux d'outils ; une mise en cache existe côté client MCP].
- Les sessions MCP et les connexions de contrôle à distance sont des objets longue durée sans plafond lu.
- Rien de cela n'est sur un chemin chaud de simulation : le pilotage est conçu comme du développement, pas comme du runtime de jeu. Le coût d'un client connecté et inactif est faible mais non nul (serveurs tickés par le thread de jeu, observateurs d'interface avec un balayage toutes les 100 ms dans l'outil Slate).

## 8. Invariants

- **INV-1** : le nom d'un réglage ou d'une commande est unique dans le registre ; enregistrer deux fois le même nom avec un type différent est fatal, avec le même type est un avertissement.
- **INV-2** : une écriture n'est acceptée que si sa source est au moins aussi prioritaire que celle de la valeur courante ; sinon la valeur est conservée (et l'historique garde la tentative).
- **INV-3** : les réglages en lecture seule ne se modifient pas par la console ; les réglages « triche » ne sont pas actifs sur certaines cibles.
- **INV-4** : sur les cibles de livraison, la chaîne d'exécution de commandes peut être entièrement retirée à la compilation ; les appels échouent alors par une assertion et un signal.
- **INV-5** : un outil IA est une fonction statique explicitement marquée ; les fonctions non marquées ne sont jamais exposées.
- **INV-6** : un outil exposé par le registre porte un nom de la forme « jeu.outil » et un schéma JSON d'entrée.
- **INV-7** : les motifs de blocage l'emportent toujours sur les motifs d'autorisation, aussi bien pour les jeux d'outils que pour les outils.
- **INV-8** : le serveur MCP refuse une requête dont l'en-tête d'origine n'est pas local ; il exige l'identifiant de session sur toute requête autre que l'initialisation.
- **INV-9** : une requête de contrôle à distance ne peut jamais viser les réglages du greffon lui-même.
- **INV-10** : le programme de traitement par lots rend son résultat comme code de sortie du processus.

## 9. Cas limites et pièges

- **CL-1 — Commande sans contrôleur.** Une ligne adressée à un joueur qui n'a pas de contrôleur est silencieusement jetée : ni exécution, ni erreur. En mode sans fenêtre, sans partie, cela donne l'impression que la console « ne répond pas ».
- **CL-2 — Collision de noms entre canaux.** Une même ligne peut viser une commande de la console, une fonction d'objet de jeu appelable par texte, ou une commande codée en dur du moteur. Le premier gestionnaire de la chaîne gagne ; ajouter un gestionnaire plus tôt peut masquer silencieusement les suivants. L'ordre n'est documenté nulle part que dans le code.
- **CL-3 — Commandes différées sans retour.** Une commande de démarrage ou distante est exécutée au frame suivant, sa sortie va dans le journal ; son échec ne remonte à personne. Dans le moteur complet l'option n'existe pas sur les builds de livraison.
- **CL-4 — Fichier de macro.** Chemin relatif imposé sous un dossier de binaires ; exécute chaque ligne sans s'arrêter aux erreurs, sans compteur de succès, sans variables ni conditions.
- **CL-5 — Priorité de la console.** Une valeur posée à la console écrase toute autre source, y compris les surcharges de scalabilité ; il faut retirer explicitement cette valeur pour revenir au comportement normal. Retirer par étiquette existe pour les greffons.
- **CL-6 — Écriture depuis un autre thread.** Rejetée (message) au lieu d'être mise en file ; un script ou un outil qui change un réglage depuis un thread de travail échoue.
- **CL-7 — Fonction d'objet appelable par texte, à arguments texte.** Les arguments sont convertis par l'import de texte de chaque propriété ; le dernier paramètre texte reçoit tout le reste de la ligne. Les valeurs par défaut des paramètres ne fonctionnent qu'en éditeur.
- **CL-8 — Rendu nul.** Le moteur démarre sans GPU, sans fenêtre de rendu, mais : aucune capture d'image n'est possible, les tests qui exigent un vrai RHI sont ignorés, les commandes qui dépendent d'une vue (statistiques d'écran, captures) n'ont rien à produire. Les programmes de traitement par lots et le serveur dédié passent par défaut en rendu nul ; un programme peut demander explicitement le rendu ou l'audio.
- **CL-9 — Python dans un programme de traitement par lots.** L'option de lancement de script de l'éditeur est refusée dans ce cas (message d'erreur) ; il faut utiliser le programme dédié. Un mode « restrictif » limite les scripts de démarrage à une liste de dossiers autorisés.
- **CL-10 — Python distant.** La découverte se fait par multidiffusion UDP, liée à l'adresse locale avec une durée de vie nulle par défaut (pas de sortie de la machine). L'éditeur se connecte ensuite en TCP à l'adresse que le client lui indique : aucune authentification, aucun secret.
- **CL-11 — Remote Control par défaut.** Le serveur HTTP démarre automatiquement dès que le greffon est actif. L'interface WebSocket et l'interface web se lient à toutes les interfaces réseau par défaut. La restriction d'accès, la liste d'adresses, le mot de passe et la politique d'origine croisée ne sont actifs que si une case est cochée ; sinon l'origine croisée est autorisée pour tous et aucun mot de passe n'est demandé, même si une phrase secrète est configurée. Les phrases secrètes sont stockées sous forme de condensat MD5.
- **CL-12 — Transaction opt-in.** Chaque requête de modification de contrôle à distance doit demander une transaction ; sinon la modification n'est pas annulable. Un mode manuel permet de regrouper plusieurs appels sous un identifiant de transaction.
- **CL-13 — MCP : flux et trames.** Le serveur n'ouvre un flux d'événements que si le client a demandé un jeton de progression ; sinon, la réponse est un JSON simple, parce que le serveur HTTP du moteur ne sait pas faire de transfert par morceaux ; l'écrivain ferme la connexion après le dernier envoi d'un flux. Les clients HTTP/1.1 sensibles à la fin de message auraient sinon attendu une quinzaine de secondes.
- **CL-14 — MCP : conformité aux schémas supposée.** Le serveur ne valide pas les arguments contre le schéma ; c'est la couche des jeux d'outils qui vérifie les champs requis et applique les défauts. Un outil MCP écrit hors jeu d'outils peut donc recevoir n'importe quoi.
- **CL-15 — MCP et transactions.** L'appel d'un outil par le serveur MCP n'ouvre pas de transaction ; seul l'assistant intégré à l'éditeur en ouvre une par conversation, dans un tampon d'annulation dédié qui remplace le global le temps de l'appel.
- **CL-16 — Commandes d'interface.** La liste des commandes d'une interface est lisible par nom et par contexte ; mais l'exécution se fait par la liste de commandes liée au widget actif. Un greffon expérimental contourne l'absence d'appel par nom en réaffectant temporairement une touche secondaire à la commande puis en injectant une frappe dans Slate. Un autre outil simule clics et saisie directement dans Slate.
- **CL-17 — Commande distante par session.** Le service de commandes d'ingénierie compare un nom d'utilisateur écrit dans le message à une liste ; l'appelant choisit lui-même ce nom.
- **CL-18 — Tube nommé.** Le serveur de liaison de console par tube nommé n'existe que sous Windows et seulement dans l'éditeur ; activé par défaut mais piloté par deux réglages.
- **CL-19 — Version de protocole du serveur MCP.** Les clients qui annoncent une version inconnue reçoivent la plus récente du serveur ; l'en-tête de version sur les requêtes suivantes doit correspondre à celle négociée.
- **CL-20 — Capture d'image des outils IA.** L'image est encodée en base64 dans la réponse JSON ; la capture du viewport peut ajouter une grille et des étiquettes d'acteurs pour permettre à un modèle de se repérer.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Chaîne d'exécution de commandes | travail inutile | À chaque ligne tapée ou différée | Nombre de sous-systèmes essayés avant la console, longueur de l'historique de joueurs |
| Recherche d'un réglage par préfixe ou contenu | travail inutile (parcours complet) | Aide, complétion, vidage | Nombre de réglages (milliers) |
| Vidage de la liste des réglages | I/O | Sur demande, avec fichier CSV | Nombre de réglages |
| Notification des observateurs de réglages | travail inutile | Une fois par frame après un changement | Nombre d'observateurs |
| Propagation vers le thread de rendu | indirection | À chaque écriture d'un réglage marqué rendu | Fréquence des écritures |
| Serveur HTTP (contrôle à distance, MCP) | thread de jeu | Chaque tick quand un serveur est lancé | Nombre de connexions ouvertes |
| Appels distants et d'outils | thread de jeu | Chaque appel | Durée de l'appel ; aucune frontière de frame |
| Interpréteur Python | I/O, démarrage | Initialisation (fenêtre de progression visible) | Taille des modules et des scripts de démarrage |
| Génération des types Python | travail inutile, allocation | Démarrage et rechargement | Nombre de types réfléchis |
| Schémas des jeux d'outils | allocation | Chaque description ou liste | Nombre d'outils (270 environ aujourd'hui) |
| Observateurs de l'outil Slate | thread | Balayage toutes les 100 ms par observateur actif | Taille des sous-arbres observés |
| Bus de messages | thread, allocation | Chaque message | Nombre de points d'accès, nombre de processus |
| Traces | I/O, allocation | Tant qu'elles sont activées | Nombre de canaux actifs |
| Démarrage de l'éditeur complet pour un petit script | travail inutile | Chaque lancement sans commandlet | Temps de chargement de l'éditeur |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `AUT-F1` | Aucun modèle unifié entre canaux | Console, fonctions d'objet appelables par texte, programmes de traitement par lots, Python, contrôle à distance, serveur MCP, registre d'outils, tests, bus de messages : chacun a sa déclaration, sa forme d'arguments, ses permissions, ses erreurs | Une même action doit être déclarée plusieurs fois pour être atteignable partout ; la plupart ne le sont qu'à un ou deux endroits | hors liste | haute |
| `AUT-F2` | Console en texte libre sans schéma | Arguments lus comme mots ; aide en chaîne ; résultat = booléen « reconnu » + texte | Une IA ne peut ni découvrir les arguments, ni typer, ni distinguer succès, erreur et ignoré | hors liste | haute |
| `AUT-F3` | Résolution par chaîne ordonnée « premier gagnant » | Une quinzaine de gestionnaires essayés l'un après l'autre, avec l'état du joueur comme paramètre implicite | Collisions silencieuses ; le même texte peut faire autre chose selon qu'un joueur existe | hors liste | moyenne |
| `AUT-F4` | Tout s'exécute sur le thread de jeu, hors frontière de frame | Gestionnaires HTTP, appels Python, outils IA et commandes appelés directement dans le tick | Une action lente bloque le frame ; une commande peut modifier l'état au milieu de la simulation | D2 | haute |
| `AUT-F5` | Aucun retour pour les commandes différées | File vidée au tick, sortie écrite dans le journal global | Les clients distants ne savent pas si leur commande a réussi | hors liste | moyenne |
| `AUT-F6` | Sécurité optionnelle et laxiste par défaut | Contrôle à distance : restriction d'accès éteinte, origine croisée ouverte à tous, liaison à toutes les interfaces pour WebSocket, condensat MD5 ; MCP : seul l'en-tête d'origine est vérifié ; bus de messages : documenté sans authentification, commandes distantes autorisées sur un nom déclaré par l'appelant ; Python distant : aucun secret | Quiconque atteint le port exécute des actions de développement ; la sécurité repose sur le réseau local | hors liste | haute |
| `AUT-F7` | Pas de transaction ni d'essai à blanc par défaut | Transaction à la demande côté HTTP ; aucune côté serveur MCP ; seuls 4 jeux d'outils sur environ 27 en ouvrent ; aucun mode « essai à blanc » sauf bac à sable de fichiers de l'assistant intégré | Une action IA ou distante est difficile à annuler ; aucune prévisualisation de l'effet | hors liste | haute |
| `AUT-F8` | Commandes d'interface non pilotables | Les commandes d'interface sont des objets non réfléchis, liés à des listes de commandes de widgets ; aucune exécution par nom | Une action qui n'existe que par menu ou raccourci est hors d'atteinte ; un greffon la déclenche en simulant une touche | hors liste | haute |
| `AUT-F9` | Codes d'erreur non stables | Booléens, codes de sortie arbitraires (0, -1), exceptions Python en texte, erreurs MCP en texte, codes HTTP ; seul le transport JSON-RPC a des codes numériques | Aucune gestion d'erreur programmable fiable | hors liste | haute |
| `AUT-F10` | Découvrabilité hétérogène | Aide console en texte, vidage CSV ; contrôle à distance : liste des routes sans schéma ; Python : stubs générés ; MCP : schémas JSON, mais seulement pour les outils marqués ; programmes de traitement par lots : texte d'aide | Il faut lire le code ou la documentation pour connaître l'ensemble des actions ; aucune liste complète | hors liste | moyenne |
| `AUT-F11` | Exposition dépendante de la réflexion et de macros | Un outil, une fonction Python, une route distante ne sont atteignables que si la fonction a été marquée dans le code C++ ; le marquage passe par du code généré | Le catalogue suit le code natif, pas les besoins de pilotage ; nécessite compilation pour ajouter une action | D5 | moyenne |
| `AUT-F12` | Rejouabilité faible | Le fichier de macro n'a ni erreurs ni état ; une session d'éditeur ne s'exporte pas en script (non trouvé) ; les identifiants d'objets sont des chemins sensibles à l'état [à vérifier] | Un scénario ne se rejoue pas de façon fiable | hors liste | moyenne |
| `AUT-F13` | Événements éparpillés | Abonnements : WebSocket de contrôle à distance (propriétés exposées), flux MCP (liste d'outils, progression), observateurs de réglages (internes) ; le reste se lit en sondant | Un client doit interroger en boucle (tests, journal, état de l'éditeur) | hors liste | moyenne |
| `AUT-F14` | Disponibilité dépendante du type de build | Commandes retirées à la compilation en livraison ; certaines options n'existent qu'hors livraison ; réglages « triche » absents de certaines cibles | Le pilotage d'un produit livré est impossible ou différent | hors liste | basse |
| `AUT-F15` | Console sans joueur silencieuse | La boucle de lignes du chemin joueur n'agit que si le joueur a un contrôleur | Les clients sans partie croient avoir exécuté | hors liste | moyenne |
| `AUT-F16` | Pilotage IA expérimental, éditeur seulement, hors distribution standard | Greffons marqués expérimentaux, sans redistribution, désactivés par défaut, tous de type éditeur ; ancienne bibliothèque d'outils MCP déclarée dépréciée | Rien du pilotage typé n'existe dans le jeu runtime ; l'état de l'art change d'une version à l'autre | hors liste | moyenne |
| `AUT-F17` | Python : éditeur seulement, démarrage lent, noms Python en collision | Module non cuit, interpréteur initialisé avec fenêtre de progression ; les noms exposés de deux fonctions peuvent coïncider et nécessitent un renommage manuel | Pas de script au runtime ; un éditeur complet est requis pour toute automatisation Python | D10 | moyenne |
| `AUT-F18` | Tube nommé de console propre à une plateforme | Liaison Windows uniquement | Pas d'équivalent sur macOS ou Linux | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Console à texte libre comme interface principale.** Elle date d'un moteur où les développeurs tapaient des commandes ; l'aide, les arguments et la complétion sont du texte et des conventions. La raison est historique ; une IA ou un outil ne peut pas s'en servir sans analyse de texte.
- **Chaîne d'exécution « premier gagnant ».** Chaque sous-système s'est ajouté à la chaîne au fil des années ; l'ordre est un effet de bord de l'histoire.
- **Sécurité par configuration optionnelle.** Le contrôle à distance est né pour des régies en réseau fermé ; les protections sont en option et ouvertes par défaut.
- **Retour par le journal.** Les sorties de commandes se mêlent à un journal global parce que le journal est le seul canal de sortie universel.
- **Exposition par macros de réflexion.** Marquer une fonction dans le code C++ pour l'ouvrir aux scripts, aux outils IA et à la console est un effet de la génération de code ; un moteur neuf n'a pas à relier pilotage et réflexion à l'exécution.
- **Simulation de frappes pour appeler une commande d'interface.** Un contournement de l'absence d'API.
- **Identité déclarative des clients** (nom d'utilisateur écrit dans le message).
- **Trois formes de « sorties » pour les outils IA** : bloc de texte contenant du JSON, valeurs encapsulées dans un objet, image encodée en base64. Elles viennent des contraintes du protocole et de l'outil.
- **Marqueur « triche » comme seule protection** contre les commandes dangereuses.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Sources de valeur hiérarchisées avec historique.** Seize niveaux, de la valeur par défaut à la console, avec étiquette de provenance, retrait par étiquette (utile pour les greffons chargés et déchargés) et affichage de la dernière source ; c'est un excellent modèle de diagnostic (« qui a posé cette valeur ? »).
- **Aide, état et valeur par la même ligne** (interrogation par point d'interrogation, affichage de l'état en l'absence d'argument) et vidage complet, avec filtre et export CSV.
- **Valeur par plateforme sans la changer**, utile pour prévisualiser un autre appareil.
- **Programmes de traitement par lots** : un processus, un point d'entrée, un code de sortie, une description d'usage et de paramètres ; environ 120 d'entre eux montrent que le patron tient la route pour la CI.
- **Le cadre de tests** : contextes d'application (éditeur, client, serveur, commandlet, programme), exigences de fonctionnalités (RHI non nul, utilisateur), priorités, filtres (rapide, moteur, produit, performance, stress, négatif), regroupements, répétition de passes, attentes de messages d'erreur, rapport JSON exportable, code de sortie.
- **Le bus de messages** : requête-réponse et publication-abonnement, portée de messages (thread, processus, réseau), traceur et débogueur visuel.
- **Les traces** : activation, arrêt, pause, marqueurs, régions et canaux par commande ; instantanés ; pilotage à distance par service de sessions ; commandlet de résumé de trace en ligne de commande.
- **Le serveur MCP** (nouveau) : respect du protocole, négociation de version, annulation, progression, notification de changement de liste, pagination, validation des noms, option « recherche d'outils » qui évite d'inonder le modèle de milliers de schémas, génération de la configuration de plusieurs clients IA.
- **Le registre d'outils** : schémas JSON générés depuis la signature, motifs de blocage et d'autorisation (regex ou sous-chaîne), conversion de types spéciaux (couleur, transformation, identifiant, référence d'objet), capture des erreurs de script, conseils de projet et d'utilisateur transmis au modèle, « compétences » d'agent (consignes stockées dans le projet).
- **L'assistant intégré** : transaction par conversation dans un tampon d'annulation séparé, liste des fichiers modifiés, approbation ou rejet (le rejet défait tout), verrouillage de fichiers.
- **Le contrôle à distance** : abonnement WebSocket aux changements de propriétés avec numéro de séquence, appel groupé, transactions explicites pour grouper des appels, liste blanche de fonctions, séparation des interrupteurs Python et console.
- **L'outil Slate de type « Playwright »** : instantané d'accessibilité de l'interface avec références stables, simulation d'entrées, capture ; il montre qu'une interface peut être pilotée comme une page web.
- **Le bac à sable de fichiers** : suivi des changements, persistance ou abandon sélectifs.
- **Le démarrage sans interface** : sélection explicite du mode (commandlet, éditeur, client, serveur) avant l'initialisation des sous-systèmes.

## 14. Exigences et questions pour le design

Exigences (en cohérence avec les PIL de la règle `09-tout-pilotable.md`) :

- **EX-1** : chaque action est déclarée une seule fois, avec nom stable, arguments typés, résultat typé, description, exemples et caractère destructeur. Les surfaces terminal, MCP et manuel pour IA en sont dérivées. Constat : Unreal a au moins dix déclarations indépendantes.
- **EX-2** : tout état observable est lisible par une commande, y compris le journal, les réglages et leur provenance, les captures, les métriques, l'état de l'éditeur et des tests. Constat : Unreal lit surtout par texte ou par l'interface.
- **EX-3** : toute action a un résultat structuré avec code d'erreur stable, message actionnable et distinction succès, échec et « rien à faire ». Une sortie lisible par un humain reste disponible.
- **EX-4** : l'interface graphique n'appelle que des commandes ; aucune action n'existe uniquement par menu, raccourci ou widget. Constat : les commandes d'interface d'Unreal ne sont pas appelables par nom.
- **EX-5** : le moteur et l'éditeur se lancent et se pilotent sans fenêtre et sans GPU ; le mode sans rendu dit ce qui est impossible (captures) au lieu de se taire.
- **EX-6** : les commandes s'appliquent à une frontière de frame définie, ne bloquent pas la simulation, et rendent un résultat à l'appelant même quand elles sont différées.
- **EX-7** : les sources de valeur d'un réglage sont hiérarchisées, tracées, et retirables ; la provenance se lit par commande.
- **EX-8** : les commandes destructrices sont marquées, acceptent un essai à blanc, et passent par une transaction annulable ; les appels de modification d'un client externe sont transactionnels par défaut.
- **EX-9** : transport local par défaut ; l'accès distant exige une authentification et des portées déclarées ; aucune restriction ne dépend d'une case à cocher ; pas d'identité déclarée par l'appelant.
- **EX-10** : événements abonnables (changement de scène, fin de tests, erreur, changement de catalogue, progression) avec numéros de séquence, sur tous les transports qui le permettent.
- **EX-11** : une suite de commandes enregistrée se rejoue avec le même résultat, s'arrête sur erreur sur demande, et une session d'éditeur s'exporte comme suite de commandes.
- **EX-12** : la liste des commandes, leurs schémas et leur documentation s'obtiennent par commande, y compris pour les programmes de traitement par lots.
- **EX-13** : aucun client connecté ne coûte quoi que ce soit au chemin chaud ; ni allocation ajoutée dans les systèmes chauds.
- **EX-14** : un test vérifie la parité des surfaces et l'absence d'action sans commande.
- **EX-15** : un lot de commandes via terminal a un code de sortie qui reflète le résultat.

Questions pour le design (aucune solution proposée) :

- **Q-1** : jusqu'où le modèle de commande doit-il aller pour couvrir à la fois les actions instantanées, les actions longues avec progression et annulation, et les requêtes en flux ?
- **Q-2** : comment une commande exprime-t-elle son moment d'application (début de frame, fin de frame, immédiat sur un thread d'arrière-plan) sans que l'appelant le sache ?
- **Q-3** : quel est le rapport entre commandes, tampons de commandes différées de la simulation et transactions d'éditeur ? Une commande est-elle toujours une transaction ?
- **Q-4** : quelles portées de permission (lecture, écriture, destructeur, système) et quelle authentification pour l'accès distant ?
- **Q-5** : comment gérer le cas où un client externe veut des garanties de transaction sur plusieurs commandes (lot, annulation groupée) ?
- **Q-6** : le programme de traitement par lots de type CI est-il un mode du même binaire, ou un binaire dédié ?
- **Q-7** : faut-il une compatibilité de forme avec les lignes de commande actuelles d'Unreal (syntaxe de variables, options), ou une rupture complète ?
- **Q-8** : quel niveau de découvrabilité pour les actions du runtime d'un jeu livré ?
- **Q-9** : quelle forme pour les événements (flux unique, par abonnement) et quelle garantie de livraison ?
- **Q-10** : comment représenter une référence à une entité de façon stable dans le temps pour une IA (identifiant générationnel, nom, chemin) ?
- **Q-11** : la version de spécification UTCP à viser est à vérifier par le design, documentation à jour ; Unreal n'offre aucune référence sur ce point.
- **Q-12** : comment prévisualiser (essai à blanc) un effet qui dépend de la simulation ?

## 15. Limites de cette spec

- Lu en détail : le gestionnaire de console (enregistrement, priorités, entrée utilisateur, vidage), la chaîne d'exécution du moteur et du joueur, les commandes différées, la ligne de commande de démarrage, le cycle de vie d'un programme de traitement par lots, le choix du rendu nul, l'automatisation en ligne de commande et son rapport, le service de commandes d'ingénierie du bus de messages, le greffon Python (interface, exécution distante, règles d'exposition), le greffon de contrôle à distance (routes, sécurité, WebSocket, transactions), le serveur MCP, le registre d'outils, l'assistant intégré, plusieurs jeux d'outils, le client MCP (en-tête), la liaison de console par tube nommé, la liste de commandes Slate.
- Survolé : le corps du client MCP, les bibliothèques d'utilitaires d'éditeur (en-têtes seulement), les protocoles de fil UDP et TCP du bus de messages (seuls les descripteurs de greffons), le service de contrôle de trace, les commandes de capture d'écran.
- Non lu : les outils de build et de test d'équipe de plus haut niveau (UAT, Gauntlet), les tests fonctionnels dans les niveaux, le pilote d'interface standard (seulement son existence), le détail de la cuisson et des autres programmes de traitement par lots, le protocole de fil complet du contrôle à distance (formats exacts des réponses d'erreur) [à vérifier], l'éventuel export d'une session d'éditeur en script [à vérifier : aucun mécanisme trouvé], le comportement exact quand une requête de modification ne change rien [à vérifier].
- UTCP : aucune occurrence dans cette version. Aucune intégration d'assistant IA hors des greffons expérimentaux cités ; MCP existe côté serveur et côté client.
- **Ce qui manque pour le design `reglages.md`, à lire avant lui** : (1) les profils nommés (réglages de qualité par paliers, profils par appareil) ne sont cités que comme sources de valeurs, dans le flux de priorités, dans les entrées et dans l'inventaire des actions ; leur contenu, leur sélection et leur application ne sont pas décrits ; (2) la hiérarchie des fichiers de configuration (moteur, projet, plateforme, utilisateur) n'est pas décrite : l'ordre de superposition, le fichier qui l'emporte et l'endroit où une écriture atterrit ne sont pas établis ; (3) la spec ne dit pas si un réglage porte des bornes et une description, ni comment ils se déclarent ; (4) le formulaire d'éditeur pour lire et écrire les réglages tient en une ligne de l'inventaire, sans comportement décrit.
- Les transactions et l'éditeur relèvent de la spec `editeur`. La réflexion relève de `core-modele-objet`. Le réseau de jeu relève de sa propre spec.

## 16. Actions et états pilotables

Synthèse par canal d'abord, puis inventaire des actions.

### Synthèse par canal

| Canal | Ce qu'il couvre | Nature des échanges | Découvrabilité | Erreurs | Événements | Sans interface graphique | Permissions | Faiblesse principale |
|-------|-----------------|---------------------|----------------|---------|------------|:---:|-------------|----------------------|
| Console | Milliers de réglages et commandes de développement | Texte libre, retour texte | Aide texte, vidage CSV, complétion en interface | Booléen reconnu + texte | Observateurs internes seulement | partiel | Marqueur « triche », lecture seule ; retiré en livraison | Sans schéma ; chaîne ordonnée ; silence sans joueur |
| Ligne de commande | Mode de démarrage, options, commandes différées | Texte | Aucune liste centrale | Code de sortie | non | oui | Aucune | Options dispersées par module |
| Programmes de traitement par lots (~120) | Cuisson, import, vérifications, scripts | Texte, fichiers | Description d'usage par programme | Code de sortie | non | oui | Aucune | Sans schéma ; pas d'API depuis l'éditeur ouvert |
| Fonctions d'objet appelables par texte | Actions de jeu et de triche | Texte importé par propriété | Aucune hors code | Texte | non | partiel | Marqueur « triche » | Liées à la réflexion ; ordre de résolution |
| Python | Éditeur, assets, niveaux, menus | Appels typés générés | Stubs, aide interne | Exception texte + sorties capturées | non | oui (éditeur lancé) | Mode restrictif de démarrage ; aucune pour l'exécution distante | Éditeur seulement ; GIL ; démarrage lent |
| Bibliothèques d'utilitaires d'éditeur | Assets, niveaux, maillages | Fonctions réfléchies | Via Python et Blueprint | Booléens, null | non | oui | Aucune | Pas de transaction implicite |
| Remote Control (HTTP, WebSocket) | Propriétés, fonctions, assets, préréglages | JSON | Liste des routes ; description d'objet | HTTP + texte | WebSocket (propriétés exposées) | oui | Optionnelle (adresses, phrase secrète, liste blanche) | Ouvert par défaut ; transaction opt-in |
| Serveur MCP | Outils des jeux d'outils | JSON-RPC, schémas JSON | Liste et description d'outils, pagination | Codes JSON-RPC + texte | liste modifiée, progression | oui (éditeur lancé) | Origine locale seulement ; motifs d'autorisation | Expérimental ; éditeur ; pas de transaction |
| Registre d'outils | Même catalogue, en interne | JSON typé | Schémas JSON | Erreur texte | changement de registre | oui | Blocage/autorisation par motif | Marquage par réflexion |
| Assistant IA intégré | Conversation dans l'éditeur | Pont web | Schémas des jeux d'outils | Texte | mises à jour de conversation | non | Approbation/rejet utilisateur, verrous | Interface web embarquée |
| Cadre d'automatisation | Tests | Texte + JSON de rapport | Liste de tests, filtres | Code de sortie | État du contrôleur | oui | Aucune | Un seul lot à la fois |
| Bus de messages | Services de session, tests, traces | Messages typés | Débogueur | Notification texte | publication-abonnement | oui | Aucune native | Identité déclarative |
| Traces | Performance | Flux binaire | Liste de canaux | Texte | non | oui | Aucune | Analyse hors ligne par outil dédié |
| Commandes d'interface | Menus, barres, raccourcis | Objets non réfléchis | Par contexte et nom | — | non | non | — | Pas d'appel par nom |
| Tube nommé (Windows) | Console de l'éditeur | Binaire + texte | — | Texte | non | oui | Clé en réglage | Windows seulement |

### Inventaire des actions et états

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Lire ou écrire un réglage du moteur | réglage | console, ligne de commande, fichiers, code, contrôle à distance (via la commande console, interrupteur dédié) | oui | Source de valeur tracée ; retour texte |
| Lire la source et l'historique d'un réglage | lecture | console | oui | Texte seulement |
| Lister tous les réglages et commandes | lecture | console (vidage, export CSV) | oui | Ni schéma ni types d'arguments |
| Lire la valeur d'un réglage pour une autre plateforme | lecture | console | oui | Lecture seule |
| Retirer des réglages posés par un greffon | action | console (retrait par étiquette) | oui | |
| Exécuter une commande de développement | action | console, tube nommé, message distant, appel de script | partiel | Dépend de la présence d'un joueur et du type de build |
| Appeler une fonction d'objet de jeu par nom | action | console (fonctions d'objet appelables par texte) | partiel | Texte ; objets liés au joueur |
| Lancer un programme de traitement par lots | action | ligne de commande ; console de l'éditeur (déconseillé) | oui | Code de sortie ; ~120 programmes |
| Cuire, importer, vérifier, générer | action | programmes de traitement par lots | oui | Voir specs du pipeline d'assets |
| Exécuter un script Python | action | commande console, option de démarrage de l'éditeur, programme dédié, exécution distante | oui | Éditeur seulement |
| Manipuler assets, niveaux, maillages par script | action | Python, Blueprint d'éditeur, outils IA | oui | Sans transaction implicite |
| Appeler une fonction ou lire une propriété distante | action, lecture | contrôle à distance (HTTP, WebSocket) | oui | Liste blanche ; sans transaction par défaut |
| S'abonner aux changements de propriétés exposées | événement | contrôle à distance (WebSocket) | oui | Numéro de séquence |
| Grouper plusieurs changements annulables | action | contrôle à distance (transaction manuelle) | oui | Opt-in |
| Chercher des assets à distance | lecture | contrôle à distance | oui | |
| Appeler un outil IA | action | serveur MCP, registre d'outils, assistant intégré | oui | Expérimental ; éditeur seulement |
| Découvrir les outils et leurs schémas | lecture | serveur MCP, registre d'outils | oui | |
| Lancer, suivre, arrêter des tests | action, lecture | console (automatisation), outils IA, contrôleur | oui | Code de sortie, rapport JSON |
| Lire le journal, régler la verbosité | lecture, réglage | console, outils IA | oui | Sans événement |
| Capturer une image de viewport, d'asset, de fenêtre | action | console, Python, outils IA | partiel | Impossible en rendu nul |
| Démarrer ou arrêter une partie dans l'éditeur | action | outils IA, Python, console | oui | |
| Sélectionner acteurs et assets, déplacer la caméra | action | outils IA, Python | oui | |
| Lire ou écrire les réglages de projet et d'éditeur | réglage | outil IA de configuration, fichiers | oui | |
| Activer, désactiver, décrire des greffons | action | outil IA de greffons, console | oui | |
| Compiler le code à chaud | action | outil IA | oui | |
| Démarrer, arrêter, marquer une trace | action | console, ligne de commande, service de sessions | oui | Flux binaire |
| Analyser une trace en résumé | lecture | programme de traitement par lots | oui | |
| Envoyer une commande à une instance distante | action | bus de messages (service d'ingénierie) | oui | Autorisation par nom déclaré |
| Lister et changer les réglages de scalabilité | réglage | console | oui | |
| Appeler une commande d'interface (menu, raccourci) | action | éditeur (interface) | non | Aucun appel par nom ; contournement par frappe simulée |
| Lire ou écrire les raccourcis d'interface | réglage | éditeur (interface) | non | Lecture par nom en code seulement |
| Manipuler les menus de l'éditeur | action | Python (outils de menus), code | oui | |
| Inspecter ou piloter l'interface (clics, saisie, capture) | action, lecture | outil IA Slate | oui | Expérimental ; nécessite un éditeur avec interface |
| Annuler la dernière action d'éditeur | action | outil IA, interface | partiel | Seulement ce qui est passé par une transaction |
| Accepter ou rejeter les changements d'un assistant | action | interface de l'assistant intégré | non | Aucune commande équivalente trouvée |
| Régler la sécurité du contrôle à distance et du serveur MCP | réglage | réglages d'éditeur, fichiers, ligne de commande | partiel | Réglages d'éditeur d'abord |
| Générer la configuration de clients IA pour le serveur MCP | action | console | oui | |
| Démarrer ou arrêter le serveur MCP | action | console, ligne de commande, réglage | oui | |
| Lire l'état du moteur (images par seconde, mémoire, statistiques) | lecture | console, traces ; affichage à l'écran pour une partie | partiel | Beaucoup de statistiques ne s'affichent qu'à l'écran |

Trous à ne pas reproduire : les commandes d'interface sans appel par nom, l'approbation d'un assistant uniquement par interface, les statistiques qui n'existent qu'en surimpression, les erreurs sans code, l'absence de transaction par défaut sur les canaux distants et l'absence de modèle commun entre tous ces canaux.
