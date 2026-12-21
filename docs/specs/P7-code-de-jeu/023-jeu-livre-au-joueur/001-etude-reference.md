# Spec — Le jeu livré : empaquetage, signature, symboles, démarrage

| | |
|---|---|
| **Chantier** | P7 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 |
| **Modules de l'app de référence parcourus** | AutomationTool (commande de production ; plateformes Mac, Apple, Windows, Linux, Android, iOS), l'outil de compilation de l'app de référence (chaîne d'outils Apple et Linux, projet Xcode généré, règles de cible), Projects (descripteurs, plugins, dossier de mods), Launch (démarrage Mac, boucle du moteur), PakFile, IoStoreUtilities, Core (conteneurs d'E/S, ligne de commande, configuration, chemins, application, divers Mac et Unix), ApplicationCore (fenêtre et résolution Mac), CrashReportCore, DeveloperToolSettings (réglages d'empaquetage), Engine (système de sauvegarde, réglages d'interface), Slate (résolution), IoStore à la demande (formats, caches, requête) |
| **Design associé** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit ce qu'est un jeu livré pour l'app de référence. Elle couvre :

- ce que fait la commande de production, dans quel ordre, de la compilation au dossier ou à l'archive remis au joueur ;
- comment le contenu est rangé, compressé, chiffré et signé ;
- ce que la configuration de livraison retire de l'exécutable ;
- comment les symboles de débogage sont séparés ;
- comment l'application est signée sur Mac ;
- ce qui se passe du double-clic à la première image ;
- où le jeu écrit les données du joueur ;
- comment un plantage est rapporté ;
- comment un correctif, un mod ou un contenu à la demande s'ajoute.

Le cadre est la machine de référence : macOS en premier, lu en entier. Windows et Linux sont lus pour la commande de production, la signature et les dossiers de données. Android et iOS sont lus pour la commande et les réglages livrés. Xbox et PlayStation ne sont pas lisibles : leur source n'est pas dans l'arbre lu (voir la section 15).

Elle laisse à d'autres specs : le cook et le format des paquets cuits (`assets-registre-et-cook`), le chargement et le flux des assets (`assets-chargement-et-streaming`), l'ordre des modules au démarrage et le découpage du build (`modules-et-build`), la bibliothèque de shaders et le cache de pipelines (`shaders-et-pipelines`), la logique de jeu et son rechargement (`script-et-code-de-jeu`), la présentation et les langues (`presentation-et-latence`).

## 2. Rôle du système

La chaîne de livraison de l'app de référence :

- fabrique, depuis un projet, un jeu qui tourne sans l'éditeur ni les sources : compilation, cuisson, mise en place (staging), empaquetage, archivage ;
- choisit, par une configuration de build, ce qui reste dans l'exécutable : journaux, vérifications, console, outils de profilage ;
- range le contenu cuit dans des archives et des conteneurs (compression, chiffrement, signature, parties livrables) ;
- sépare les symboles de débogage de l'exécutable livré ;
- fait signer l'application et prépare son archive de distribution ;
- fixe où le jeu lit son contenu et écrit les données du joueur ;
- installe, au plantage, un rapport local et, si présent, un client de rapport ;
- permet d'ajouter du contenu après coup : correctifs, mods, parties téléchargées, contenu à la demande.

Tout le reste dépend de ce système : un jeu qu'on ne sait pas livrer n'existe pas.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Packaging | l'ensemble des étapes qui mènent du projet à un jeu livrable | La commande tient huit étapes : compiler, cuire, mettre en place, empaqueter, archiver, déployer, lancer, rapatrier un fichier. |
| Staging | rassembler dans un dossier tout ce que le jeu livré contient | Trois groupes : fichiers qui vont dans les archives, fichiers libres, fichiers de débogage. |
| Cook | convertir le contenu pour une plateforme | Voir `assets-registre-et-cook`. |
| Pak | archive de fichiers avec index, compression, chiffrement et signature facultatifs | Format historique, encore monté par le jeu moderne. |
| IoStore | conteneur adressé par identifiants de morceaux, avec table des matières | Voie moderne ; chaque conteneur est monté à côté d'un Pak de même nom. |
| Chunk | partie livrable : un groupe de contenu destiné à une archive séparée | Sert aux installations en flux et aux correctifs. |
| Patch pak | archive de correctif qui l'emporte sur l'archive de base | Priorité portée par le nom. |
| Shipping, Development, Test, Debug | configurations de build | Shipping retire journaux, vérifications, console. |
| dSYM | dossier de symboles de débogage d'Apple, séparé de l'exécutable | Sert à lire une pile de plantage. |
| Xcode, xcodebuild | l'environnement et l'outil de ligne de commande d'Apple | L'assemblage et la signature de l'application Mac passent par eux. |
| Bac à sable (App Sandbox) | restriction d'Apple : l'application n'accède qu'à son conteneur et aux droits déclarés | Imposé par le Mac App Store. |
| Entitlements | droits déclarés dans un fichier signé avec l'application | Réseau, bac à sable, mémoire exécutable. |
| Runtime durci (Hardened Runtime) | protections d'Apple contre l'injection de code ; condition de la notarisation | Interdit par défaut la mémoire exécutable inscriptible et le chargement de code tiers. |
| Signature de code, notarisation | preuve d'origine d'une application, puis contrôle d'Apple | Hors magasin, Gatekeeper exige une signature « Developer ID » ; la notarisation s'y ajoute. |
| Lanceur d'amorçage (bootstrap) | petit exécutable à la racine du jeu qui lance le vrai binaire | Windows et Linux seulement. |
| Crash reporter | processus séparé qui reçoit les informations d'un plantage | Absent par défaut des projets avec code. |
| Contenu à la demande (IoStore à la demande) | conteneurs téléchargés par HTTP pendant le jeu | Adressés par hachage. |
| Mods | plugins de contenu posés dans un dossier à côté du jeu | Lus au démarrage, sans manifeste. |

## 4. Flux de bout en bout

### 4.1 De la commande de production à l'application livrée (Mac)

1. **Une commande, huit étapes.** L'outil d'automatisation reçoit le projet, la plateforme, la configuration et des options. Il enchaîne toujours dans le même ordre : compiler, cuire, mettre en place, empaqueter, archiver, déployer, lancer, rapatrier un fichier. Une option saute chaque étape. La carte de départ vient de la configuration du projet ; à défaut, d'une carte d'entrée du moteur.
2. **Compiler.** La valeur livrée (configuration) est « compiler si le projet contient du code ». Un projet sans code ne compile rien et reçoit un exécutable générique renommé. La configuration de build par défaut est **Development** (configuration livrée) ; Shipping n'est choisie que pour une distribution. L'architecture Mac est « universelle » dans la configuration livrée, « celle de la machine » pour le développement ; une distribution impose les architectures de distribution du projet, sauf pour l'éditeur. À la fin de la compilation, le moteur lance une première fois xcodebuild sur un projet Xcode généré, **sans données de mise en place** : il assemble l'application vide.
3. **Cuire.** Voir `assets-registre-et-cook`. La mise en place relit la sortie du cook, soit dans un dossier, soit dans un service de stockage local (valeur livrée : actif).
4. **Mettre en place.** Dans l'ordre : écrire un fichier de ligne de commande à ranger avec le jeu (voir 4.2, point 2) ; préparer le service de stockage ; lancer des commandes d'avant mise en place ; dresser le manifeste de tous les fichiers (contenu cuit, bibliothèque de shaders, configuration, localisation des seules cultures retenues, films, fichiers de plugins, produits du build, fichiers de débogage) ; nettoyer le dossier ; fabriquer les archives ; copier les fichiers libres ; passer le crochet de la plateforme ; signer si demandé.
5. **Fabriquer les archives.** La compression s'applique fichier par fichier. Sont exclus : les extensions listées par réglage, les films, les bibliothèques de shaders compilées, les caches de pipelines. Les bibliothèques de shaders restent compressées même si les conteneurs ne le sont pas. Le chiffrement suit trois interrupteurs (tout, paquets d'assets, configuration), moins les extensions exclues. L'index se chiffre en option. La signature est en option. Des fichiers d'ordre de lecture viennent de profils de jeu. Avec le conteneur moderne, un conteneur global est fabriqué et monté en premier, et chaque conteneur est accompagné d'un Pak de même nom.
   - **Nom des archives.** Une archive de base se nomme `<groupe>-<plateforme>` (le groupe par défaut est le numéro zéro). Un correctif ajoute un numéro d'indice et un suffixe réservé aux correctifs.
   - **Valeurs livrées (configuration, qui l'emporte).** Compression activée ; format Oodle, méthode Kraken ; niveau 7 en distribution, 4 pour Test et Shipping hors distribution, 4 en développement ; on ne garde la compression que si elle gagne au moins 1 024 octets et 5 %. Le commentaire de documentation du module de compression cite d'autres niveaux (5 pour Test et Shipping) : seule la configuration livrée compte. Un réglage de plateforme peut interdire la compression logicielle ; la plateforme l'emporte alors sauf demande contraire du projet.
   - **Valeurs de l'outil de conteneur (code).** Méthode zlib, blocs de 64 kibioctets alignés sur 64 kibioctets, alignement de 16 kibioctets pour la projection mémoire. Le réglage du projet l'emporte ; la configuration livrée ne change pas la taille de bloc (64 kibioctets par défaut, l'exemple à 256 est en commentaire).
   - **Partitions.** Aucune taille maximale par défaut ; un réglage la fixe.
   - **Chiffrement et signature (défaut du code).** Tout est éteint : ni clé, ni chiffrement, ni signature tant que l'auteur n'a rien réglé (voir F2).
6. **Passer le crochet Apple après copie.** L'exécutable du jeu est retiré de la mise en place. Un fichier marqueur vide le remplace, car le runtime a besoin que le dossier existe pour retrouver sa racine. Puis xcodebuild est lancé en mode « mise en place » sur un projet regénéré. Une phase de script synchronise alors **tout** l'arbre de mise en place dans un sous-dossier dédié de l'application, en supprimant ce qui n'y est plus et en excluant la fiche d'identité, les manifestes et tout paquet d'application.
7. **Empaqueter.** Les fichiers de gestionnaire de dossier sont supprimés. xcodebuild est relancé : en **construction** pour un jeu de développement (application autonome près de l'exécutable) ; en **archive** pour une distribution (archive d'Xcode dans la bibliothèque de l'utilisateur, ou à l'endroit demandé si l'extension est la bonne). L'application est signée ici (voir 4.3). Une phase propre à l'archive : génère les symboles (un travail en parallèle par architecture), retire les informations de débogage de l'exécutable, puis réduit chaque bibliothèque dynamique aux architectures de l'exécutable ; elle échoue si une bibliothèque en manque une.
8. **Archiver et déployer.** Archiver copie l'archive ou l'application vers le dossier demandé. **Déployer n'a aucune implémentation sur Mac** : si on le demande, l'outil écrit un avertissement et continue. Sur Windows et Linux, déployer ne sert que pour une console portable de jeu (Steam Deck) ou un appareil distant.

Au total, une livraison complète lance **jusqu'à trois** fois xcodebuild (après compilation, mise en place, empaquetage). Chaque lancement régénère le projet Xcode et prend un verrou commun. Une seconde tentative n'a lieu que si la première échoue.

### 4.2 Du double-clic à la première image

1. **Processus.** L'application Mac démarre un thread d'interface (Cocoa) et lance le moteur sur un **thread de jeu distinct**. Pour une cible jeu, la ligne de commande reçoit **toujours** l'option « installé », dans toutes les configurations : le jeu écrit chez l'utilisateur, jamais dans l'application. Le gestionnaire de plantage complet est installé, sauf sous débogueur ou sur machine de build (option réservée aux non-Shipping).
2. **Ligne de commande.** Elle vient des arguments du processus. Le moteur sait ajouter le contenu d'un fichier désigné par un argument et applique des alias de configuration. Sur Mac, la mise en place **écrit** bien un fichier de ligne de commande, mais le démarrage de bureau **ne le lit jamais** : seul l'argument qui désigne un fichier le lit, et personne ne le donne. Le fichier part donc dans l'application sans effet. Sur Windows et Linux, la commande n'écrit pas ce fichier : le lanceur d'amorçage porte les arguments. Android et iOS le lisent. La liste d'arguments approuvés est **inactive** dans la valeur du code. En Shipping, une ligne trop longue ou avec un tiret typographique est une erreur fatale sans boîte de dialogue.
3. **Entrées-sorties et archives.** Initialisation du répartiteur d'E/S ; préparation du texte localisé ; préparation de la bibliothèque de shaders ; puis le système de fichiers est empilé : couche réseau si demandée, **couche d'archives** si l'on trouve au moins une archive, lecture en cache, bac à sable, traces. Le conteneur global est monté d'abord. Sa vérification de signature de blocs **complète** ne se fait que sur demande d'une option de ligne de commande ; sinon chaque bloc est vérifié à sa lecture.
4. **Montage.** Les dossiers d'archives sont, dans cet ordre : un dossier passé par argument (**hors Shipping seulement**), le dossier d'archives du contenu du projet, celui des données enregistrées du projet, celui du contenu du moteur. Les archives sont triées par nom décroissant puis montées **une par une, sans parallélisme**. Chaque montage lit le pied de l'archive et son index, vérifie son hachage, puis monte le conteneur de même nom s'il existe. Une archive dont la clé de chiffrement est inconnue est **différée**. La priorité de lecture vient du dossier (4 : archives nommées d'après le projet ; 3 : contenu du projet, où tombent les archives par défaut ; 2 : contenu du moteur ; 1 : données enregistrées) et, pour un correctif, du nom : le numéro de correctif ajoute 100 fois (numéro + 1) ; sans numéro, 100. Plus la priorité est haute, plus l'archive l'emporte. Une option de ligne de commande qui désactive les archives est honorée **sans condition de configuration, Shipping compris** : le jeu ne monte alors aucune archive et ne trouve pas son contenu, car les paquets d'assets ne sont jamais livrés en fichiers libres (voir CL-2 et F13). Un fichier libre dont l'extension est celle d'un paquet d'assets est de toute façon refusé quand des archives sont montées.
5. **Configuration, rendu, shaders.** La configuration est lue **par couches de fichiers texte** (valeur par défaut : la version binaire préchargée est **éteinte** ; l'auteur l'active par réglage d'empaquetage). Un fichier de réglages généré chez l'utilisateur est lu aussi, **y compris en Shipping** (valeur du code : autorisé ; voir F14). La bibliothèque de shaders de la plateforme est ouverte ; le cache de pipelines est initialisé, son ouverture étant **différée** jusqu'au montage des bibliothèques de contenu. Voir `shaders-et-pipelines`.
6. **Écrans de démarrage.** Un gestionnaire d'écrans de pré-chargement joue un écran de démarrage personnalisé puis des écrans de chargement pendant que les modules de phase suivante se chargent (voir `modules-et-build`, 4.2). Une image de démarrage fournie par le projet est copiée dans l'application.
7. **Registre d'assets.** Le registre allégé fabriqué par le cook est chargé (voir `assets-registre-et-cook`).
8. **Première image.** Le moteur entre dans sa boucle ; la première carte est ouverte. Le moteur pose des repères de temps de démarrage dans son journal et dans sa trace ; en Shipping, le journal n'existe pas : aucun chiffre n'est visible du joueur ni de l'auteur par défaut.

### 4.3 La signature d'une application Mac

1. Le projet Xcode généré porte l'équipe, le préfixe d'identifiant, l'identité de signature, les droits, la catégorie d'application, la cible de déploiement et la version. Valeurs livrées (configuration) : **signature automatique active** ; équipe vide ; préfixe de société factice ; identifiant d'application dérivé du préfixe et du nom du produit ; catégorie « jeux » ; identité manuelle « Apple Development », **utilisée seulement si l'on passe en signature manuelle**. Avec la signature automatique, Xcode choisit lui-même (certificat de développement). Un réglage « signer pour tourner en local » existe (valeur livrée : faux).
2. Si la signature automatique est active et qu'on n'est pas sur une machine de build, le moteur contrôle que les certificats de l'équipe sont installés ; sinon il le dit et continue. Il demande à xcodebuild de mettre à jour les profils au besoin.
3. **Droits.** Un jeu en Shipping reçoit par défaut un fichier de droits qui ne contient que le **bac à sable, sans réseau**. Un build de développement reçoit un fichier plus large (bac à sable, client et serveur réseau). D'autres variantes existent : client réseau, sans restriction, application intégrée. Deux fiches de confidentialité (Mac et iOS) sont prévues. Conséquence lue chez Apple : sous bac à sable, l'application n'accède qu'à son conteneur ; **sans droit de client réseau, elle ne peut pas se connecter**. Un jeu en ligne livré avec les valeurs par défaut est donc muet.
4. La fiche d'identité de départ déclare : accès réseau arbitraire autorisé (règle de sécurité de transport), **non compatible haute résolution**, et pas de chiffrement soumis à déclaration. Pour une fenêtre de jeu, la haute résolution a **deux interrupteurs, tous deux éteints par défaut** : la fiche d'identité (code du gabarit) et un réglage d'interface (configuration livrée). Éteints, le jeu travaille en points ; sur un écran Retina à facteur deux, il dessine au quart des pixels et le système agrandit l'image (comportement d'Apple pour une application non compatible).
5. Avant l'archive, les chemins de recherche de bibliothèques que le système refuse, parce que leurs dossiers n'existent pas dans l'application, sont retirés de l'exécutable.
6. **Notarisation : absente.** Aucune étape de la commande d'un jeu ne l'appelle. Le code ne la contient que sous forme d'une tâche d'un graphe de build, réservée à une image disque du moteur : elle envoie le fichier à Apple avec l'outil en ligne de commande d'Apple, attend la réponse (jusqu'à une heure, cinq essais), puis agrafe le ticket si on le demande. Le projet généré **n'active pas le runtime durci** (aucune trace dans le code lu) ; or Apple exige ce runtime, une signature « Developer ID » et un horodatage pour accepter une notarisation (documentation d'Apple). L'identité livrée est « Apple Development ». Pour un jeu distribué hors magasin, l'auteur doit donc tout refaire à la main : exporter l'archive avec une identité « Developer ID », activer le runtime durci, notariser, agrafer.
7. **Conséquence du runtime durci pour un moteur.** Il interdit par défaut la mémoire exécutable inscriptible (compilation à la volée), le chargement de bibliothèques tierces non signées par la même équipe et les variables d'environnement du chargeur dynamique. Chacune se rouvre par un droit déclaré (documentation d'Apple).
8. **Sans Xcode, aucun chemin.** Une enveloppe de lancement plus ancienne existe dans le code, mais **plus aucune étape ne l'appelle**. Le seul chemin non Xcode (« application sur Windows ») concerne iOS.

### 4.4 Chemin « rien ne change »

- La cuisson incrémentale (voir `assets-registre-et-cook`) et un dossier de mise en place conservé évitent de refaire le cook ; une option conserve les archives existantes. Une compilation inchangée est reprise telle quelle par le build.
- La mise en place par synchronisation ne recopie que ce qui diffère dans l'application, mais parcourt l'arbre entier à chaque passage.
- Le déploiement itératif (n'envoyer que les fichiers qui diffèrent vers un appareil) concerne les appareils distants. Il n'a pas d'objet sur Mac, où déployer n'existe pas.

### 4.5 Chemins d'erreur

- Pas d'archive trouvée au démarrage : le moteur lit les fichiers libres ; il prévient les abonnés qu'aucune archive n'est montée mais ne s'arrête pas.
- **Archive signée dont un bloc ne correspond pas** : le moteur **diffuse** un événement à ses abonnés et **n'a aucun traitement par défaut**. Avec le conteneur moderne, la lecture de ce bloc rend une erreur de signature à l'appelant. Avec l'archive historique, le moteur diffuse et continue. Rien n'arrête le jeu, ne coupe le réseau ni ne prévient le joueur sans code de l'auteur. La signature est une **vérification paresseuse** : un bloc n'est contrôlé que s'il est lu.
- Clé de chiffrement absente : l'archive est mise en attente, pas rejetée ; ses assets manquent jusqu'à l'arrivée de la clé.
- Archive invalide (pied illisible) : un avertissement est écrit, l'archive n'est pas montée.
- Certificat manquant à la signature : message, puis xcodebuild échoue ou signe autrement selon le mode.

### 4.6 Les autres plateformes (lu)

| Plateforme | Ce que la commande produit | Signature | Symboles | Données du joueur | Particularités lues |
|---|---|---|---|---|---|
| Windows | un dossier : lanceur d'amorçage à la racine, binaire dans le dossier du projet ; aucun installateur ni archive | par l'outil de signature de Microsoft, **seulement si on le demande ou sur la machine de l'éditeur** ; certificat cherché par nom dans le magasin de la machine ; serveurs d'horodatage listés dans le code | séparés (fichiers de symboles de Microsoft), le binaire ne porte que le nom du fichier de symboles, pas son chemin | dossier d'application local de l'utilisateur, sous le nom du projet **sans nom de société** | Le lanceur est copié, puis ses ressources sont réécrites (icône, chemin et arguments du vrai binaire, un par architecture). Deux installateurs de prérequis (x64 et ARM64) et, sur demande, un installateur de bibliothèque d'entrée sont rangés en fichiers libres. Le code du lanceur est absent de l'arbre : [à vérifier] qui les lance. |
| Linux | un dossier : script de lancement à la racine | aucune étape | **retrait total** des symboles à l'édition de liens, quand les informations de débogage sont créées ; fichier de symboles séparé, relié par un lien de débogage ; retrait activé par défaut, désactivable ; une seconde étape de mise en place ne retire que le débogage | `$HOME/.config/<société figée>/<projet>` | Les noms de fichiers libres gardent leur casse. |
| Android | un seul APK (ARM 64 bits seulement par défaut) ; données **dans un fichier OBB séparé** par défaut ; APK par architecture et APK universel seulement sur réglage | clé du projet | masquage des symboles activé par défaut ; sauvegarde des symboles éteinte | stockage interne | Paquet d'application (AAB) éteint par défaut ; niveau d'API minimal 26 ; une seule configuration de build par commande. |
| iOS | un IPA exporté par xcodebuild depuis une archive ; méthodes : développement, ad hoc, magasin | profils de provisionnement | génération du dossier de symboles éteinte par défaut | conteneur de l'application | Le modèle d'export contient un identifiant d'équipe **écrit en dur**. Le fichier de ligne de commande est copié dans l'application et lu au démarrage. |
| Xbox, PlayStation | non lisible | | | | Source absente de l'arbre. |

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | projet, plateforme, configuration, options de la commande | l'auteur ou une machine de build | une fois par livraison | Aucune API distante ; programme de ligne de commande. |
| entrée | réglages d'empaquetage du projet (plusieurs dizaines de champs : configuration, format de conteneur, compression, chiffrement, parties livrables, culture, prérequis, rapport de plantage, répertoires toujours ou jamais cuits ou mis en libre) | éditeur ou fichiers de configuration | à chaque livraison | Section de configuration à un nom historique, conservé pour compatibilité. |
| entrée | réglages Apple : signature, équipe, préfixe, droits, catégorie, architecture, version | fichiers de configuration | à chaque livraison | Le magasin d'applications passe par une archive Xcode. |
| entrée | clés : chiffrement (32 octets), signature de contenu | fichier de configuration du projet, généré par un utilitaire | à la compilation et à l'archivage | La clé de chiffrement n'entre dans l'exécutable **que si un chiffrement est activé** (F2). La signature n'y met que la clé publique. |
| sortie | application Mac signée ou archive Xcode | joueur, magasin | par livraison | Le dossier de mise en place sert de source. |
| sortie | archives et conteneurs, bibliothèque de shaders, registre allégé, configuration filtrée, localisation | l'application | par livraison | |
| sortie | symboles de débogage séparés | l'auteur | par livraison | Mac : par la phase d'archive ou un script à part ; jamais livrés au joueur. |
| sortie | journal de la commande, manifestes de mise en place | l'auteur | par livraison | |
| entrée (runtime) | ligne de commande, fichiers de réglages de l'utilisateur, configuration binaire si activée | le joueur, le lanceur | au démarrage | Voir 4.2. |
| sortie (runtime) | sauvegardes, réglages, rapports de plantage | disque de l'utilisateur | pendant le jeu | Voir 7. |
| sortie (runtime) | dossier de rapport de plantage, lancement du client de rapport | l'auteur | au plantage | Voir 6. |
| entrée (runtime) | plugins de mods, correctifs, conteneurs à la demande | joueur, serveur de contenu | au démarrage, puis pendant le jeu | Voir 4.7. |

### 4.7 Correctifs, mods et contenu à la demande

- **Correctifs.** Le correctif est une archive de plus, de priorité plus haute (4.2, point 4). Le moteur fabrique un correctif contre une base fournie.
- **Mods.** Au démarrage, le moteur parcourt toujours le dossier de mods à côté du projet et y découvre des plugins, **sans manifeste**. La mise en place laisse ce dossier hors des archives.
- **Contenu à la demande (IoStore à la demande).** Le serveur de contenu offre une table des matières par lot : signature de 16 octets, version majeure 1 et mineure 2, puis un en-tête (taille de bloc, format de compression, dossier de morceaux, groupe d'hôtes), des conteneurs (identifiant, nom, clé, liste de morceaux avec hachage, tailles brute et encodée, décalage et nombre de blocs, hachages de blocs, hachage de la table du conteneur), des fichiers annexes et des jeux d'étiquettes. Chaque morceau est un fichier adressé par son hachage : `<hôte>/<dossier>/<deux premiers caractères>/<hachage>`. Le client demande des **plages d'octets** à l'intérieur d'une partition. Au démarrage, les tables ne se montent que si un joker fixé à la compilation, vide par défaut, en désigne ; une table globale historique est cherchée dans le dossier d'archives. Un montage dont le groupe d'hôtes n'est pas enregistré attend (état « groupe d'hôtes en attente »). **Les hôtes s'enregistrent par le code de jeu** ; la seule voie sans code est une option de ligne de commande hors Shipping, et le code porte une mention « à faire » pour les lire d'un fichier. Un cache d'installation est actif par défaut. Un cache de flux, borné, a pour valeurs du code : 512 mébioctets sur disque, 2 en mémoire, 4 de journal ; écriture limitée à 16 mébioctets et 32 opérations par 60 secondes.

## 6. Modèle d'exécution

- **Côté auteur**, la commande est un programme séquentiel qui lance des processus : outil de build, cook, outil d'archive, xcodebuild, outil de retrait de symboles, génération de symboles. Les étapes sont strictement ordonnées ; le parallélisme est celui de chaque outil. La génération de symboles est parallèle par binaire (tri par taille décroissante dans le script autonome) et par architecture (dans la phase d'archive).
- **Côté joueur**, deux threads (interface et jeu), puis ceux du moteur. La lecture des archives passe par un cache de lecture anticipée sur un thread propre quand le système permet le multi-thread ; il est coupé quand on journalise l'ordre de lecture. Les lecteurs synchrones inutilisés sont relâchés après 5 secondes (valeur du code, réglable). Le **montage des archives est séquentiel** sur le thread de démarrage.
- **Le gestionnaire de plantage** tourne dans le contexte du signal. Sur Mac, il crée un dossier de rapport **dès que l'exécutable n'est pas le client de rapport lui-même et que le plantage n'est pas « sans surveillance et non autorisé »**, capture le contexte de tous les threads, puis lance le client de rapport sans attendre. Si le client est absent, le dossier reste en place : c'est le « rapport local ». Dans une version compilée par un titulaire de licence, **un plantage sans surveillance n'écrit rien** (les envois sans surveillance sont coupés). Le client de rapport a pour valeurs livrées : autoriser le contact, envoyer le journal, adresse d'envoi **vide** (code) : sans adresse réglée par l'auteur, rien ne part.

## 7. Mémoire

- Chaque archive montée garde **un index complet** en mémoire. Le pied porte : un nombre magique, une version (12 aujourd'hui), la position et la taille de l'index, son hachage SHA-1, un drapeau d'index chiffré, l'identifiant de clé, et cinq noms de méthodes de compression de 32 octets. L'index comprend une table « hachage de chemin vers entrée » (graine propre à l'archive) et, par défaut, un index complet de dossiers, plus des entrées compactes. **Le code écrit les deux index par défaut et ne les élague pas au chargement par défaut** : l'élagage n'a lieu que si le projet lie, avant `main`, une fonction qui le demande (valeur du code : tout garder). Les archives montées coûtent donc un volume proportionnel au nombre de fichiers.
- Le conteneur moderne lit, pour chaque conteneur : un en-tête de table des matières (nombre magique, version 8, nombre d'entrées, de blocs, taille de bloc, partitions, identifiant, clé, drapeaux : compressé, chiffré, signé, indexé, à la demande), puis des identifiants de morceaux de 12 octets, des positions et longueurs, des graines de hachage parfait, des entrées de blocs de 12 octets (position sur 5 octets, tailles sur 3, méthode sur 1) et, en option, un index de dossiers et des métadonnées.
- Le cache de lecture anticipée a ses blocs « chauds » et « froids » et se vide à la demande ; sa taille est un réglage.
- Une signature de contenu active oblige à hacher chaque bloc lu : coût en E/S et processeur proportionnel au volume lu.
- La clé de chiffrement, quand elle existe, vit dans la mémoire du processus pendant toute sa vie.
- Les sauvegardes sont lues en entier dans un tableau d'octets, puis désérialisées. L'écriture ouvre le fichier final directement, sans copie temporaire. Un en-tête de moteur versionne le fichier ; la version du jeu est à la charge de l'auteur.
- **Où le jeu écrit.** Le dossier de base est le dossier de réglages de l'utilisateur, puis le nom du projet, puis un sous-dossier de données enregistrées.
  - Mac : sous « Application Support », **dans un sous-dossier de société codé en dur**. Sous bac à sable, le système redirige vers le conteneur de l'application (documentation d'Apple).
  - Linux : sous `$HOME/.config`, avec le même sous-dossier de société.
  - Windows : sous le dossier de données locales de l'utilisateur, **sans société**.
  - Condition : une build Shipping de bureau non serveur est « installée » par défaut (code) ; un fichier marqueur dans le dossier du jeu ou une option de ligne de commande l'active aussi. Sur Mac, l'option est ajoutée en toute configuration. Un build de développement ailleurs écrit à côté de l'exécutable.
  - Les sauvegardes vont dans un sous-dossier dédié des données enregistrées, un fichier par emplacement.

## 8. Invariants

- **INV-1** L'étape de mise en place est la seule source de ce que contient le jeu livré : tout fichier du jeu y a un manifeste.
- **INV-2** L'ordre des étapes est fixe : compiler, cuire, mettre en place, empaqueter, archiver.
- **INV-3** Une archive de correctif l'emporte sur toute archive de base de même contenu ; entre deux correctifs, le plus récent l'emporte.
- **INV-4** Un jeu en Shipping n'a ni console, ni vérifications actives, ni journal, ni outils de profilage de GPU, par défaut ; un auteur peut les rallumer par réglage de cible.
- **INV-5** Les fichiers de configuration passent par deux listes (autorisés, interdits) et par des règles de nom ; tout autre est publié avec un avertissement (voir F6).
- **INV-6** Une archive chiffrée dont la clé est inconnue n'est ni lue ni rejetée ; elle est différée.
- **INV-7** En Shipping, ni le dossier d'archives passé en argument, ni la lecture de fichiers libres prioritaire, ni les commandes de ligne de commande de développement, ni les réglages passés par ligne de commande ne sont compilés.
- **INV-8** Quand des archives sont montées, un fichier libre dont l'extension est celle d'un paquet d'assets n'est jamais lu.

## 9. Cas limites et pièges

- **CL-1** *Jeu de développement ≠ jeu livré.* La configuration par défaut de l'empaquetage est Development. Les journaux, les vérifications, le dossier d'archives supplémentaire passé en argument, les commandes passées par la ligne de commande et plusieurs réglages de développement y existent. Un joueur de test qui n'a jamais lancé Shipping n'a pas testé le jeu livré.
- **CL-2** *Archives absentes.* Le moteur lit les fichiers libres autorisés (pas les paquets d'assets). Un paquet cassé (archives non copiées) ne « marche » donc pas sur la machine de l'auteur : le contenu manque.
- **CL-3** *Le dossier de base d'un Mac.* Le runtime a besoin d'un dossier de binaires, même vide, pour retrouver sa racine. La commande y dépose un fichier marqueur et supprime le binaire.
- **CL-4** *Chemins de recherche de bibliothèques.* L'exécutable est lié avec tous les chemins possibles ; le système d'Apple refuse ceux qui pointent vers des dossiers absents ; la commande les retire avant l'archive. Une application construite autrement garde ces chemins.
- **CL-5** *Plusieurs architectures.* « Universel » double le temps de compilation et la taille de l'exécutable. Les bibliothèques tierces à plusieurs architectures sont réduites à celles de l'exécutable par la phase d'archive, qui échoue si l'une manque.
- **CL-6** *Fichier de configuration nouveau.* Un fichier de configuration qui n'est ni autorisé ni interdit est **publié** avec un avertissement (F6).
- **CL-7** *Même nom de fichier, deux niveaux.* La commande classe les fichiers selon des listes de répertoires « toujours en archive » ou « toujours libres » ; un fichier mal classé n'est pas lisible là où le jeu le cherche.
- **CL-8** *Clé inconnue au montage.* Sans les clés, les assets chiffrés manquent sans erreur nette ; avec une clé fournie en retard, le montage reprend.
- **CL-9** *Commandes en Shipping.* La console est absente et les exécutions par ligne de commande, par fichier de commandes et par fichier de console sont **retirées** de la compilation. L'exécution de commandes par du code reste autorisée par défaut (F3).
- **CL-10** *Localisation.* Seules les cultures cuites et mises en place sont livrées : par défaut, l'anglais seul (configuration livrée). Une langue demandée sans avoir été mise en place n'existe pas.
- **CL-11** *Clés qui changent.* Signer et chiffrer l'index oblige à fournir les clés à la commande et au jeu ; une clé qui change invalide les archives déjà diffusées.
- **CL-12** *Sans Xcode.* Aucun chemin pour assembler l'application Mac (4.3, point 8).
- **CL-13** *Haute résolution.* Un jeu Mac livré avec les valeurs par défaut s'affiche en points, pas en pixels ; il faut changer deux interrupteurs (4.3, point 4).
- **CL-14** *Réseau sous bac à sable.* Le fichier de droits de Shipping coupe le réseau (4.3, point 3). Un jeu qui se connecte échoue sans message du moteur.
- **CL-15** *Réglages d'un joueur.* Un fichier de réglages posé dans le dossier de l'utilisateur est lu à chaque lancement (F14).
- **CL-16** *Fichier de ligne de commande orphelin.* Mac écrit un fichier que le démarrage ne lit pas : un auteur qui y met des options croit les voir appliquées (4.2, point 2).
- **CL-17** *Sauvegarde coupée.* Un plantage ou une coupure pendant l'écriture laisse un fichier tronqué, car l'écriture est directe.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Compilation d'un jeu en Shipping | travail inutile | à chaque livraison complète | taille du code ; double en universel |
| Compression par niveau de qualité | thread | à la fabrication des archives | taille du contenu ; niveau 7 en distribution |
| Génération des symboles | thread, E/S | phase d'archive ou script à part | nombre et taille des binaires ; un travail par architecture |
| Trois lancements de xcodebuild | thread, E/S | par livraison | constante élevée : régénération du projet, verrou commun, deux synchronisations de tout l'arbre de mise en place [à vérifier : durée, non mesurable sans lancer l'outil] |
| Montage des archives | E/S, allocation, **séquentiel** | au démarrage, avant la première image | nombre d'archives et de fichiers (deux index complets par archive par défaut) |
| Lecture de la configuration | E/S, analyse de texte | au démarrage | nombre de couches ; version binaire éteinte par défaut |
| Vérification de signature de contenu | thread, CPU | à la lecture de chaque bloc | volume lu |
| Décompression | thread, CPU | à chaque lecture de bloc de 64 kibioctets | volume lu |
| Lecture anticipée | thread, mémoire | pendant le jeu | nombre de requêtes |
| Génération d'un rapport de plantage | E/S | au plantage | nombre de threads |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `LVR-F1` | Le retrait des symboles en Shipping sur Mac n'enlève que les informations de débogage ; la table des noms de fonctions reste | Mac : l'outil d'Apple reçoit l'option « symboles de débogage » seulement, deux fois (à l'édition de liens, puis dans la phase d'archive) ; l'option qui retire aussi les noms locaux n'est ajoutée que pour les bibliothèques dynamiques et pour iOS. Linux fait mieux : retrait total. Windows : les noms restent dans un fichier séparé | L'exécutable livré garde des noms lisibles de fonctions. Le manuel de l'outil d'Apple confirme que l'option retire les entrées de débogage et laisse la table des symboles. Aucun binaire Shipping de l'app de référence n'est sur la machine : l'effet n'est pas observé | hors liste | haute |
| `LVR-F2` | Sans réglage, le contenu n'est ni chiffré ni signé ; avec chiffrement, la clé est un littéral de 32 octets dans l'exécutable | Tout est éteint par défaut. Si l'auteur active un chiffrement, la clé est injectée comme définition de compilation, puis recopiée par un rappel au démarrage. La signature n'y met que la clé publique | Par défaut le contenu est lisible par l'outil d'archive ouvert. Avec chiffrement, quiconque lit l'exécutable retrouve la clé | hors liste | haute |
| `LVR-F3` | En Shipping, le moteur laisse ouverts l'exécution de commandes par du code et le fichier de réglages de l'utilisateur ; la liste d'arguments approuvés est inactive | Le réglage de cible « autoriser les commandes en Shipping » vaut vrai ; la liste d'arguments est inactive (code). Les chemins par ligne de commande (commandes, fichier de commandes, réglages de profil d'appareil, fichier de console) sont **retirés** de la compilation Shipping | **Correction de lecture** : la ligne de commande ne lance plus de commandes en Shipping. La surface qui reste est le code de jeu qui exécute du texte et les réglages posés par l'utilisateur (F14). L'auteur ne la décide pas par défaut | hors liste | moyenne |
| `LVR-F4` | Le jeu de développement est la livraison par défaut ; la distribution est un état à part | Configuration d'empaquetage « Development » dans les valeurs livrées ; Shipping demandé par « pour la distribution » | Essais faits sur un autre binaire que celui remis au joueur | D14 | moyenne |
| `LVR-F5` | La production de l'application Mac passe par un projet Xcode regénéré trois fois, trois lancements de xcodebuild, et défait une partie du résultat | Chaîne de scripts qui génère un projet, le fait construire, supprime le binaire de la mise en place, resynchronise l'arbre entier | Dépendance d'Xcode et d'un compte Apple ; lenteur fixe ; échecs difficiles à lire | D10 | moyenne |
| `LVR-F6` | Un fichier de configuration non listé est publié avec un simple avertissement | Par défaut : « mettre en place » quand ni liste d'autorisation ni liste d'interdiction ne le citent | Des réglages d'éditeur ou des secrets peuvent partir chez le joueur | hors liste | moyenne |
| `LVR-F7` | Le dossier de données du joueur porte un nom de société figé sur Mac et Linux | Chaîne en dur, avec un commentaire du source qui dit qu'elle devrait venir du nom de l'éditeur ; Windows n'a pas ce défaut | Données mêlées aux autres jeux de la même société ; valeur impossible à changer sans modifier le moteur (une définition de compilation remplace tout le chemin) | hors liste (règle n°4) | moyenne |
| `LVR-F8` | Fiche d'identité Mac : « non compatible haute résolution » ; haute résolution éteinte aussi par réglage | Gabarit de plist et réglage d'interface, tous deux à faux (4.3, point 4) | Image à un quart des pixels sur un écran Retina, agrandie par le système ; l'auteur doit changer deux endroits | hors liste | moyenne |
| `LVR-F9` | Notarisation absente de la chaîne d'un jeu, et rien ne la prépare : pas de runtime durci, identité « Apple Development » | Aucune étape ne l'appelle ; le projet généré n'active pas le runtime durci | Hors magasin, Gatekeeper refuse l'application sans signature « Developer ID » ; l'auteur doit tout refaire à la main | hors liste | haute |
| `LVR-F10` | Trois systèmes de stockage coexistent : archives, conteneurs et service de stockage local ; plus le contenu à la demande | Évolution par couches sans retrait de l'ancien format | Deux formats à tenir, deux chemins de montage, deux jeux d'options ; chaque conteneur exige un Pak de même nom | hors liste | basse |
| `LVR-F11` | Le montage est séquentiel, dépend du nombre d'archives et garde chaque index en entier | Index complet par archive, élagage jamais actif par défaut | Démarrage et mémoire proportionnels au nombre de fichiers | D13 | moyenne |
| `LVR-F12` | Un rapport de plantage n'est lisible que si l'auteur garde les symboles ; sans client livré, rien n'est envoyé | Réglage « client de rapport » à faux pour un projet avec code ; adresse d'envoi vide ; envois sans surveillance coupés dans les versions de titulaires de licence | Plantage sans surveillance : aucun dossier de rapport du tout en version de licence ; plantage normal : un dossier local | hors liste | moyenne |
| `LVR-F13` | **Retiré : la lecture n'a pas confirmé la gravité.** L'option « sans archive » n'est pas refusée en Shipping, mais le moteur ne lit jamais de paquet d'assets libre quand des archives existent, et les paquets d'assets ne sont jamais livrés libres | Aucune garde de compilation sur l'option ; garde d'extension sur les fichiers libres | Au pire, un jeu sans contenu ; pas de substitution de contenu par ce chemin | hors liste | basse |
| `LVR-F14` | Un fichier de réglages posé dans le dossier utilisateur est lu en Shipping | Deux réglages de cible valent vrai par défaut : charger les fichiers générés et les fichiers libres quand le contenu est cuit | Un joueur règle n'importe quelle variable non marquée « triche » sans permission de l'auteur | hors liste | moyenne |
| `LVR-F15` | Le jeu Mac Shipping est muet par défaut | Fichier de droits « bac à sable sans réseau » pour Shipping | Un jeu en ligne livré sans changer ce fichier ne peut pas se connecter | hors liste | moyenne |
| `LVR-F16` | Le fichier de ligne de commande de Mac est écrit sans être lu | La mise en place l'écrit ; le démarrage de bureau ne le lit que sur demande explicite | Options ignorées en silence | hors liste | basse |
| `LVR-F17` | Le modèle d'export iOS contient un identifiant d'équipe écrit en dur | Gabarit de plist | Export refusé ou signé pour une autre équipe tant que l'auteur ne l'a pas changé | hors liste | basse |
| `LVR-F18` | Les sauvegardes sont écrites directement dans leur fichier final | Ouverture du fichier cible avec troncature, sans fichier temporaire ni échange | Une coupure laisse un fichier tronqué et détruit la partie précédente | hors liste | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Exécuter le jeu de développement comme jeu par défaut, et la distribution comme variante.
- Mettre dans l'exécutable la clé qui protège le contenu.
- Laisser sans protection tout contenu quand l'auteur n'a rien réglé.
- Laisser du texte exécutable et un fichier de réglages libre ouverts par défaut en livraison.
- Dépendre d'un projet d'environnement de développement tiers généré à la volée pour assembler une application.
- Supprimer après coup un binaire de la mise en place pour qu'un autre outil le reproduise.
- Publier tout fichier non interdit.
- Garder deux formats d'archive et trois lieux de stockage pour un même contenu.
- Fixer un nom de société dans le chemin des données du joueur.
- Écrire une valeur de gabarit « non haute résolution » comme défaut d'une application graphique moderne.
- Livrer par défaut un fichier de droits qui coupe le réseau.
- Écrire un fichier que personne ne lit (ligne de commande Mac).
- Écrire une sauvegarde sur place sans copie sûre.
- Monter les archives une par une sur le chemin de démarrage.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Une commande, des étapes sautables.** On peut rejouer seulement la mise en place ou l'empaquetage ; chaque étape est nommée.
- **Les configurations sont tranchées à la compilation** : Shipping n'a ni journal, ni vérifications, ni console, ni marqueurs de GPU par défaut, ni commandes par ligne de commande ; ce qui est retiré n'existe plus dans le code.
- **Priorités de lecture lisibles** : un correctif se reconnaît à son nom et l'emporte ; plusieurs numéros de correctifs s'empilent.
- **Archives partielles** : on peut monter une archive plus tard, quand la clé arrive ; le montage ne bloque pas pour autant.
- **Signature de contenu et chiffrement d'index** disponibles, vérification paresseuse par bloc, événement d'erreur que l'auteur branche.
- **Séparation des symboles** : un script produit les symboles par binaire, en parallèle, et un format « plat » facile à copier. Sur Windows, l'exécutable ne garde que le nom du fichier de symboles, pas le chemin de la machine de build. Sur Linux, le retrait est total et le fichier de symboles est relié par un lien de débogage.
- **Rapport de plantage hors processus** : le client de rapport n'est pas dans l'application qui plante ; le dossier de rapport contient le contexte de tous les threads ; aucune adresse d'envoi par défaut.
- **Installation chez l'utilisateur** : les données du joueur vont dans un dossier utilisateur, pas dans l'application.
- **Parties livrables** : le contenu se découpe en parties pour des installations en flux, des correctifs et du contenu à la demande.
- **Contenu à la demande adressé par hachage**, avec requêtes par plages d'octets, caches bornés et débit d'écriture limité.
- **Un paquet de développement sans compilation de plugin** : les projets sans code reçoivent un exécutable générique.
- **Le moteur sépare la compression par type de fichier** et laisse la plateforme refuser la compression logicielle.
- **Dossier de mods** découvert sans manifeste.
- **Repères de temps de démarrage** posés dans le moteur.

## 14. Exigences et questions pour le design

**Exigences**

- **EX-1** Une commande unique produit l'application d'une cible, rend sa progression et s'annule ; ses étapes se rejouent séparément ; rien n'est refait quand rien n'a changé.
- **EX-2** La configuration de livraison est celle qui est lancée par défaut pour tester un paquet ; la configuration de développement est une variante nommée.
- **EX-3** L'exécutable livré ne contient ni nom de symbole, ni chemin de la machine de build, ni message de diagnostic ; les symboles séparés sont conservés par l'auteur ; un test le prouve.
- **EX-4** La protection du contenu ne repose pas sur une clé lisible dans le programme. Sans réglage, la signature est active.
- **EX-5** Un jeu livré n'expose que les commandes que l'auteur a laissées ouvertes ; ni la ligne de commande ni un fichier de réglages posé chez le joueur n'ouvrent plus que cette liste.
- **EX-6** Aucun fichier n'est publié sans avoir été explicitement classé ; une règle par défaut dit non.
- **EX-7** Les données du joueur vont dans le dossier utilisateur de la plateforme, sous un nom que l'auteur choisit, et le jeu ne les écrit jamais dans l'application.
- **EX-8** La signature, les droits, la fiche d'identité, le runtime durci et la notarisation (là où la plateforme l'exige) sont des étapes de la même commande, avec des valeurs réglables, sans outil externe lancé à la main.
- **EX-9** Le démarrage d'un jeu livré ne compile aucun pipeline ni shader (voir `shaders-et-pipelines`) et dit combien de temps il met à la première image.
- **EX-10** La table des langues du projet (voir `presentation-et-latence`) est déclarée à la plateforme dans la fiche d'identité de l'application, et seules les langues retenues sont livrées.
- **EX-11** Les correctifs et les contenus ajoutés après coup se classent par priorité explicite, sans que le nom d'un fichier la porte.
- **EX-12** Un plantage laisse un rapport local lisible avec les symboles gardés par l'auteur, même sans client de rapport et même en version « sous licence ».
- **EX-13** Le jeu livré sur Mac déclare ses droits de réseau et de mémoire exécutable selon ses besoins réels ; deux profils (direct et magasin) sont nommés.
- **EX-14** La fenêtre d'un jeu s'affiche par défaut à la résolution native de l'écran.
- **EX-15** Le montage de l'ensemble des archives ne se fait pas archive par archive sur le chemin de démarrage et son coût ne dépend pas du nombre de fichiers des parties non utilisées.
- **EX-16** Une sauvegarde est écrite à côté puis échangée ; l'ancienne n'est jamais détruite avant la fin de la nouvelle.
- **EX-17** Aucune option de lancement n'est écrite dans le paquet si le démarrage ne la lit pas.

**Questions** (l'état vient des décisions du mainteneur)

- **Q-1** Un seul format de conteneur, ou deux ? **Tranchée** : un seul format d'archive, fichiers libres seulement en développement (DEC-300, point 6).
- **Q-2** Qui garde les symboles séparés ? **Tranchée** : l'auteur, un dossier par version, avec un rapport de plantage lisible sur place (DEC-300, point 7).
- **Q-3** Quelle protection du contenu est réaliste sans clé lisible ? **Tranchée** : signature sans clé lisible par défaut ; clé propre à chaque jeu au choix (DEC-300, point 2).
- **Q-4** Comment un auteur ouvre-t-il une commande à un joueur ? **Tranchée sur le principe** : liste explicite (DEC-300, point 3) ; console absente par défaut, protégée par un droit si l'auteur l'active (DEC-144). La finesse de la liste relève du design des commandes.
- **Q-5** La notarisation fait-elle partie de la commande ? **Tranchée** : oui (DEC-300, point 5).
- **Q-6** Quel niveau de compression livre-t-on par défaut, et qui décide quand le temps de démarrage prime ? **Ouverte.**
- **Q-7** Où se range l'index d'un jeu : un seul fichier lu en une fois, ou un index par partie livrable ? **Ouverte.**
- **Q-8** Comment tester une build de distribution sans la signer ni l'archiver à chaque essai ? **Ouverte.** (DEC-300, point 1, fixe seulement le défaut de développement ; DEC-113 donne deux sorties « test » et « production ».)
- **Q-9** Le jeu livré garde-t-il un chemin de lecture de fichiers libres, pour les mods et pour les essais ? **Tranchée** : fichiers libres seulement en développement (DEC-300, point 6) ; mods par WebAssembly seulement (DEC-203). Reste au design : où le jeu cherche les paquets de mods.
- **Q-10** Le rapport de plantage est-il envoyé, et par qui, avec quel consentement ? **Ouverte** (le rapport local est tranché, DEC-300 point 7 ; l'envoi ne l'est pas).
- **Q-11** (nouvelle) Quel profil de signature Mac par défaut : direct (Developer ID, runtime durci, notarisé, réseau libre) ou magasin (bac à sable, droits réseau déclarés) ? **Ouverte.**
- **Q-12** (nouvelle) Le fichier de réglages du joueur peut-il modifier n'importe quel réglage, ou seulement ceux que l'auteur déclare modifiables ? **Ouverte** (DEC-127 fixe le format JSON, pas la portée).

État de l'art au 2026-12-18 (preuves publiées et recommandations pour Q-6, Q-7, Q-8, Q-10, Q-11, Q-12, questions Q-13 à Q-19) : [022 démarrage, archives, compression, correctifs](022-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18.md) et [023 signature, plantage, brevets](023-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18-signature-plantage-brevets.md).

## 15. Limites de cette spec

- **Lu** : la commande de production (ordre, options, trois lancements d'xcodebuild) ; la mise en place (manifestes, configuration filtrée, fichier de ligne de commande, fabrication des archives et des conteneurs, options de compression, de chiffrement et de signature) ; les valeurs livrées des réglages d'empaquetage, avec la règle « la configuration livrée l'emporte sur les commentaires du code » ; Mac, Apple, Windows, Linux, Android, iOS dans l'outil d'automatisation ; le projet Xcode généré (signature, droits, version, synchronisation de l'arbre, phase d'archive) ; les droits livrés et la fiche d'identité ; la résolution des fenêtres Mac ; les configurations de build et leurs défauts ; le retrait des symboles Apple et Linux ; le démarrage Mac ; le montage des archives (ordre, priorité, nom des correctifs, index, élagage, option sans archive) ; les erreurs de signature ; la configuration par couches, binaire et générée ; le dossier de mods ; les dossiers de données du joueur par plateforme ; la notion d'« installé » ; le gestionnaire de plantage Mac, Windows et Unix et le client de rapport ; la clé de chiffrement et de signature ; le système de sauvegarde ; le format de pied d'archive, d'en-tête de conteneur et de table de contenu à la demande ; la requête à la demande.
- **Lu en survol** : le protocole du contenu à la demande (adresse et plages lues ; réessais, cache d'installation et défragmentation non lus) ; le client de rapport (valeurs livrées seulement) ; Android et iOS (valeurs livrées et étapes, pas leur code interne).
- **Non lu, avec la raison** :
  - Xbox, PlayStation : source absente de l'arbre lu.
  - Lanceur d'amorçage Windows (installation des prérequis, bibliothèque d'entrée) : le source du lanceur n'est pas dans l'arbre ; seules ses ressources sont lues.
  - Effet réel observé du bac à sable et de la haute résolution sur un jeu lancé : l'app de référence n'a pas été lancée ; les effets viennent de la documentation d'Apple.
  - Chemins de fichiers sources dans un exécutable livré (comparaison avec DEC-067) : aucun binaire Shipping sur la machine.
  - Temps réel de chaque étape de la commande : mesure interdite à une spec.
- **`[à vérifier]`** (reste ouvert) : la durée d'un lancement d'xcodebuild (10) ; qui lance les installateurs de prérequis Windows (4.6) ; l'effet sur un fichier réel du retrait de symboles (F1 : l'outil est documenté, le fichier n'est pas observé) ; la présence de chemins de fichiers sources dans l'exécutable (EX-3).
- Dépend de : `assets-registre-et-cook`, `assets-chargement-et-streaming`, `shaders-et-pipelines`, `modules-et-build`, `presentation-et-latence`, `script-et-code-de-jeu`.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Produire l'application d'une cible (étapes, options) | action | ligne de commande, bouton d'éditeur | oui | Pas d'API distante lue. |
| Choisir configuration, architecture, format de conteneur, compression | réglage | réglages du projet, ligne de commande | oui | |
| Lire la progression de la commande | lecture | journal en texte | partiel | Pas d'événement structuré. |
| Annuler la commande | action | interruption du processus | partiel | |
| Lister les cibles et les appareils | lecture | ligne de commande | oui | |
| Générer les symboles séparés | action | script de ligne de commande, phase d'archive | oui | |
| Choisir l'identité de signature, l'équipe, les droits | réglage | fichier de configuration | oui | |
| Archiver pour distribution | action | option de la commande | oui | Résultat dans la bibliothèque d'Xcode. |
| Notariser | action | **aucune pour un jeu** | non | Seule une tâche de graphe de build pour une image disque. |
| Générer et tourner les clés de chiffrement | action | utilitaire de ligne de commande | oui | Fichier de configuration du projet. |
| Lancer le jeu livré avec une ligne de commande | action | processus | oui | |
| Lister les archives montées | lecture | console de développement | partiel | Absent en Shipping. |
| Monter ou démonter une archive | action | code, console de développement | partiel | Délégués de code. |
| Brancher une réaction à une erreur de signature | réglage | code de jeu | non | Aucun traitement par défaut. |
| Lire où sont écrites les données du joueur | lecture | code | non | |
| Dossier d'archives supplémentaire | réglage | ligne de commande, hors Shipping | oui | |
| Interdire des arguments de ligne de commande | réglage | build (inactif par défaut) | non | Compilé dans l'exécutable. |
| Envoi implicite d'un rapport de plantage | réglage | configuration moteur | oui | Hors éditeur seulement ; adresse vide par défaut. |
| Activer la haute résolution d'un jeu Mac | réglage | fiche d'identité et réglage d'interface | oui | Deux endroits. |
| Activer la configuration binaire | réglage | réglage d'empaquetage | oui | Éteinte par défaut. |
| Hôtes de contenu à la demande | réglage | code de jeu ; ligne de commande hors Shipping | non | Non lisibles d'un fichier. |

Trous à ne pas reproduire : progression et annulation sans canal structuré ; la protection du contenu et la liste d'arguments approuvés ne sont réglables qu'à la compilation ; l'emplacement des données du joueur se lit seulement par du code ; le nom du dossier de société est figé dans le moteur ; la clé de chiffrement est un littéral compilé ; la notarisation d'un jeu n'a aucune action ; les hôtes du contenu à la demande ne se règlent que par du code en Shipping.
