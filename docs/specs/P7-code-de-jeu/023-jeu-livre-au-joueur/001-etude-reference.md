# Spec — Le jeu livré : empaquetage, signature, symboles, démarrage

| | |
|---|---|
| **Chantier** | P7 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-05 |
| **Modules de l'app de référence parcourus** | AutomationTool (commande de production, mise en place des fichiers, plateformes Mac et Apple), l'outil de compilation de l'app de référence (chaîne d'outils Apple, projet Xcode généré, règles de cible), Projects (descripteurs), Launch (démarrage Mac et boucle du moteur), PakFile, IoStoreUtilities, Core (conteneurs d'E/S, ligne de commande, chemins, application, divers Mac), DeveloperToolSettings (réglages d'empaquetage), Engine (système de sauvegarde, en lecture de surface) ; en survol : IoStore à la demande |
| **Design associé** | `docs/design/application-native.md` |

## 1. Périmètre

Cette spec décrit ce qu'est un jeu livré pour l'app de référence : ce que la commande de production fait, dans quel ordre, de la compilation au dossier ou à l'archive remis à un joueur ; comment le contenu est rangé, compressé, chiffré et signé ; ce que la configuration de livraison retire de l'exécutable ; comment les symboles de débogage sont séparés ; comment l'application est signée sur Mac ; ce qui se passe du double-clic à la première image ; où le jeu écrit ses données de joueur ; comment un plantage est rapporté ; comment un correctif ou un contenu à la demande s'ajoute.

Le cadre est la machine de référence, donc macOS en premier. Windows et Linux ne sont décrits que là où leur chemin diffère et a été lu ; Android, iOS, Xbox et PlayStation ne sont pas lus.

Elle laisse à d'autres specs : le cook lui-même et le format des paquets cookés (`assets-registre-et-cook`), le chargement et le flux des assets à l'exécution (`assets-chargement-et-streaming`), l'ordre des modules au démarrage et le découpage du build (`modules-et-build`), la bibliothèque de shaders et le cache de pipelines (`shaders-et-pipelines`), la logique de jeu et son rechargement (`script-et-code-de-jeu`), la présentation et les langues d'un jeu (`presentation-et-latence`).

## 2. Rôle du système

La chaîne de livraison de l'app de référence :

- fabrique, depuis un projet, un jeu qui tourne sans l'éditeur ni les sources : compilation, cuisson, mise en place (staging), empaquetage, archivage ;
- choisit, par une configuration de build, ce qui reste dans l'exécutable : journaux, vérifications, console, outils de profilage ;
- range le contenu cuit dans des archives et conteneurs (compression, chiffrement, signature, découpage en parties livrables) ;
- sépare les symboles de débogage de l'exécutable livré ;
- fait signer l'application et prépare son archive de distribution ;
- fixe où le jeu lit son contenu et écrit les données du joueur ;
- installe, au plantage, un rapport local et, si présent, un client de rapport ;
- permet d'ajouter du contenu après coup : correctifs, parties téléchargées au premier lancement, contenu à la demande.

Tout le reste dépend de la décision de ce système : un jeu qu'on ne sait pas livrer n'existe pas.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Packaging | l'ensemble des étapes qui mènent du projet à un jeu livrable | La commande tient les étapes : compiler, cuire, mettre en place, empaqueter, archiver, déployer, lancer, rapatrier un fichier. |
| Staging | rassembler dans un dossier tout ce que le jeu livré contient | Sépare les fichiers qui entrent dans des archives et ceux qui restent libres. |
| Cook | convertir le contenu pour une plateforme | Voir `assets-registre-et-cook`. |
| Pak | archive de fichiers avec index, compression, chiffrement et signature facultatifs | Format historique, encore monté par le jeu moderne. |
| IoStore | conteneur adressé par identifiants de morceaux, avec table des matières | Format par défaut de la voie moderne ; coexiste avec le pak. |
| Chunk | partie livrable : un groupe de contenu destiné à une archive séparée | Sert aux installations en flux et aux correctifs. |
| Patch pak | archive de correctif qui l'emporte sur l'archive de base | Priorité portée par le nom. |
| Shipping, Development, Test, Debug | configurations de build | Shipping retire journaux, vérifications, console. |
| dSYM | dossier de symboles de débogage d'Apple, séparé de l'exécutable | Sert à lire une pile de plantage. |
| Xcode, xcodebuild | l'environnement et l'outil de ligne de commande d'Apple | La signature et l'assemblage de l'application Mac passent par eux. |
| Signature de code, notarisation | preuve d'origine d'une application, puis contrôle d'Apple | Sans la seconde, le système d'Apple refuse ou avertit au premier lancement [à vérifier pour un jeu]. |
| Crash reporter | processus séparé qui reçoit les informations d'un plantage | Absent par défaut des projets avec code. |
| Contenu à la demande | conteneurs téléchargés par réseau pendant le jeu | Survol seulement. |

## 4. Flux de bout en bout

### 4.1 De la commande de production à l'application livrée (Mac)

1. **Une commande, huit étapes.** L'outil d'automatisation reçoit le projet, la plateforme, la configuration et des options, puis enchaîne toujours dans le même ordre : compiler, cuire, mettre en place, empaqueter, archiver, déployer, lancer, rapatrier un fichier. Chaque étape se saute par une option (« rien à refaire » : cuit déjà, mis en place déjà). La carte de départ vient de la configuration du projet (réglage de carte par défaut du jeu) ; à défaut, une carte d'entrée du moteur.
2. **Compiler.** Selon le réglage du projet, la compilation est faite « si le projet contient du code » (valeur livrée) ; un projet sans code ne compile rien et reçoit un exécutable générique du moteur, renommé. La configuration de build par défaut des réglages d'empaquetage est **Development**, pas Shipping ; la configuration Shipping n'est choisie que si l'on demande une build de distribution (valeurs livrées). L'architecture Mac est par défaut « universelle » dans la configuration livrée, et « celle de la machine » pour le développement ; une demande de distribution impose les architectures de distribution du projet, sauf pour l'éditeur (code, plateforme Mac).
3. **Cuire.** Voir `assets-registre-et-cook`. La mise en place relit la sortie du cook, soit dans un dossier, soit dans un service de stockage local (valeur livrée : le service est actif).
4. **Mettre en place.** Dans l'ordre : écrire un fichier de ligne de commande à ranger avec le jeu ; préparer le service de stockage ; lancer des commandes d'avant mise en place ; dresser le manifeste de tous les fichiers (contenu cuit, bibliothèque de shaders, configuration, localisation des seules cultures retenues, films, fichiers de plugins, produits du build, fichiers de débogage) ; nettoyer le dossier de mise en place ; fabriquer les archives ; copier les fichiers libres ; passer le crochet de la plateforme ; signer si demandé. Les fichiers sont classés en trois groupes : ceux qui vont dans les archives, ceux qui restent libres à côté, et les fichiers de débogage.
5. **Fabriquer les archives.** Un fichier de réponse est écrit pour chaque archive : compression par fichier (sauf extensions exclues par réglage, films, bibliothèques de shaders compilées, caches de pipelines) ; chiffrement par fichier selon trois interrupteurs (tout, les paquets d'assets, la configuration) moins les extensions exclues ; chiffrement de l'index en option ; signature en option ; fichiers d'ordre de lecture fournis par des profils de jeu. Avec le conteneur moderne, un conteneur global (tables de noms et de scripts) est fabriqué et monté en premier ; les archives de l'ancien format restent écrites pour les fichiers qui n'ont pas de paquet (valeur livrée : les deux formats sont actifs). Les options de compression livrées sont : Oodle, méthode Kraken, niveau 7 en distribution et 4 sinon, et on ne garde la compression que si elle gagne au moins un kilo-octet et cinq pour cent (configuration livrée). L'outil de conteneur a, de son côté, des défauts distincts : méthode zlib, blocs de 64 kibioctets alignés sur 64 kibioctets, alignement de 16 kibioctets pour la projection mémoire (code) ; le réglage du projet l'emporte.
6. **Passer le crochet Apple après copie.** L'exécutable du jeu est retiré du dossier de mise en place (il n'est pas l'application livrée) ; un fichier marqueur est déposé à sa place car le runtime a besoin que le dossier existe pour retrouver son répertoire de base (constat de lecture) ; puis l'outil lance **xcodebuild** sur un projet Xcode que le moteur génère à la volée, en mode « mise en place », avec le dossier de mise en place passé par variable d'environnement.
7. **Empaqueter.** Les fichiers de gestionnaire de dossier (`.DS_Store`) sont supprimés de la mise en place ; xcodebuild est relancé : en **construction** pour un jeu de développement (le résultat est une application autonome rangée près de l'exécutable) ; en **archive** pour une distribution (le résultat est une archive d'Xcode, rangée dans la bibliothèque d'archives de l'utilisateur, ou à l'endroit demandé si l'extension de l'archive est la bonne). C'est ici que l'application est assemblée, que sa fiche d'identité est écrite, que ses ressources sont copiées et qu'elle est **signée** (voir 4.3).
8. **Archiver et déployer.** Archiver copie l'archive ou l'application vers le dossier demandé (`createappbundle` pour le format « application » plutôt que les fichiers libres). Déployer n'a pas de sens pour une application de bureau [à vérifier].

### 4.2 Du double-clic à la première image

1. **Processus.** L'application Mac démarre un thread d'interface (Cocoa) et lance le moteur sur un **thread de jeu distinct**. Pour une cible jeu, la ligne de commande reçoit toujours une option qui dit « installé » : le jeu écrit ses données chez l'utilisateur, jamais dans l'application (commentaire du code). Le gestionnaire de plantage complet est installé sauf sous débogueur ou sur machine de build.
2. **Ligne de commande.** Elle vient des arguments du processus. Le moteur sait ajouter le contenu d'un fichier désigné par un argument, et applique des alias définis par la configuration. Le fichier de ligne de commande rangé avec le jeu est copié dans l'application par l'étape Xcode ; **sa lecture par le démarrage de bureau n'a pas été retrouvée** [à vérifier]. Le moteur peut filtrer la ligne de commande par une liste d'arguments approuvés ; la liste est **inactive** dans la valeur du code. En Shipping, une ligne trop longue ou avec un tiret typographique est une erreur fatale sans boîte de dialogue.
3. **Entrées-sorties et archives.** Initialisation du répartiteur d'E/S ; préparation du texte localisé ; préparation de la bibliothèque de shaders ; puis le système de fichiers est empilé : couche réseau si demandée, **couche d'archives** si l'on trouve au moins une archive (ou si la cible l'exige), lecture en cache, bac à sable, traces. Le conteneur global est monté d'abord (avec vérification de signature de blocs si elle est active).
4. **Montage.** Les dossiers d'archives sont, dans cet ordre : un dossier ajouté par argument (**hors Shipping seulement**), le dossier d'archives du contenu du projet, celui des données enregistrées du projet, celui du contenu du moteur. Les archives trouvées sont triées par nom décroissant et montées. Une archive dont la clé de chiffrement n'est pas encore connue est **différée**. La priorité de lecture vient du dossier (quatre niveaux : archives du jeu par son nom, contenu du projet, contenu du moteur, données enregistrées) et, pour un correctif, d'un suffixe de nom : plus le numéro de correctif est haut, plus il l'emporte. Une option de ligne de commande qui désactive les archives est honorée **sans condition de configuration** [à vérifier en Shipping] : le jeu lit alors les fichiers libres s'ils existent.
5. **Configuration, rendu, shaders.** La configuration est lue (option de « configuration binaire » pour la charger plus vite ; valeur par défaut non lue). La bibliothèque de shaders de la plateforme est ouverte ; le cache de pipelines est initialisé, son ouverture étant **différée** jusqu'à ce que les bibliothèques de contenu soient montées. Voir `shaders-et-pipelines` pour ce que l'on précompile.
6. **Écrans de démarrage.** Un gestionnaire d'écrans de pré-chargement joue un écran de démarrage personnalisé puis des écrans de chargement, le temps que les modules de phase suivante se chargent (voir `modules-et-build`, 4.2). Une image de démarrage fournie par le projet est copiée dans l'application.
7. **Registre d'assets.** Le registre allégé fabriqué par le cook est chargé (voir `assets-registre-et-cook`).
8. **Première image.** Le moteur entre dans sa boucle ; la première carte est ouverte.

### 4.3 La signature d'une application Mac

1. Le projet Xcode généré porte l'équipe, le préfixe d'identifiant, l'identité de signature, les droits (« entitlements »), la catégorie d'application, la cible de déploiement et la version. Les valeurs livrées sont : **signature automatique active**, équipe vide, préfixe de société factice, identifiant d'application dérivé du préfixe et du nom du produit, catégorie « jeux », identité manuelle « Apple Development » (configuration livrée).
2. Si la signature automatique est active et qu'on n'est pas sur une machine de build, le moteur contrôle d'abord que les certificats de l'équipe sont installés ; sinon il le dit et continue (message). Il demande à xcodebuild de mettre à jour au besoin les profils de provisionnement.
3. Les droits : un jeu en Shipping reçoit par défaut un **bac à sable sans réseau** ; un build de développement un fichier de droits plus large, prévu pour un serveur ; d'autres variantes existent (client réseau, sans restriction, intégré). Deux fiches de confidentialité d'application (Mac et iOS) sont prévues.
4. La fiche d'identité de départ déclare : accès réseau arbitraire autorisé, et **non compatible haute résolution**, valeurs livrées d'un gabarit ; elle déclare aussi que l'application n'emploie pas de chiffrement soumis à déclaration.
5. Avant l'archive, les chemins de recherche de bibliothèques (RPATH) que le système refuse parce que leurs dossiers n'existent pas dans l'application sont retirés de l'exécutable.
6. La **notarisation** n'est pas une étape de la commande de production d'un jeu : le code lu ne la contient que sous forme d'une tâche de graphe de build pour une image disque, à usage de distribution du moteur et de ses outils [à vérifier pour un jeu].

### 4.4 Chemin « rien ne change »

- La cuisson incrémentale (voir `assets-registre-et-cook`) et un dossier de mise en place conservé évitent de refaire le cook ; la mise en place ne conserve que les archives existantes si on le demande (« ne pas nettoyer »). Une compilation inchangée est reprise telle quelle par le build.
- Le déploiement itératif ne copie vers un appareil que les fichiers qui diffèrent (manifestes de fichiers obsolètes et de delta). Pour un jeu de bureau sur la machine de développement, ce chemin n'est pas utilisé [à vérifier].

### 4.5 Chemins d'erreur

- Pas d'archive trouvée au démarrage : le moteur lit les fichiers libres ; il prévient les abonnés qu'aucune archive n'est montée mais ne s'arrête pas.
- Archive signée dont un bloc ne correspond pas : l'erreur est diffusée aux abonnés ; sa conséquence est celle que le jeu a choisie [à vérifier].
- Clé de chiffrement absente : l'archive est mise en attente, pas rejetée ; ses assets manquent jusqu'à l'arrivée de la clé.
- Certificat manquant à la signature : message, puis xcodebuild échoue ou signe autrement selon le mode.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | projet, plateforme, configuration, options de la commande | l'auteur ou une machine de build | une fois par livraison | Aucune API distante ; la commande est un programme de ligne de commande. |
| entrée | réglages d'empaquetage du projet (plusieurs dizaines de champs : configuration, format de conteneur, compression, chiffrement, parties livrables, culture, prérequis, rapport de plantage, répertoires toujours ou jamais cuits ou mis en libre) | éditeur ou fichiers de configuration | à chaque livraison | Section de configuration à un nom historique, conservé pour compatibilité. |
| entrée | réglages Apple : signature, équipe, préfixe, droits, catégorie, architecture, version | fichiers de configuration | à chaque livraison | Le marché de l'App Store passe par une archive Xcode. |
| entrée | clés : chiffrement (32 octets), signature de contenu | fichier de configuration du projet, généré par un utilitaire | à la compilation et à l'archivage | La clé de chiffrement est copiée **en clair dans l'exécutable** (4.2, F2). |
| sortie | application Mac signée ou archive Xcode | joueur, magasin | par livraison | Le dossier de mise en place sert de source. |
| sortie | archives et conteneurs de contenu, bibliothèque de shaders, registre allégé, configuration filtrée, localisation | l'application | par livraison | |
| sortie | symboles de débogage séparés (dSYM) | l'auteur | par livraison | Générés par un script à part ; non livrés au joueur. |
| sortie | journal de la commande, manifestes de mise en place | l'auteur | par livraison | |
| entrée (runtime) | ligne de commande, fichier de ligne de commande, configuration binaire | le joueur, le lanceur | au démarrage | Voir 4.2. |
| sortie (runtime) | données de joueur : sauvegardes, réglages, journaux, rapports de plantage | disque de l'utilisateur | pendant le jeu | Voir 7. |
| sortie (runtime) | rapport de plantage dans un dossier daté et lancement du client de rapport | l'auteur | au plantage | |

## 6. Modèle d'exécution

- **Côté auteur**, la commande est un programme séquentiel qui lance des processus : outil de build, cook, outil d'archive, xcodebuild, strip, dsymutil. Les étapes sont strictement ordonnées ; le parallélisme est celui de chaque outil. La génération de symboles est parallèle par binaire, triée par taille décroissante. Sur Mac, deux passes de xcodebuild entourent la mise en place.
- **Côté joueur**, deux threads (interface et jeu), puis ceux du moteur. La lecture des archives passe par un cache de lecture anticipée sur un thread propre quand le système permet le multi-thread, désactivé quand on journalise l'ordre de lecture. Les lecteurs synchrones inutilisés sont relâchés après un délai de quelques secondes (valeur du code, réglable).
- **Le gestionnaire de plantage** tourne dans le contexte du signal : il écrit un dossier de rapport, capture le contexte de tous les threads, puis lance un processus séparé de client de rapport sans attendre le résultat.

## 7. Mémoire

- Chaque archive montée garde **un index complet** de ses fichiers en mémoire, avec la possibilité d'élaguer l'index des noms quand le chemin de recherche par empreinte existe ; l'élagage se déclenche par code seulement après l'initialisation du moteur [à vérifier : défaut]. Les archives montées sont donc un coût proportionnel au nombre de fichiers et d'archives.
- Le cache de lecture anticipée a ses blocs « chauds » et « froids » et se vide quand on le demande ; sa taille est un réglage.
- Une signature de contenu active oblige à relire et hacher chaque bloc ; coût en E/S et en temps de processeur.
- La clé de chiffrement est présente dans la mémoire du processus pendant toute sa vie.
- Les sauvegardes sont lues en entier dans un tableau d'octets, puis désérialisées.
- **Où le jeu écrit.** Sur Mac, toujours dans le dossier « Application Support » de l'utilisateur, sous un sous-dossier de société **codé en dur** puis le nom du projet. Sur un autre bureau, une build Shipping non serveur est considérée « installée » par défaut (code) et suit la même règle ; une build de développement écrit à côté de l'exécutable sauf si on le lui demande.

## 8. Invariants

- **INV-1** L'étape de mise en place est la seule source de ce que contient le jeu livré : tout fichier du jeu y a un manifeste.
- **INV-2** L'ordre des étapes est fixe : compiler, cuire, mettre en place, empaqueter, archiver.
- **INV-3** Une archive de correctif l'emporte sur toute archive de base de même contenu ; entre deux correctifs, le plus récent l'emporte.
- **INV-4** Un jeu en Shipping n'a ni console, ni vérifications actives, ni journal, ni outils de profilage de GPU, par défaut ; un auteur peut les rallumer par réglage de cible.
- **INV-5** Les fichiers de configuration passent par deux listes (autorisés, interdits) et par des règles de nom ; tout autre est publié avec un avertissement (voir F6).
- **INV-6** Une archive chiffrée dont la clé est inconnue n'est ni lue ni rejetée ; elle est différée.
- **INV-7** Une ligne de commande ajoutée à la main ne peut pas ajouter de dossier d'archives en Shipping.

## 9. Cas limites et pièges

- **CL-1** *Jeu de développement ≠ jeu livré.* La configuration par défaut de l'empaquetage est Development. Les journaux, les vérifications, le dossier d'archives supplémentaire passé en argument et plusieurs commandes de développement y existent. Un joueur de test qui n'a jamais lancé la configuration Shipping n'a pas testé le jeu livré.
- **CL-2** *Archives absentes.* Le moteur lit alors les fichiers libres du dossier de mise en place. Un paquet cassé (archives non copiées) peut donc sembler fonctionner sur la machine de l'auteur.
- **CL-3** *Le dossier de base d'un Mac.* Le runtime a besoin d'un dossier de binaires, même vide, pour retrouver sa racine. La commande y dépose un fichier marqueur et supprime le binaire.
- **CL-4** *Chemins de recherche de bibliothèques.* L'exécutable est lié avec tous les chemins possibles ; le système d'Apple refuse ceux qui pointent vers des dossiers absents ; la commande les retire avant l'archive. Une application construite autrement garde ces chemins.
- **CL-5** *Plusieurs architectures.* « Universel » double le temps de compilation et la taille de l'exécutable ; les bibliothèques tierces peuvent exiger une version à liens symboliques, remplacée par une copie du moteur pour l'App Store.
- **CL-6** *Fichier de configuration nouveau.* Un fichier de configuration qui n'est ni autorisé ni interdit est **publié** avec un avertissement (F6).
- **CL-7** *Même nom de fichier, deux niveaux.* La commande classe les fichiers selon des listes de répertoires « toujours en archive » ou « toujours libres » ; un fichier mal classé n'est pas lisible là où le jeu le cherche.
- **CL-8** *Clé inconnue au montage.* Sans les clés de chiffrement des archives, les assets chiffrés manquent sans erreur nette ; avec une clé fournie en retard, le montage reprend.
- **CL-9** *Commande de console.* La console est absente en Shipping, mais l'exécution de commandes par ligne de commande ou par fonction reste active par défaut (F3).
- **CL-10** *Localisation.* Seules les cultures cuites et mises en place sont livrées : par défaut, l'anglais seul ; une langue demandée à l'exécution sans avoir été mise en place n'existe pas.
- **CL-11** *Synchronisation des signatures de contenu.* Signer et chiffrer l'index d'une archive oblige à fournir les clés à la commande et au jeu ; une clé qui change invalide les archives déjà diffusées.
- **CL-12** *Sans Xcode.* Il n'y a pas de chemin sans Xcode pour assembler l'application Mac, sauf d'une enveloppe de lancement plus ancienne, qui n'est plus le chemin principal [à vérifier].

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Compilation d'un jeu en Shipping | travail inutile | à chaque livraison complète | taille du code ; double en universel |
| Compression par niveau de qualité | thread | à la fabrication des archives | taille du contenu ; niveau 7 en distribution |
| Génération des symboles | thread, E/S | après la compilation | nombre et taille des binaires ; un processus par binaire |
| Deux passes de xcodebuild | thread, I/O | par livraison | une constante élevée, indépendante de la taille du jeu [à vérifier] |
| Montage des archives | I/O, allocation | au démarrage, avant la première image | nombre d'archives et de fichiers |
| Vérification de signature de contenu | thread, CPU | à la lecture de chaque bloc | volume lu |
| Lecture anticipée | thread, mémoire | pendant le jeu | nombre de requêtes |
| Génération d'un rapport de plantage | I/O | au plantage | nombre de threads |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `LVR-F1` | Le retrait des symboles en Shipping sur Mac n'enlève que les informations de débogage : la table des noms de fonctions peut rester | La commande d'Apple est lancée avec l'option « symboles de débogage » seulement ; l'option qui retire aussi les noms locaux n'est ajoutée que pour les bibliothèques dynamiques et pour iOS | L'exécutable livré garde des noms lisibles ; l'effet réel sur le fichier n'a pas été observé [à vérifier] | hors liste | haute |
| `LVR-F2` | La clé de chiffrement du contenu est un littéral de 32 octets compilé dans l'exécutable | La clé est injectée comme définition de compilation, puis recopiée par une fonction de rappel au démarrage | Quiconque lit l'exécutable retrouve la clé et déchiffre les archives ; le chiffrement ne protège donc que des lecteurs peu outillés | hors liste | haute |
| `LVR-F3` | En Shipping, la console disparaît mais l'exécution de commandes reste autorisée par défaut | Le réglage de cible « autoriser les commandes en Shipping » vaut vrai ; la liste d'arguments approuvés de la ligne de commande est inactive | Un joueur peut lancer des commandes de moteur par la ligne de commande ou par des fonctions exposées ; la surface exposée n'est pas décidée par l'auteur | hors liste | haute |
| `LVR-F4` | Le jeu de développement est la livraison par défaut ; la distribution est un état à part | Configuration d'empaquetage « Development » dans les valeurs livrées ; Shipping demandé par « pour la distribution » | Essais faits sur un autre binaire que celui remis au joueur ; écarts de comportement et de performance | D14 | moyenne |
| `LVR-F5` | La production de l'application Mac passe par un projet Xcode généré, deux appels à xcodebuild, des outils de ligne de commande séparés pour les symboles et la signature | Chaîne de scripts qui génère un projet, le fait construire, et défait une partie du résultat (le binaire de la mise en place) | Dépendance d'Xcode et d'un compte Apple ; lenteur fixe ; échecs difficiles à lire ; sur machine de build, des certificats à installer | D10 | moyenne |
| `LVR-F6` | Un fichier de configuration non listé est publié avec un simple avertissement | La décision par défaut est « mettre en place » quand ni liste d'autorisation ni liste d'interdiction ne le citent | Des réglages d'éditeur ou des secrets peuvent partir chez le joueur ; l'auteur doit lire les avertissements | hors liste | moyenne |
| `LVR-F7` | Le dossier de données du joueur porte un nom de société figé (celui de l'app de référence) | Chaîne en dur dans la plateforme Apple, assortie d'un commentaire du source qui dit qu'elle devrait venir du nom de l'éditeur | Données mêlées aux autres jeux de la même société ; valeur impossible à changer sans modifier le moteur | hors liste (règle n°4) | moyenne |
| `LVR-F8` | Fiche d'identité Mac livrée : « non compatible haute résolution » et accès réseau arbitraire | Gabarit de plist avec ces deux valeurs | Rendu possiblement en basse résolution du système et un réseau sans restriction d'application [à vérifier l'effet réel] | hors liste | moyenne |
| `LVR-F9` | Notarisation absente de la chaîne d'un jeu | Aucune étape de la commande de production ne l'appelle | L'auteur doit la faire à la main pour une distribution hors magasin [à vérifier] | hors liste | moyenne |
| `LVR-F10` | Trois systèmes de stockage coexistent : archives, conteneurs et service de stockage local ; plus le contenu à la demande | Évolution par couches sans retrait de l'ancien format | Deux formats à tenir, deux chemins de montage, deux jeux d'options de compression, chiffrement et signature | hors liste | basse |
| `LVR-F11` | Le montage dépend du nombre d'archives et garde chaque index en entier | Index complet par archive, élagage partiel et optionnel | Démarrage et mémoire proportionnels au nombre de fichiers | D13 | moyenne |
| `LVR-F12` | Un rapport de plantage n'a de sens que si un client de rapport est livré, et il ne l'est pas par défaut pour un projet avec code | Réglage de rapport de plantage vrai seulement par défaut pour les projets sans code ; un envoi sans surveillance est coupé dans les versions « sous licence » | Sans configuration, un plantage laisse seulement un dossier local ; la lecture de la pile exige les symboles gardés par l'auteur | hors liste | moyenne |
| `LVR-F13` | Le dossier d'archives supplémentaire passé en argument n'est refusé qu'en Shipping ; l'option « sans archive » ne l'est pas | Les gardes de compilation couvrent le premier cas seulement | Un joueur peut remplacer du contenu par des fichiers libres [à vérifier] | hors liste | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Exécuter le jeu de développement comme jeu par défaut, et la distribution comme variante.
- Mettre dans l'exécutable la clé qui protège le contenu.
- Laisser la ligne de commande et les commandes ouvertes par défaut en livraison.
- Dépendre d'un projet d'environnement de développement tiers généré à la volée pour assembler une application.
- Supprimer après coup un binaire de la mise en place pour qu'un autre outil le reproduise.
- Publier tout fichier non interdit.
- Garder deux formats d'archive et trois lieux de stockage pour un même contenu.
- Fixer un nom de société dans le chemin des données du joueur.
- Écrire une valeur de gabarit « non haute résolution » comme défaut d'une application graphique moderne.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Une commande, des étapes sautables.** On peut rejouer seulement la mise en place ou l'empaquetage ; chaque étape est nommée.
- **Les configurations sont tranchées à la compilation** : Shipping n'a ni journal, ni vérifications, ni console, ni marqueurs de GPU par défaut ; ce qui est retiré n'existe plus dans le code.
- **Priorités de lecture lisibles** : un correctif se reconnaît à son nom et l'emporte ; plusieurs numéros de correctifs s'empilent.
- **Archives partielles** : on peut monter une archive plus tard, quand la clé arrive ; le montage ne bloque pas pour autant.
- **Signature de contenu et chiffrement d'index** disponibles.
- **Séparation des symboles** : un script produit les symboles par binaire, en parallèle, et un format « plat » facile à copier.
- **Rapport de plantage hors processus** : le client de rapport n'est pas dans l'application qui plante ; le dossier de rapport contient le contexte de tous les threads.
- **Installation chez l'utilisateur** : les données du joueur vont dans un dossier utilisateur, pas dans l'application.
- **Parties livrables** : le contenu se découpe en parties pour des installations en flux, des correctifs et du contenu à la demande.
- **Un paquet de développement sans compilation de plugin** : les projets sans code reçoivent un exécutable générique.

## 14. Exigences et questions pour le design

**Exigences**

- **EX-1** Une commande unique produit l'application d'une cible, rend sa progression et s'annule ; ses étapes se rejouent séparément ; rien n'est refait quand rien n'a changé.
- **EX-2** La configuration de livraison est celle qui est lancée par défaut pour tester un paquet ; la configuration de développement est une variante nommée.
- **EX-3** L'exécutable livré ne contient ni nom de symbole, ni chemin de la machine de build, ni message de diagnostic ; les symboles séparés sont conservés par l'auteur ; un test le prouve.
- **EX-4** La protection du contenu ne repose pas sur une clé lisible dans le programme.
- **EX-5** Un jeu livré n'expose que les commandes que l'auteur a laissées ouvertes ; l'accès par ligne de commande suit la même liste.
- **EX-6** Aucun fichier n'est publié sans avoir été explicitement classé ; une règle par défaut dit non.
- **EX-7** Les données du joueur vont dans le dossier utilisateur de la plateforme, sous un nom que l'auteur choisit, et le jeu ne les écrit jamais dans l'application.
- **EX-8** La signature, les droits, la fiche d'identité et la notarisation (là où la plateforme l'exige) sont des étapes de la même commande, avec des valeurs réglables, sans outil externe qu'il faille lancer à la main.
- **EX-9** Le démarrage d'un jeu livré ne compile aucun pipeline ni shader (voir `shaders-et-pipelines`) et dit combien de temps il met à la première image.
- **EX-10** La table des langues du projet (voir `presentation-et-latence`) est déclarée à la plateforme dans la fiche d'identité de l'application, et seules les langues retenues sont livrées.
- **EX-11** Les correctifs et les contenus ajoutés après coup se classent par priorité explicite, sans que le nom d'un fichier la porte.
- **EX-12** Un plantage laisse un rapport local lisible avec les symboles gardés par l'auteur, même sans client de rapport.

**Questions**

- **Q-1** Un seul format de conteneur, ou deux (un pour les paquets, un pour les fichiers libres) ?
- **Q-2** Qui garde les symboles séparés : l'auteur seul, ou un service de symboles ?
- **Q-3** Quelle protection du contenu est réaliste sans clé lisible : rien, une clé par jeu récupérée à l'activation, une signature seule ?
- **Q-4** Comment un auteur ouvre-t-il une commande à un joueur ? Quelle liste, et à quelle granularité ?
- **Q-5** La notarisation fait-elle partie de la commande, ou d'un outil de distribution séparé ?
- **Q-6** Quel niveau de compression livre-t-on par défaut, et qui décide quand le temps de démarrage prime ?
- **Q-7** Où se range l'index d'un jeu : un seul fichier lu en une fois, ou un index par partie livrable ?
- **Q-8** Comment tester une build de distribution sans la signer ni l'archiver à chaque essai ?
- **Q-9** Le jeu livré garde-t-il un chemin de lecture de fichiers libres, pour les mods et pour les essais ? Sous quelle condition ?
- **Q-10** Le rapport de plantage est-il envoyé, et par qui, et avec quel consentement ?

## 15. Limites de cette spec

- **Lu** : la commande de production (ordre, options), la mise en place (manifestes, configuration filtrée, fichier de ligne de commande, fabrication des archives et des conteneurs, options de compression, de chiffrement et de signature), les valeurs livrées des réglages d'empaquetage, les plateformes Mac et Apple de l'outil d'automatisation, le projet Xcode généré (signature, droits, version, copie du fichier de ligne de commande), les configurations de build et leurs défauts, le retrait des symboles Apple, la génération de dSYM, le démarrage Mac, le montage des archives, la notion d'« installé », le gestionnaire de plantage Mac, la clé de chiffrement.
- **Lu en survol** : le contenu à la demande (fichiers listés seulement, pas leur logique), les chemins Windows et Linux (signature de fichiers, prérequis), le système de sauvegarde (voir `script-et-code-de-jeu`, complément).
- **Non lu** : le format détaillé de l'index d'une archive, le protocole du contenu à la demande, la notarisation d'un jeu, l'effet réel des droits de bac à sable à l'exécution, la lecture du fichier de ligne de commande par le démarrage de bureau, l'installateur de prérequis Windows, l'empaquetage Linux, Android, iOS, Xbox, PlayStation, les chemins de fichiers sources présents dans l'exécutable livré (comparaison avec DEC-067 : aucune vérification faite sur l'app de référence), le temps réel de chaque étape.
- **`[à vérifier]`** : l'effet réel du retrait de symboles (F1), la prise en compte de l'option « sans archive » en Shipping (F13), l'effet de la déclaration « non compatible haute résolution » (F8), le rôle de l'étape de déploiement pour un jeu de bureau, l'élagage de l'index par défaut, la valeur par défaut de la configuration binaire, la notarisation d'un jeu empaqueté.
- **Lancer de l'app de référence** n'a pas été jugé nécessaire : toutes les affirmations viennent de la lecture.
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
| Générer les symboles séparés | action | script de ligne de commande | oui | |
| Choisir l'identité de signature, l'équipe, les droits | réglage | fichier de configuration | oui | |
| Archiver pour distribution | action | option de la commande | oui | Résultat dans la bibliothèque d'Xcode. |
| Générer et tourner les clés de chiffrement | action | utilitaire de ligne de commande | oui | Fichier de configuration du projet. |
| Lancer le jeu livré avec une ligne de commande | action | processus | oui | |
| Lister les archives montées | lecture | console de développement | partiel | Absent en Shipping. |
| Monter ou démonter une archive | action | code, console de développement | partiel | Délégués de code. |
| Lire où sont écrites les données du joueur | lecture | code | non | |
| Dossier d'archives supplémentaire | réglage | ligne de commande, hors Shipping | oui | |
| Interdire des arguments de ligne de commande | réglage | build (inactif par défaut) | non | Compilé dans l'exécutable. |
| Envoi implicite d'un rapport de plantage | réglage | configuration moteur | oui | Hors éditeur seulement. |

Trous à ne pas reproduire : progression et annulation sans canal structuré ; la protection du contenu et la liste d'arguments approuvés ne sont réglables qu'à la compilation ; l'emplacement des données du joueur se lit seulement par du code ; le nom du dossier de société est figé dans le moteur ; la clé de chiffrement est un littéral compilé.
