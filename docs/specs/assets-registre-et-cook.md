# Spec — Assets : identité, registre, données dérivées et cook

| | |
|---|---|
| **Chantier** | P4 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16, complétée le 2026-12-05 |
| **Modules UE parcourus** | AssetRegistry, CoreUObject (noms de paquets, chemins souples, redirections, sauvegarde de paquets, rechargement), DerivedDataCache, UnrealEd (cooker, domaine éditeur, réimport automatique), AssetTools, IoStoreUtilities, PakFile, Core (conteneurs d'E/S), TargetPlatform, Engine (clés de données dérivées des textures et des maillages), TextureBuild, Interchange (survol), Zen (configuration lue, serveur non lu) ; complément du 2026-12-05 : DirectoryWatcher (version macOS et cache de fichiers), UnrealEd (réimport automatique, miniatures), ContentBrowser, ContentBrowserData, CollectionManager, Engine (sérialisation cuite des textures, maillages statiques, matières, animations, sons, niveaux), SavePackage (retrait des objets éditeur), PakFile et Core (file de lecture, priorités de threads) |
| **Design associé** | `docs/design/assets.md` |

## 1. Périmètre

Cette spec couvre le chemin d'un asset depuis sa forme source jusqu'au contenu prêt à être livré :

- l'identité des assets (paquets, chemins, objets dans un paquet, références souples, redirections) ;
- le registre d'assets (découverte, cache disque, graphe de dépendances, étiquettes, requêtes, registre embarqué dans un build) ;
- les données dérivées (clés, fonctions de construction, caches local et partagé) ;
- le cook (modes, incrémentalité, déterminisme, formats par plateforme, sauvegarde des paquets, conteneurs) ;
- l'import, le réimport et le rechargement à chaud dans l'éditeur.

Elle laisse à d'autres specs :

- le chargement et le streaming au runtime (`assets-chargement-et-streaming`) ; on décrit ici seulement ce que le cook leur livre ;
- la compilation des shaders (`shaders-et-pipelines`) ; on décrit seulement comment le cook l'attend ;
- l'interface de l'éditeur (`editeur`).

Les plateformes consoles, mobiles et XR sont ignorées. Les autres plateformes servent à décrire la notion de « format par plateforme », dont macOS/Metal, Windows/D3D12 et Linux/Vulkan sont les cibles.

## 2. Rôle du système

Ce système fait passer le contenu d'un état « modifiable et lisible par l'éditeur » à un état « compact, adressable, chargeable vite ». Ses responsabilités :

1. **Nommer** chaque asset de façon stable, et préserver ses références quand il change de nom ou de place.
2. **Découvrir** les assets présents sur disque sans les charger, et tenir un index interrogeable de leurs métadonnées.
3. **Tenir le graphe de dépendances** entre paquets, avec la nature de chaque lien (obligatoire ou non, utile au jeu ou seulement à l'éditeur, utile au cook).
4. **Répondre aux requêtes** : par chemin, par classe, par étiquette, par dépendance ou référenceur.
5. **Mémoriser les résultats de calculs coûteux** (compression de textures, maillages, collisions, audio) sous des clés qui changent quand l'entrée change, dans des caches locaux et partagés.
6. **Transformer** les paquets en versions propres à chaque plateforme, de façon à pouvoir les livrer.
7. **Décider quoi refaire** quand quelque chose change, en cook itératif.
8. **Assembler** le résultat en conteneurs lisibles par le chargeur du runtime, avec un registre réduit embarqué.
9. **Importer et réimporter** des fichiers sources, et **recharger à chaud** un paquet modifié sur disque.

Le reste du moteur en dépend : le chargeur (identité numérique des paquets, tables de dépendances), l'éditeur (navigateur de contenu, références, réimport), les systèmes de rendu (données dérivées) et le jeu (requêtes de registre en cooké).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Package (paquet) | unité de contenu sur disque : un fichier, un nom long | l'unité d'identité, de dépendance, de cook et de chargement |
| Long package name | nom de paquet « /Racine/Dossier/Nom » | sensible aux montages ; sans espace ni ponctuation ; insensible à la casse comme les noms internes |
| Mount point | racine logique reliée à un dossier disque (jeu, moteur, plugins) | le registre scanne par racine montée |
| Asset | objet principal (ou secondaire) d'un paquet, visible dans le navigateur | un paquet porte en général un asset dont le nom égale celui du paquet |
| Soft object path | référence textuelle (paquet + nom + sous-chemin) qui ne force pas le chargement | résolue à la demande |
| Redirector | petit asset laissé à l'ancien emplacement, qui pointe vers le nouveau | suivi en chaîne, cycles détectés |
| Core redirects | table déclarative de renommages de classes, propriétés, paquets | lue depuis la configuration |
| Asset Registry | index des métadonnées d'assets et du graphe de dépendances | en éditeur : rempli par scan ; en cooké : chargé depuis un fichier prémâché |
| Asset gatherer | thread qui découvre les fichiers et lit leurs en-têtes | alimente le registre par lots |
| Tag (étiquette) | paire clé-valeur recherchable attachée à un asset | écrite dans l'en-tête du paquet à la sauvegarde |
| Derived Data Cache (DDC) | cache de données calculées à partir d'un asset | hiérarchie de magasins local, partagé, nuage |
| Build function / definition / action | fonction pure et versionnée, sa définition (entrées) et son action (version figée) | cadre moderne de construction de données dérivées |
| Zen | service de stockage local ou partagé pour DDC et paquets cookés | lancé automatiquement par l'éditeur |
| Cook (by the book / on the fly) | conversion du contenu pour une plateforme : liste complète, ou à la demande d'un client | aussi « dans l'éditeur » |
| Incremental cook | cook qui ne refait que ce qui a changé, via des dépendances enregistrées | ancien mode « itératif » à base de dates, encore présent |
| Cook worker / director | processus auxiliaires de cook, et le coordinateur | cook multi-processus |
| IoStore | conteneurs de chunks adressés par identifiant, avec table des matières | format livré par défaut de la voie moderne |
| Pak | archive de fichiers avec index, compression par blocs, chiffrement, signature | voie historique, toujours supportée |
| Chunk (partie livrable) | groupe de paquets destiné à un même conteneur | décidé par des règles d'assignation |
| Interchange | cadre d'import par graphe de nœuds, traducteurs et pipelines | remplace progressivement l'import historique |
| Package reload | remplacement à chaud d'un paquet en mémoire par sa nouvelle version | repointe les références du tas |
| Content Browser (navigateur de contenu) | fenêtre qui présente les assets en arbre de chemins et en grille, avec filtres, recherche, collections et vignettes | lit des sources de données abstraites, dont celle du registre |
| Collection | liste d'assets nommée (statique) ou requête enregistrée (dynamique), à portée système, locale, privée ou partagée | sert aussi de filtre |
| Directory watcher (surveillance de dossiers) | composant de plateforme qui signale les changements de fichiers d'un dossier | une version par système d'exploitation ; sous macOS, sur l'interface d'évènements du système de fichiers d'Apple |
| Auto reimport (réimport automatique) | suivi des fichiers sources d'un projet : import, réimport ou suppression d'asset quand une source change | cache de fichiers à empreinte, délai d'immobilité, invite à l'utilisateur |

## 4. Flux de bout en bout

### Flux 1 — d'un fichier modifié à un contenu livré

1. **Découverte (thread dédié du registre).** Au démarrage de l'éditeur, un thread découvre les fichiers de paquets sous les racines montées autorisées, en parallèle sur les dossiers. Il lit l'horodatage de chaque fichier. Pour chacun, il consulte un cache disque par fichier : si l'horodatage et l'extension correspondent, les métadonnées et dépendances cachées sont reprises sans ouvrir le fichier ; sinon l'en-tête est lu (noms, imports, exports, section d'étiquettes, références souples).
2. **Remise au registre (thread de jeu).** Le gatherer livre ses résultats par lots. Le thread de jeu les intègre pendant son tick, avec un budget de temps par frame (de l'ordre de quarante millisecondes par défaut ; cinq secondes en chargement initial bloquant). Les évènements d'ajout sont émis sur le thread de jeu, hors du verrou.
3. **Édition et sauvegarde.** À la sauvegarde d'un paquet, l'éditeur « récolte » les objets atteignables depuis l'asset principal, route les pré-sauvegardes, valide exports et imports, construit la table des noms, des imports et des exports, sérialise les exports, écrit les données additionnelles, met à jour l'en-tête (les tailles ne sont connues qu'à la fin), calcule un hash de contenu et finalise le fichier. Les étiquettes de l'asset, ses dépendances et ses références souples sont écrites dans l'en-tête : c'est ce que relira le gatherer.
4. **Demande de cook.** Le cook « par la liste » démarre avec des demandes initiales (cartes, listes « toujours cuire », règles du gestionnaire d'actifs primaires). Chaque demande rejoint une grappe ; la grappe explore les dépendances transitives (dures, souples, de build), les trie des feuilles vers la racine, et les envoie à la boucle de cook.
5. **Boucle de cook (un thread planificateur, qui est le thread de jeu).** Chaque paquet passe par trois états : demande, chargement, sauvegarde. La boucle choisit à chaque tour l'action suivante : traiter des demandes, charger un lot, sauvegarder un lot, interroger des tâches périodiques, attendre du travail asynchrone, ou rendre la main. Le chargement est préparé en amont (prélecture des imports par l'E/S asynchrone). La sauvegarde commence par préparer, pour chaque objet du paquet, les données propres à la plateforme cible (compression de textures, compilation de matériaux, audio…), souvent sur des threads de travail ; le paquet n'est sauvegardé qu'une fois tous ces calculs terminés. Pendant cette attente, la boucle fait autre chose.
6. **Écriture.** Un écrivain de paquets reçoit l'en-tête, les exports, les données volumineuses et les fichiers annexes. Selon la voie : fichiers séparés sur disque, ou entrées dans le service Zen (qui garde aussi un journal des opérations par paquet, base de l'incrémental). Les écritures et les hashes par chunk se terminent en asynchrone.
7. **Ramasse-miettes périodique.** Le cook charge des objets d'éditeur sans les libérer lui-même : il déclenche des collectes selon le nombre de paquets traités (cinq cents par défaut), le temps d'inactivité (vingt secondes), la pression mémoire, le manque d'indices d'objets (cent mille libres au minimum), ou après un nombre borné de sauvegardes (quatre cents). Une collecte « douce » plafonne son budget de temps à quelques pour cent.
8. **Fin de cook.** Le cook écrit le registre de développement (complet) et le registre embarqué (filtré), assigne les paquets aux parties livrables, finalise la bibliothèque de shaders et le journal.
9. **Mise en conteneurs.** Un outil hors cook relit les paquets cookés et les transforme : il réécrit l'en-tête de chaque paquet en un format sans table de noms propre au paquet, avec imports résolus en identifiants numériques, ordonne les exports en groupes de chargement et dépendances d'exports. Les paquets sont ordonnés sur le disque par composantes fortement connexes du graphe d'imports, un tri topologique, puis un regroupement guidé par des fichiers d'ordre issus de profils de jeu. Le tout est découpé en blocs compressés de soixante-quatre kibioctets, aligné, éventuellement chiffré et signé, réparti en partitions. L'identifiant runtime d'un paquet est un hash sur soixante-quatre bits de son nom : une collision est une erreur fatale à ce stade.
10. **Livraison.** Le build contient les conteneurs (ou archives), la bibliothèque de shaders, et un registre d'assets réduit que le runtime chargera au démarrage (de façon asynchrone si possible) au lieu de scanner.

### Flux 2 — « rien n'a changé » (cook incrémental)

1. Au démarrage du cook, des artefacts globaux calculent une empreinte des réglages qui touchent tous les paquets (configuration, version du cook du moteur, version du cook du projet, formats de textures ou de shaders de la plateforme). Un changement invalide tout.
2. Pour chaque paquet demandé, la grappe interroge, par lots et en asynchrone, les données du cook précédent. Chaque paquet y a un ensemble de dépendances enregistrées : fichiers, valeurs de configuration lues pendant son chargement, variables de console lues, classes natives dont le schéma compte, redirections, résultats de requêtes de registre, autres paquets (dépendance transitive), fonctions déclarées. Ces dépendances sont triées, normalisées, hachées.
3. Si l'empreinte stockée égale l'empreinte actuelle, et si toutes les dépendances de build transitives sont elles-mêmes inchangées, le paquet est ignoré : sa sortie précédente est conservée et son existence est déclarée au registre. Sinon, il repasse par chargement et sauvegarde.
4. Les dépendances de lecture de configuration et de requêtes de registre sont captées automatiquement pendant le chargement ; les autres doivent être déclarées par le code des classes. Une classe qui ne déclare pas ses dépendances n'est donc pas sûrement incrémentale.
5. Quand le service Zen n'est pas utilisé, un mode plus ancien (« itératif », à base de dates et de réglages sauvegardés) est employé à la place, avec un avertissement explicite sur les contenus sans version.

### Flux 3 — réimport et rechargement à chaud

1. Un fichier source (modèle, image, son) est lié à l'asset par un enregistrement : chemin relatif, horodatage UTC, hash du contenu, étiquette. Cet enregistrement est stocké en texte structuré dans les étiquettes de l'asset.
2. Un moniteur de dossiers de contenu observe les sources. Il accumule les changements, puis traite en trois temps : imports de nouveaux fichiers, réimports d'assets existants, suppressions d'assets dont la source a disparu.
3. L'import moderne traduit la source en un graphe de nœuds neutres, applique des pipelines en quatre phases, puis laisse des « fabriques » créer ou mettre à jour les objets. Plusieurs étapes de création, de préparation, de construction et de finalisation s'exécutent sur le thread de jeu ; seule la lecture des données sources est asynchrone.
4. Quand un paquet change sur disque (sauvegarde externe, contrôle de version), l'éditeur le recharge : il trie les paquets par dépendances, lance une collecte, renomme l'ancien paquet, charge le nouveau, puis parcourt le tas pour repointer toutes les références de l'ancien vers le nouveau avant de purger l'ancien par une seconde collecte. Les assets de type plan graphique sont traités un par un à cause d'interdépendances.

### Flux 4 — ce que le cook écrit pour chaque type d'asset

Complété le 2026-12-05 (lu dans les voies de sérialisation cuite de chaque type). Règle commune : il n'existe pas de description uniforme de la sortie du cook. Chaque type d'asset porte sa propre voie d'écriture « cuite », qui reçoit la plateforme cible et décide seule ce qu'elle écrit, ce qu'elle retire et ce qu'elle repousse hors du paquet. Le cook ne fait que choisir la plateforme et appeler cette voie.

**Règles communes de retrait.**
- Un objet est « éditeur seulement » s'il est marqué ainsi, ou si son contenant, sa classe, sa classe mère ou son modèle l'est (test récursif, avec cache). Les objets marqués « inutiles au client » et « inutiles au serveur » à la fois sont réputés éditeur seulement. Un réglage de configuration, vrai par défaut dans le code, autorise le retrait des exports et imports éditeur seulement.
- La donnée source brute (pixels, pistes d'animation, onde non compressée, expressions de matière) n'est jamais écrite dans un paquet cuit. Seule l'est la donnée dérivée pour la plateforme cible, servie par le cache de données dérivées ou calculée sur place.
- Une plateforme sans données audiovisuelles (serveur dédié) reçoit des paquets sans la donnée de rendu, de son ou d'animation ; les exceptions sont déclarées par type (voir animations).
- Les charges utiles volumineuses sont soit « inline » (dans le paquet), soit « diffusées » (dans une charge utile séparée, adressée par le conteneur, lue à la demande), soit « optionnelles » (diffusées, et qu'un projet peut ne pas livrer). Chaque type choisit lui-même la frontière.

**Textures classiques.**
- Les niveaux de détail de la texture (mips) viennent du cache, déjà compressés dans le format de la plateforme.
- La plateforme impose un biais : les niveaux les plus gros sont supprimés du paquet (pas seulement non chargés), selon le groupe de la texture, son biais propre et ses tailles minimale et maximale. La « queue » de petits niveaux que certaines plateformes empaquètent ensemble n'est jamais coupée.
- Le reste se range en trois classes, du plus gros au plus petit : optionnels (les plus gros, au-delà d'une taille réglée par groupe de textures, toujours pris parmi les niveaux diffusés), diffusés, et inline. Le nombre de niveaux inline vaut sept par défaut (valeur du code), ou plus si la queue de la plateforme est plus longue ; sur un format à blocs de quatre texels, le plus gros niveau inline doit rester multiple du bloc. Une texture qui ne peut pas être diffusée est écrite entièrement inline : cubes toujours ; volumes et tableaux quand le moteur ne sait pas les diffuser ; plateforme sans diffusion de textures.
- Un drapeau demande de dupliquer les niveaux diffusés non optionnels (dans quel but exact : `[à vérifier]`).
- Les textures virtuelles n'ont aucun niveau classique : elles écrivent des morceaux de tuiles, tous hors paquet, le biais s'appliquant au niveau de départ.
- Un mode alternatif écrit seulement une référence vers le cache de données dérivées à la place des octets. Il est éteint par défaut (réglage lu une fois, valeur du code) et exige un paquet sans données éditeur.
- Le compresseur choisi pour la cuisson est un réglage de configuration par projet ; la compression avec optimisation débit-qualité (RDO) est éteinte par défaut (configuration livrée), avec un paramètre de compromis fixé à trente.
- Des étiquettes de cuisson (taille cuite, format) sont ajoutées pour les rapports.

**Maillages statiques.**
- Chaque niveau de détail écrit ses tampons de sommets et d'indices. Plusieurs ressources auxiliaires se retirent par niveau selon la cible : tampon d'indices inversés, tampon pour passes de profondeur seule, tampon de fil de fer (éditeur seulement), ressources de lancer de rayons (retirées si la plateforme ne s'en sert pas ou si le maillage ne le déclare pas).
- Les tampons ne gardent aucune copie lisible par le processeur sur une plateforme cuite, sauf si l'asset l'a demandé explicitement.
- Les niveaux les moins détaillés sont inline ; un nombre de niveaux « diffusés » (les plus détaillés), fixé par plateforme ou par groupe de niveaux, est écrit hors du paquet. Les niveaux sous le niveau minimal de la plateforme peuvent devenir optionnels, ou leur charge utile est jetée au-delà d'un nombre autorisé. Retirer toutes les données sous le niveau minimal est une option éteinte par défaut (valeur du code).
- Les niveaux de détail classiques sont écrits comme les autres : le cook ne génère rien à l'exécution.
- Sont écrits en ligne dans le paquet, sauf si la plateforme n'a pas la fonction (retrait par cible) : les champs de distance et les cartes de surface pour l'éclairage global. Les ressources de la géométrie virtualisée et le proxy de lancer de rayons suivent dans le même paquet (voir `geometrie-virtualisee`).
- Les bornes sont écrites en dernier. Un réglage de l'asset peut forcer un niveau minimal propre aux petites plateformes, conservé sur le bureau seulement si une option (éteinte) le demande.

**Matières.**
- Le graphe de matière n'est pas écrit ; une liste de « ressources de matière » l'est, une par couple niveau de fonctionnalité × niveau de qualité `[à vérifier : liste exacte des couples écrits pour une plateforme]`. Chacune écrit un drapeau « cuite », puis sa carte de shaders si elle est valide (compilée sans échec et contenant au moins un shader).
- Une carte invalide produit un avertissement, sauf si la matière n'a aucun usage. Au chargement, une plateforme qui exige du contenu cuit refuse en fatal une matière sans shaders cuits.
- Le code des shaders lui-même est dans la bibliothèque de shaders partagée ; le paquet n'en porte que les références. Le détail est dans `shaders-et-pipelines`.
- Les instances de matière n'écrivent que leurs paramètres et leur lien vers la matière parente `[à vérifier : seule la voie de la matière de base a été lue]`.

**Animations.**
- Les pistes brutes ne sont pas écrites. Seule l'est la donnée compressée pour la plateforme cible (os et courbes, codec choisi par les réglages de l'asset, avec contrôle de validité), plus les notifications et le mouvement racine.
- Sur un serveur dédié, la donnée est retirée si un réglage de projet (surchargeable par asset) le demande, sauf si l'animation porte du mouvement racine.
- Le cook refuse une animation dont la signature des os virtuels ne correspond plus au squelette.

**Sons.**
- L'onde brute n'est jamais écrite en cuit. Un seul format compressé est écrit par onde, choisi par la plateforme ; un suffixe issu des surcharges de compression de la plateforme distingue les variantes dans le cache.
- La donnée est écrite en mémoire mappable si la plateforme le permet, sinon inline. Une onde « diffusée » (seuil par plateforme, propriété de l'asset) n'écrit pas son corps dans le paquet mais une description de morceaux hors paquet ; le premier morceau peut rester inline selon le comportement de chargement `[à vérifier : taille des morceaux et mode exact]`.
- Le comportement de chargement (retenue au chargement, préchargement du début, chargement à la demande) est écrit avec l'asset ou hérité du propriétaire ; sa valeur par défaut est le chargement à la demande (code). Les points de repère sont écrits.

**Niveaux et mondes.**
- Un niveau cuit est un paquet de carte. À la sauvegarde cuite, le niveau efface ses références vers d'autres niveaux, réordonne sa liste d'acteurs (les acteurs répliqués en dernier) et construit, pour chaque composant, la liste des textures qu'il utilise avec ses bornes : cette donnée alimente le streaming de textures au runtime.
- Les acteurs « éditeur seulement » disparaissent par la règle commune. Un monde partitionné écrit un paquet générateur et un paquet par cellule, les acteurs externes étant regroupés dans les cellules : voir `monde`.
- Les données de collision, de navigation et de physique cuites par asset ne sont pas décrites ici : elles relèvent de `physique` et de l'étude de navigation `[à vérifier]`.

### Flux 5 — comment l'éditeur apprend qu'un fichier a changé, sur macOS

Complété le 2026-12-05 (lu dans le composant de surveillance de dossiers de la plateforme et dans le moniteur de réimport).

1. **Une demande par dossier surveillé.** L'éditeur s'abonne à un dossier ; la plateforme crée un flux d'évènements du système de fichiers d'Apple pour ce dossier, partagé par tous les abonnés du même dossier. Le flux est récursif par nature. L'option « ignorer le sous-arbre » est déclarée mais pas réalisée sur ce système (elle est notée « à faire » dans la source). Le registre d'assets s'abonne au dossier de contenu de chaque point de montage, plus deux grandes racines pour les extensions du projet et du moteur : la source indique que le coût mémoire d'une surveillance est élevé et que peu de grosses racines valent mieux que beaucoup de fines. Sur un éditeur à contenu déjà cuit, ces racines ne sont pas posées.
2. **Paramètres du flux.** Regroupement de 0,2 s (valeur du code), sans différé du premier évènement, évènements au niveau du fichier, départ « à partir de maintenant ». Le système ne rejoue donc rien : ce qui a changé pendant que l'éditeur était fermé n'est jamais fourni par ce composant.
3. **Réception.** Le rappel s'exécute sur la file principale du système, donc sur le thread principal de l'application `[à vérifier : que ce soit aussi le thread de jeu sur macOS]`. Il traduit chaque évènement : les liens symboliques et tout ce qui n'est ni fichier ni dossier sont ignorés ; les changements de métadonnées, de propriétaire et d'attributs étendus aussi. Quand plusieurs drapeaux se cumulent, la priorité est : modifié, puis renommé (traité comme un ajout), puis créé, puis supprimé ; un évènement « créé et supprimé » est tranché par un test d'existence sur le disque, fait de façon synchrone dans le rappel. Un renommage est donc vu comme une suppression et un ajout, sans appariement. Les chemins sont ramenés à la forme Unicode composée.
4. **Accumulation et livraison.** Les changements s'empilent dans une liste protégée par un verrou de lecture et d'écriture, sans fusion ni dédoublonnage : un fichier écrit mille fois donne mille lignes. À chaque tick, la liste est remise aux abonnés (filtrée selon l'option « inclure les dossiers »), puis vidée.
5. **Rien pour la perte d'évènements.** La traduction ne traite aucun des signaux de ce système qui disent « des évènements ont été perdus, relire le sous-arbre » ou « la racine a changé » `[à vérifier : que le système les émette effectivement sur ce flux]`. L'évènement « rescan requis » que le registre sait traiter n'est produit que par la plateforme Windows (débordement de tampon) : sous macOS un débordement serait silencieux.
6. **Au-dessus : le suivi des sources (réimport automatique).** Pour ne pas se fier à une date, le moniteur de réimport tient son propre cache de fichiers : date et empreinte MD5 par fichier, persisté et réécrit au plus toutes les soixante secondes. Il détecte les déplacements par égalité d'empreinte (chaque nouveau fichier est donc lu en entier et haché par une tâche de fond qui avance par tranches d'une seconde), et ne juge une modification que par un changement d'empreinte, comparée à celle enregistrée dans l'asset à son import. Il compare aussi, au démarrage, l'arbre au cache pour voir les changements faits éditeur fermé (réglage vrai par défaut dans le code, déconseillé avec un contrôle de version collaboratif).
7. **Politique de traitement.** Un changement n'est pris en compte que s'il est resté immobile pendant un délai réglable (trois secondes par défaut, de zéro à soixante ; valeur du code). Défauts du code : surveillance active, création automatique d'assets pour un nouveau fichier, suppression d'assets pour un fichier disparu, invite avant toute action, dossier surveillé par défaut : le contenu du jeu. Une suppression de source sans asset lié, ou hors des dossiers inscriptibles, est ignorée. Les changements que l'éditeur provoque lui-même (import, sauvegarde) sont déclarés au moniteur pour ne pas se re-déclencher. Le traitement est une machine à états (attente, pause, abandon, invite, initialisation, ajouts, modifications, suppressions, sauvegarde) ; il ne démarre que si le registre a fini de charger, et son budget est d'un soixantième de seconde par tick (un sixième si l'éditeur est en arrière-plan).
8. **Un risque de démarrage.** Au démarrage, tous les dossiers surveillés sont parcourus et hachés avant que les changements puissent être jugés ; sur un projet de sources lourdes, ce parcours est le coût de première ouverture du moniteur.

### Flux 6 — le navigateur d'assets

Complété le 2026-12-05 (lu dans les modules du navigateur de contenu, de ses sources de données et du gestionnaire de collections).

1. **Une couche de sources de données abstraites.** Le navigateur ne parle pas au registre : il parle à des « sources de données » qui exposent des éléments (dossiers et fichiers), chacun portant des attributs interrogeables (type, description, taille sur disque, donnée virtualisée, contenu de développeur, de moteur, de projet, d'extension, localisé, dossier virtuel, couleur, icônes de dossier). La source des assets est une extension qui s'abonne au registre : ajout, retrait, renommage, mise à jour mémoire, mise à jour sur disque, progression du chargement. Les mises à jour sont mises en file, puis rendues au navigateur par lots. Des dossiers virtuels permettent d'organiser sans toucher le disque.
2. **Trois zones.** Un arbre de chemins (avec favoris), une grille de contenu, et un arbre de collections. La navigation tient un historique (précédent, suivant) et une barre de chemin. Les réglages d'affichage (échelle, mode) sont mémorisés par instance.
3. **Trois vues de contenu.** Tuiles, liste, colonnes (plus un mode personnalisable). La taille des vignettes a six paliers, de minuscule à énorme, mémorisés par mode ; l'échelle suit la hauteur de l'écran (référence 2160 pixels). Le tri est mémorisé ; la vue en colonnes peut trier par chemin.
4. **Filtrage en deux étages.** Un filtre « arrière » (chemins, classes, étiquettes), traduit en requête de registre, ramène les éléments. Des filtres « avant » s'appliquent ensuite sur les éléments : texte, comparaison arbitraire sur une étiquette, recents, inscriptible, données virtualisées, non supporté, favoris, utilisation par les niveaux chargés, utilisation dans un niveau, absence d'utilisation dans un niveau, absence d'utilisation par un asset, et, avec un contrôle de version, extrait, modifié, non versionné. Les filtres s'empilent en ET ; certains se combinent en OU par groupe. Des filtres d'extension peuvent s'ajouter.
5. **Recherche texte.** Le texte libre porte sur le nom affiché, la classe et le nom des collections ; le chemin s'ajoute à la demande. Six clés qualifient la recherche : nom, chemin, classe, type, collection, étiquette ; une expression de comparaison compare la valeur d'une étiquette. Le texte est traité par lots, en tâches parallèles, avec des lots de mille vingt-quatre éléments par travailleur (mille vingt-quatre sans parallélisme) ; le parallélisme et l'asynchronisme se règlent.
6. **Budget de frame.** Le travail de filtrage qui reste sur le thread de l'interface est découpé en tranches de quinze millisecondes par frame (valeur du code). Un élément récemment ajouté n'entre dans la liste filtrée que quatre secondes plus tard, pour ne pas faire sauter la grille pendant un import. Une demande de rafraîchissement se distingue en « rapide » (filtres avant) et « lente » (relire les éléments sources).
7. **Collections.** Une collection est statique (liste d'objets) ou dynamique (requête du navigateur) ; elle se partage selon quatre portées : système, locale, privée, partagée `[à vérifier : la sémantique exacte de chaque portée avec le contrôle de version]`. Les collections dynamiques servent de filtre.
8. **Vignettes.** Les vignettes se rendent dans un pool partagé de quatre mille quatre-vingt-seize entrées ; elles se calculent à la demande et dans une enveloppe de cinq millisecondes par frame, avec trois vignettes « temps réel » au plus par frame (celles demandées il y a moins d'une seconde, désactivées en cours de jeu dans l'éditeur). La vignette d'un asset peut être celle d'un autre asset (étiquette prévue à cet effet). Un cache externe de vignettes, hors des paquets, existe aussi, dédoublonné par empreinte des octets compressés ; que les vignettes soient aussi stockées dans le paquet source `[à vérifier]`.
9. **Dépôt de fichiers du système.** Déposer un fichier sur un dossier du navigateur déclenche son import dans ce dossier. L'import est différé jusqu'au tick suivant, pour ne pas bloquer le programme d'où vient le glisser. Le dossier doit être modifiable, et le fichier d'une extension que les outils d'import acceptent (ou sans extension : un dossier). Sinon, le curseur affiche un refus. Déposer un asset du navigateur sur un dossier le déplace ou le copie, avec un menu contextuel au dépôt.
10. **Ouvrir, créer, renommer, supprimer.** Chaque élément a un menu contextuel construit par composition (les sources et les extensions y ajoutent leurs entrées). La création passe par un menu « nouveau » listant fabriques d'assets et classes. Renommer et déplacer passent par le flux de renommage décrit plus haut, avec ses dialogues de chargement des référenceurs.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | fichiers de paquets, dossiers montés, évènements de changement du système de fichiers | registre | au démarrage, puis par évènement | le suivi des changements n'est actif qu'en éditeur interactif ; sous macOS, regroupement de 0,2 s, sans compaction ni signal de perte (flux 5) |
| entrée | sauvegarde d'un paquet (étiquettes, dépendances, références souples) | registre, cook | par sauvegarde | les étiquettes sont figées dans l'en-tête |
| sortie | requêtes : par chemin, classe (avec sous-classes), étiquette/valeur, filtre combiné | éditeur, jeu, outils | très fréquente | résultats rendus par copie ; filtres précompilables |
| sortie | graphe de dépendances et de référenceurs, avec catégories et propriétés | éditeur, cook, gestionnaire d'actifs | fréquente | requêtes filtrables par nature de lien |
| sortie | évènements d'ajout, retrait, renommage, mise à jour, fin de scan | éditeur, systèmes | par changement | toujours émis sur le thread de jeu |
| entrée | clé de cache + fonction de construction + entrées | systèmes de rendu, audio, physique, animation | par asset modifié ou à cuire | résultat adressé par clé, valeurs par hash |
| sortie | valeurs de cache compressées, avec métadonnées | mêmes appelants | idem | politiques par requête : local/distant, lecture/écriture, existence seule |
| entrée | demande de cook (liste, ou paquet à la volée), plateformes cibles | outils de build, éditeur, client de jeu | par cook | modes complet, à la volée, depuis l'éditeur |
| sortie | paquets cookés + journal des opérations + registre de développement | conteneurs, incrémental | par cook | le journal conserve dépendances et empreintes |
| sortie | conteneurs, archives, registre embarqué, bibliothèque de shaders | build, runtime | par livraison | le runtime ne dépend que de ces sorties |
| entrée | fichier source, options, pipelines d'import | importeurs | par import | traducteurs et fabriques enregistrés par type |
| sortie | rechargement d'un paquet, avec évènements avant/pendant/après | éditeur, systèmes qui tiennent des pointeurs | sur modification externe | les systèmes tiers peuvent rattacher leurs références |

Contrat attendu par les autres systèmes : un identifiant stable pour chaque asset et paquet ; des requêtes cohérentes avec l'état disque et l'état mémoire ; des dépendances honnêtes (le chargeur et les conteneurs s'en servent) ; des clés de cache qui changent exactement quand le résultat change.

## 6. Modèle d'exécution

**Registre.** Un verrou lecteur-écrivain unique protège tout l'état ; il n'est pas réentrant. Aucun rappel, évènement ou appel d'objet n'est autorisé sous verrou : les évènements sont mis en file et émis après relâchement, depuis le thread de jeu. Le gatherer tourne sur son propre thread, avec ses propres verrous pour les files de travail et de résultats, et peut contribuer au tick du registre. Le thread de jeu peut prendre en charge la collecte (par exemple en cooké) et plafonne ses tranches de temps. Les enregistrements d'assets créés depuis des objets en mémoire doivent l'être sur le thread de jeu (ils appellent du code d'objet).

**Cache DDC.** L'API est sûre entre threads. Les requêtes passent par un propriétaire de requête qui porte priorité et annulation. Une hiérarchie ordonnée de magasins répond : mémoire, paquets en lecture seule du projet et du moteur, Zen local, Zen partagé, nuage. Une lecture remonte du plus proche au plus lointain ; en cas de succès lointain, les magasins précédents inscriptibles sont remplis. Aucun stockage spéculatif n'est fait vers les magasins distants plus loin. Les constructions s'exécutent sur des pools de threads, ou dans un programme travailleur distant.

**Cook.** Le planificateur est unique et c'est le thread de jeu : demandes, chargements (appel d'un chargeur de paquets qui crée des objets d'éditeur), préparation et sauvegarde passent par lui. L'asynchrone existe à la périphérie : prélecture d'E/S des imports, calculs propres à la plateforme sur pool, écritures de fichiers, hashes de chunks, requêtes vers les cooks précédents. Le multi-processus ajoute un directeur et des travailleurs reliés par prises réseau, avec un thread de communication, des battements de cœur et des barrières de phase ; chaque travailleur charge sa propre copie des paquets qu'on lui assigne. Le directeur fusionne les résultats.

**Mise en conteneurs.** Programme séparé, parallèle par blocs (compression, hash), avec file de lectures en lots.

**Import.** Système de tâches avec dépendances ; certaines étapes sont réservées au thread de jeu, et l'attente n'y est permise que dans des endroits sûrs (pas pendant un chargement, une sauvegarde ou une collecte).

**Rechargement.** Entièrement sur le thread de jeu, avec collectes complètes avant et après.

## 7. Mémoire

- **Registre.** Une entrée par asset, partageant un magasin d'étiquettes dédupliqué (valeurs identiques partagées). Le registre propose deux index d'étiquettes : un direct (rapide, gourmand en mémoire, proportionnel au nombre d'assets fois le nombre moyen d'étiquettes) et un indirect (par classe, plus économe, une étape de filtrage de plus). En cooké, les données d'étiquettes peuvent être projetées en mémoire depuis le fichier. Les nœuds de dépendances stockent des listes dans les deux sens ; leur tri peut être différé jusqu'à la fin du chargement initial.
- **Résultats du gatherer.** Accumulés en tampons (assets, chemins, dépendances) jusqu'à remise au thread de jeu ; réduits en fin de scan. En cook, le cache du gatherer est vidé après le scan pour récupérer la mémoire.
- **Cache disque du registre.** Découpé en fragments d'environ deux cent cinquante mille assets ; chargé en parallèle (jusqu'à seize tâches) ; entrées non revues depuis sept jours élaguées.
- **Cook.** Une structure par paquet qui n'est jamais libérée ni déplacée avant la fin du processus, avec états par plateforme. Pendant la sauvegarde, une liste d'objets par paquet est tenue puis vidée. Les objets chargés restent en mémoire jusqu'à une collecte ; le cook tient donc un pic mémoire proportionnel au nombre de paquets chargés entre deux collectes, plus tout ce qui est retenu par des références oubliées.
- **DDC.** Valeurs compressées par blocs, adressées par hash. La mémoire cache est bornée par la hiérarchie.
- **Conteneurs.** Blocs de soixante-quatre kibioctets ; alignement mémoire-mappé de seize kibioctets.
- **Chemin chaud du jeu en cooké.** Une requête de registre renvoie des copies ; une entrée contient des noms internes, une classe, une table d'étiquettes, des identifiants de parties livrables.

## 8. Invariants

- **INV-1.** Un nom de paquet est unique parmi les paquets d'une même construction ; il est insensible à la casse et exclut des caractères réservés (espaces, séparateurs, ponctuation courante).
- **INV-2.** Un asset de premier niveau est identifié par la paire (paquet, nom) ; un objet secondaire, par son chemin d'extérieur ajouté après deux-points.
- **INV-3.** Une référence souple ne force jamais le chargement ; elle se résout à la demande.
- **INV-4.** Le registre ne tient aucune référence forte vers un objet chargé ; il décrit l'état disque et l'état mémoire séparément.
- **INV-5.** Un évènement de registre ne part jamais sous verrou ni hors thread de jeu.
- **INV-6.** Une clé de cache identifie sans ambiguïté ses valeurs : ne jamais réutiliser une clé pour d'autres valeurs. Les métadonnées peuvent varier, les valeurs non.
- **INV-7.** Une fonction de construction est pure : mêmes entrées et même version, mêmes sorties. Toute modification de comportement change sa version.
- **INV-8.** Un cache n'est jamais source de vérité : sa perte coûte du temps, jamais du contenu.
- **INV-9.** Un paquet cooké n'est jamais écrit tant que toutes ses préparations propres à la plateforme ne sont pas terminées.
- **INV-10.** Une dépendance de cook est normalisée, triée et sans doublon avant d'être hachée ; l'empreinte doit être reproductible d'un processus à l'autre.
- **INV-11.** Un paquet partiellement chargé ne peut pas être sauvegardé (risque d'écraser du contenu non chargé).
- **INV-12.** Les valeurs écrites dans les paquets cookés ne proviennent jamais de calculs non déterministes.

## 9. Cas limites et pièges

- **CL-1 — Redirection qui scanne.** Résoudre un chemin renommé consulte d'abord la mémoire, puis le registre disque ; si le chemin est inconnu, un scan synchrone est lancé, sous verrou d'écriture. Une chaîne de redirecteurs est suivie, avec détection de cycle. Piège : une simple résolution peut bloquer tout le registre.
- **CL-2 — Renommage et redirecteurs.** Renommer un asset ne laisse pas toujours de redirecteur : il n'est évité que si l'asset n'a pas encore été versionné, si tous les paquets référents sont modifiables, si aucune carte ne le référence directement, et si tous ces paquets sont inscriptibles. Les références souples ne sont trouvées qu'en chargeant les paquets candidats. Piège : coût proportionnel au nombre de référenceurs, et redirecteurs persistants.
- **CL-3 — Date comme preuve.** Le cache du registre n'est valide que si la date du fichier est égale à celle mémorisée. Un fichier restauré, copié ou modifié avec une date conservée est mal jugé.
- **CL-4 — Cache de registre froid.** Sans cache valide (premier lancement, dossier de cache supprimé, changement de version du format), tous les en-têtes sont relus. Pendant le scan, le cache n'est écrit que si le délai (cinq minutes depuis la dernière écriture) ET le nombre minimal de lectures non cachées (cent mille) sont atteints : les deux conditions sont cumulées. Sur un petit projet, ce chemin ne se déclenche donc jamais. Deux autres chemins existent : une demande de sauvegarde à la fin de la recherche initiale et une autre, différée, après l'ajout d'un point de montage ; chacune attend elle aussi les cinq minutes, sauf si le collecteur est arrêté (la sauvegarde est alors immédiate, à l'arrêt propre). Un crash avant l'un de ces moments perd le travail. Les valeurs de délai (cinq minutes, soit 300 s) et de lectures (cent mille) sont des constantes de compilation : aucune lecture de configuration ni de variable de console ne les atteint dans le source (vérifié dans le code et dans les fichiers de configuration livrés). Elles ne sont pas réglables sans recompiler.
- **CL-5 — Fichiers bloqués.** Des fichiers provenant d'un transfert non fiable peuvent être signalés et ignorés.
- **CL-6 — Paquets qui se multiplient.** Les contenus à un fichier par objet (acteurs externes d'un grand monde) multiplient les paquets, les entrées de registre et les lectures d'en-tête.
- **CL-7 — Dépendance découverte tard.** Des références souples ou des paquets non sollicités ne se révèlent qu'au chargement ou à la sauvegarde ; le cook doit rouvrir des demandes. Une référence marquée « non suivie » est ignorée par le cook, au risque d'un contenu absent.
- **CL-8 — Clé dépendante d'un réglage global.** La clé d'un maillage compacté lit la valeur d'une variable de console qui influe sur la tessellation ; changer la variable change le résultat sans que la version de la fonction ne bouge.
- **CL-9 — Version manuelle.** Les clés de textures et de maillages incluent des identifiants de version écrits à la main ; oublier de les changer après une modification sert du contenu périmé.
- **CL-10 — Valeurs non déterministes.** Une politique de cache permet de les signaler comme telles ; la documentation interdit de les écrire dans un paquet cooké.
- **CL-11 — Sorties de construction avec journaux.** Une construction qui émet des journaux libres n'est pas mise en cache ; seuls les messages déterministes le sont.
- **CL-12 — Latence du magasin partagé.** Un nœud distant est désactivé s'il dépasse un seuil de latence (soixante millisecondes par défaut pour le partage) ; le comportement bascule en construction locale.
- **CL-13 — Paquets générateurs.** Un paquet qui en produit d'autres (partition de monde, découpage) impose des niveaux de garantie plus ou moins forts (le générateur doit-il être peuplé ou sauvegardé avant les générés ?). Plus la garantie est forte, moins le cook se parallélise ; en multi-processus, le retrait au travailleur devient impossible.
- **CL-14 — Pression mémoire.** Si la mémoire libre passe sous un seuil dans la période de refroidissement d'une collecte, le cook avertit ; une collecte trop fréquente nuit au débit.
- **CL-15 — Compilation de shaders qui bloque.** Une sauvegarde peut rester « occupée » longtemps parce que des shaders compilent ; l'avertissement de blocage est supprimé tant que le compilateur déclare travailler.
- **CL-16 — Collision d'identifiants.** Deux noms de paquets qui donnent le même hash sont fatals à la mise en conteneur ; idem pour les noms de conteneurs ou avec le contenu d'une version de base.
- **CL-17 — Versions de sérialisation.** Un cook « sans version » évite l'étiquette de version dans le paquet mais exige que le code runtime soit exactement celui du cook ; le mode itératif ancien ne détecte pas les changements de sérialisation en C++.
- **CL-18 — Rechargement et références cachées.** Les pointeurs non déclarés au ramasse-miettes (références brutes, états d'interface) ne sont pas repointés ; ils pointent un objet mort après rechargement. Le rechargement par lots est désactivé faute de pouvoir traiter les interdépendances.
- **CL-19 — Import et cache de l'éditeur.** Le même paquet source peut être servi depuis le domaine source, ou depuis sa version optimisée pour l'éditeur (stockée dans le DDC, sans version, après mises à niveau). Le choix doit rester cohérent pour un paquet pendant toute la session (décalages de données volumineuses).
- **CL-20 — Évènements de fichiers perdus ou rejoués.** Sous macOS, le flux démarre « maintenant » : un changement fait pendant que l'éditeur est fermé n'est jamais livré, et seul le cache de fichiers du moniteur de réimport (date et empreinte) le retrouve. Un débordement d'évènements ne produit aucune demande de nouveau scan (l'évènement « rescan requis » n'existe que sous Windows). Le registre ignore d'ailleurs une telle demande tant que sa recherche initiale n'est pas finie, la jugeant causée par la recherche elle-même.
- **CL-21 — Renommage vu comme suppression et ajout.** Sous macOS, un renommage n'est pas apparié : le moniteur de réimport doit hacher le fichier ajouté pour retrouver qu'il s'agit d'un déplacement, sinon l'asset lié est jugé orphelin.
- **CL-22 — Fichier pas fini d'écrire.** Un export lourd depuis un outil externe produit une salve d'évènements « modifié » ; d'où le délai d'immobilité (trois secondes par défaut). Un fichier plus lent à écrire que ce délai est importé trop tôt `[à vérifier : aucun test de verrou ou de taille stable dans le code lu]`.
- **CL-23 — Dossier à surveiller absent.** Le registre crée le dossier de contenu s'il n'existe pas, pour que la surveillance du système puisse s'y poser ; qu'un dossier de sources hors du contenu doive exister avant n'est pas vérifié `[à vérifier]`.
- **CL-24 — Matière sans shader valide.** Cuire une matière dont la carte de shaders n'a pas compilé produit un avertissement et un paquet sans shaders ; sur une plateforme qui exige du contenu cuit, le chargement de ce paquet est fatal.
- **CL-25 — Plateforme sans donnée audiovisuelle.** Un cook pour serveur dédié retire la donnée de rendu, de son et d'animation de chaque asset, sauf exception propre au type (mouvement racine d'une animation) : un asset peut donc exister sans son contenu, et ses références doivent le tolérer.
- **CL-26 — Texture non diffusable.** Les cubes ne se diffusent jamais ; volumes et tableaux seulement si le moteur sait les diffuser ; toute texture dont la queue de petits niveaux est longue garde tous ces niveaux inline.

## 10. Coûts observés

Constats de lecture, pas mesures. Les nombres sont des valeurs par défaut lues.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Parcours de dossiers, lecture d'en-têtes de paquets | I/O | premier lancement, ou cache invalide, ou fichiers modifiés | nombre de fichiers ; jusqu'à quinze threads de découverte |
| Intégration des résultats dans le registre | thread de jeu, verrou d'écriture | pendant le démarrage de l'éditeur | nombre d'assets ; tranches de quarante millisecondes |
| Requêtes de registre | verrou de lecture, indirection | continue | nombre d'assets ; sensible au choix d'index d'étiquettes |
| Résolution de redirection | scan synchrone sous verrou d'écriture | chemin inconnu | profondeur de la chaîne ; nombre de dossiers à scanner |
| Rechargement de paquet | thread de jeu, collecte, parcours du tas | modification externe | taille du tas, nombre de paquets rechargés, 2 collectes |
| Renommage d'asset | chargement de tous les référenceurs | déplacement dans l'éditeur | nombre de référenceurs |
| Construction de données dérivées | CPU (pool), mémoire | première rencontre d'un asset ou changement | nombre d'assets × plateformes × formats |
| Accès à un magasin distant | réseau | miss local | latence ; nœud désactivé au-delà d'un seuil |
| Chargement d'un paquet pour le cook | thread de jeu (création d'objets d'éditeur) | chaque paquet à cuire | nombre de paquets ; prélecture amortit l'E/S |
| Sauvegarde cook : récolte, noms, imports, exports | thread de jeu | chaque paquet à cuire | taille du paquet |
| Compilation de shaders | attente de la sauvegarde | matériaux nouveaux ou invalidés | nombre de permutations ; jobs concurrents = quatre fois le nombre de cœurs |
| Collectes pendant le cook | pause globale | tous les cinq cents paquets, ou pression | nombre d'objets vivants |
| Reprise d'un cook incrémental | I/O + hash | début de cook | nombre de paquets ; lots asynchrones |
| Mise en conteneurs | CPU compression, I/O | fin de cook | volume cuit ; réutilisation de blocs compressés si hash identique et même taille de bloc |
| Écriture du cache du gatherer | I/O, hash d'intégrité | différé d'au moins cinq minutes (et, pendant le scan, cent mille lectures) ; immédiat à l'arrêt | nombre d'assets |
| Chargement du registre embarqué | I/O, projection mémoire | démarrage du jeu | nombre d'assets embarqués ; préchargement asynchrone |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `AST-F1` | Le cook charge et sauvegarde sur un thread unique, avec des objets d'éditeur | planificateur sur le thread de jeu ; chargement = création d'objets ; libération uniquement par collecte globale périodique | débit borné par un cœur ; pauses de collecte ; pic mémoire ; le multi-processus compense en copiant tout le travail de chargement par processus | D1, D2, D10 | haute |
| `AST-F2` | Clés de données dérivées fragiles | identifiants de version écrits à la main dans les clés ; dépendances cachées (variable de console lue dans la clé d'un maillage) | contenu périmé servi, ou invalidations massives par précaution ; difficulté de raisonner sur ce qui invalide quoi | D10 | haute |
| `AST-F3` | Incrémentalité à deux moteurs | un mode ancien à base de dates et de réglages, un mode moderne à dépendances enregistrées ; le moderne exige le service Zen et que les classes déclarent leurs dépendances | comportements différents selon la configuration ; erreurs silencieuses pour les classes qui n'ont rien déclaré | D10 | haute |
| `AST-F4` | Démarrage de l'éditeur dominé par le scan | un thread de lecture d'en-têtes + cache validé par la seule date ; écriture du cache différée (pendant le scan : cinq minutes ET cent mille lectures cumulés ; après la recherche initiale ou un ajout de montage : cinq minutes) ; remise au thread de jeu en tranches | latence au premier lancement et après tout changement de cache ; travail sur le thread de jeu proportionnel au nombre d'assets | D10, D13 | haute |
| `AST-F5` | Verrou unique et non réentrant sur tout le registre | une écriture (scan synchrone, redirection) bloque les lectures ; évènements différés hors verrou pour éviter l'interblocage | goulot sous charge ; contraintes de conception lourdes sur tous les appelants | D2 | moyenne |
| `AST-F6` | Identité liée au chemin lisible et redirecteurs matérialisés | renommer ou déplacer laisse un asset-redirecteur, ou impose de charger et réécrire les référenceurs ; références souples découvertes par chargement | coût proportionnel aux référenceurs ; redirecteurs persistants qui polluent contenu et registre ; changements de fichiers en cascade | D10 | haute |
| `AST-F7` | Rechargement à chaud par parcours du tas | renommage de l'ancien paquet, chargement du nouveau, remplacement de références par balayage de tous les objets, deux collectes ; lots de taille un | coût élevé et fragile ; références brutes non repointées ; non incrémental | D1, D10 | haute |
| `AST-F8` | Identifiant runtime par hash du nom | identifiant 64 bits du nom ; collision détectée tard (mise en conteneur) | échec d'une livraison complète pour un conflit rare | hors liste | moyenne |
| `AST-F9` | La sauvegarde cook attend la compilation des shaders | préparation par plateforme propre aux objets, dont les matériaux ; paquet non sauvegardable tant que non prêt ; jobs concurrents liés au nombre de cœurs | latence de cook dominée par les shaders ; un matériau lent retarde son paquet | D6, D10 | moyenne |
| `AST-F10` | Import dont l'essentiel de la finalisation se passe sur le thread de jeu | cinq des six étapes de fabrique sont réservées au thread de jeu ; attente seulement possible dans des endroits sûrs | import de gros lots qui gèle l'éditeur ; réimports en cascade lents | D2, D10 | moyenne |
| `AST-F11` | Données dérivées de l'éditeur dupliquées (domaine éditeur) | une copie optimisée de chaque paquet source stockée dans le DDC, validée par un digest sur contenu, versions personnalisées et schémas de classes | stockage et temps de première ouverture ; logique de digest dépendante de la réflexion | D5, D10 | basse |
| `AST-F12` | Config du cache par fichiers de configuration multiples | graphe décrit par config, variables d'environnement, ligne de commande, paramètres utilisateur stockés | difficile de savoir quel cache est effectivement actif ; erreurs silencieuses de partage | hors liste | basse |
| `AST-F13` | Évènements du registre non pilotables par abonnement hors processus | évènements disponibles uniquement par rappels en code | outils et IA ne peuvent pas s'y abonner sans écrire du code natif | hors liste | basse |
| `AST-F14` | Sortie du cook décrite par chaque type, pas par le système | chaque type d'asset a sa propre voie d'écriture cuite, qui décide seule des retraits, des charges utiles diffusées et du format par plateforme ; règles de retrait dispersées (marques par objet, drapeaux par ressource, réglages par classe) | impossible de dire « ce que le cook retire » sans lire chaque type ; ajouter un type ou une plateforme demande de réécrire sa voie ; erreurs de retrait propres à un type | D10 | moyenne |
| `AST-F15` | Surveillance de fichiers sans compaction ni signal de perte (macOS) | liste d'évènements bruts, jamais fusionnés, remplie sur le thread principal avec un test d'existence synchrone par évènement ; aucun traitement des signaux de perte ou de changement de racine ; renommage non apparié ; départ « maintenant » sans rejeu | tempête d'évènements sur un gros import ; changements perdus sans le savoir ; dépendance totale à un cache de fichiers maison pour retrouver ce qui a changé éditeur fermé | D16 | moyenne |
| `AST-F16` | Suivi des sources par hachage complet des fichiers | le moniteur de réimport hache chaque fichier nouveau ou à vérifier (déplacements détectés par empreinte égale) en lisant tout son contenu | coût proportionnel au volume de sources à la première ouverture et à chaque gros dépôt ; aucun lien avec un identifiant du système de fichiers | D16 | basse |
| `AST-F17` | Navigateur dont les éléments passent par une source abstraite lourde | filtre en deux étages, texte traité par lots parallèles, entrées ajoutées avec quatre secondes de retard, tranche de quinze millisecondes par frame sur le thread de l'interface | liste qui bouge en retard après un import ; travail de filtrage sur le thread de l'interface qui grandit avec le nombre d'éléments ; latence à l'ouverture d'un gros dossier | D2, D16 | moyenne |
| `AST-F18` | Donnée dérivée de textures pas toujours ré-adressable | le mode « référence au cache de données dérivées » (éteint) ne couvre pas les textures virtuelles et exige un paquet sans données éditeur ; sinon les octets sont recopiés dans chaque paquet cuit | duplication du volume entre cache et paquets ; un seul mode adressé par contenu n'est pas disponible pour toutes les textures | D10 | basse |

## 12. Comportements discutables à ne pas reproduire

- **Redirecteur comme objet de contenu.** Fait pour préserver des références dans un graphe d'objets sérialisé ; la raison est historique. À reproduire : la préservation des références, pas la matérialisation.
- **Identité fondée sur un nom lisible qui porte à la fois le chemin disque et le nom logique.** Renommer, c'est changer l'identité.
- **Clés construites par concaténation de textes et de versions écrites à la main.** Source de périmés et de collisions.
- **Date comme unique preuve de fraîcheur du cache du registre.** Fragile face aux restaurations.
- **Cook qui retient un graphe d'objets d'éditeur et dépend de collectes pour tenir en mémoire.** Contrainte de l'architecture à ramasse-miettes.
- **Trois formats de livraison (fichiers séparés, archives à index, conteneurs à chunks)** coexistant avec des chaînes d'outils différentes. Le dernier est la cible.
- **Mode de cook itératif historique**, avec mise à jour par dates et par réglages sauvegardés.
- **Le registre appelé depuis le chargeur sous verrou, avec des chemins de contournement.** Complexité née de l'absence de séparation entre état et évènements.
- **Évènements du registre uniquement sur le thread de jeu.** Contrat commode mais qui force toute écriture à repasser par ce thread.
- **Paquets qui s'auto-déclarent « complets » en lisant l'état des classes C++.** Le digest de l'éditeur dépend de la présence de classes natives.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Registre séparé du chargement** : on peut interroger des métadonnées de milliers d'assets sans les charger.
- **Cache disque du gatherer** avec écriture atomique (fichier temporaire puis renommage), hash d'intégrité, versionnage et fragmentation.
- **Dépendances typées** : obligatoires ou non, utiles au jeu ou à l'éditeur, utiles au cook, gérées. Elles servent le chargeur, le cook et les conteneurs.
- **Filtre composé à sémantique claire** (ET entre composantes, OU dans une composante) et précompilé.
- **Évènements différés hors verrou** et contrat « jamais d'appel de rappel sous verrou ».
- **Registre réduit pour le build** : filtrage des étiquettes par classe (liste d'autorisation ou d'interdiction), stockage compact, projection mémoire.
- **DDC à clés par contenu** : valeurs adressées par hash, politique par requête (local, distant, existence seule, enregistrement partiel), hiérarchie de magasins ordonnée, partage d'équipe, nœud distant désactivé si trop lent.
- **Fonctions de construction pures et versionnées**, avec définition (ce qu'on veut), action (version figée) et sortie ; programme travailleur distant ; messages de construction déterministes.
- **Journal des opérations par paquet** et empreintes de dépendances qui rendent l'incrémental fiable.
- **Dépendances de cook captées automatiquement** (lectures de configuration, requêtes de registre) plutôt que déclarées partout.
- **Diagnostics de non-déterminisme** et mode de comparaison entre deux cooks.
- **Machine à états par paquet** (demande, chargement, sauvegarde), grappes de requêtes triées feuille-vers-racine, prélecture, détecteur d'absence de progression.
- **Cook à la volée** : un client demande un paquet, le serveur le cuit à la demande, y compris les shaders.
- **Cook multi-processus** avec rééquilibrage.
- **Conteneurs** : ordre disque par composantes fortement connexes, regroupement guidé par profils de jeu, blocs compressés réutilisables par hash, alignement mémoire-mappé, chiffrement et signature, partitions.
- **Données volumineuses adressées par hash de contenu**, séparables du paquet sans le réécrire.
- **Détection de collision d'identifiants** (même tardive).
- **Fichier source suivi avec horodatage et hash**, import par graphe neutre et pipelines, traducteur hors processus pour les bibliothèques non sûres.
- **Rechargement avec phases d'évènements** permettant aux systèmes de se rattacher.
- **Règles ordonnées d'exclusion et d'attribution de parties livrables**, par plateforme et configuration.
- **Classes de charges utiles** (inline, diffusée, optionnelle) : le paquet dit lui-même ce qui peut manquer sans empêcher le chargement ; les plus gros niveaux de texture et les niveaux de maillage les plus lointains sont séparables, et le projet peut ne pas les livrer.
- **Un seul format compressé et déjà adapté à la plateforme** pour chaque son, chaque animation et chaque texture : aucune conversion à l'exécution.
- **Cache de fichiers à empreinte** pour les sources : fiable face à une date restaurée, détection des déplacements, persistant, avec un délai d'immobilité pour ne pas importer à moitié.
- **Navigateur : sources de données abstraites** où les extensions ajoutent leurs propres dossiers virtuels, filtres et menus ; vignettes bornées en temps par frame ; collections dynamiques qui servent de filtres ; glisser-déposer d'un fichier du système qui lance l'import sans bloquer le programme d'origine.
- **Retrait d'objets éditeur par règle récursive** (objet, contenant, classe, modèle), avec cache : un seul principe pour tout type.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Chaque asset a une identité stable qui survit à un déplacement ou un renommage. Un renommage ne doit pas imposer de réécrire les référenceurs ni de charger les paquets qui le référencent.
- **EX-2.** Les références souples sont résolues sans scan global bloquant ; une référence orpheline est un état observable et non une erreur silencieuse.
- **EX-3.** Le registre répond aux requêtes sans charger les assets, ne bloque jamais les lecteurs pendant un scan, et expose des évènements abonnables de l'extérieur.
- **EX-4.** Le démarrage de l'éditeur ne relit pas les paquets inchangés : la fraîcheur d'un cache se prouve par le contenu ou par un identifiant robuste, pas uniquement par une date.
- **EX-5.** Le coût de démarrage de l'éditeur sur le thread principal ne dépend pas du nombre d'assets.
- **EX-6.** Le graphe de dépendances conserve les natures : obligatoire ou non, jeu ou éditeur, build, gestion.
- **EX-7.** Le registre embarqué dans un build ne contient que les étiquettes utiles au jeu, se charge sans désérialisation lourde et en asynchrone.
- **EX-8.** Toute donnée dérivée est adressée par la somme de toutes ses entrées : contenu source, réglages, version de la fonction, plateforme, format. Aucune version écrite à la main ne doit pouvoir être oubliée ; aucune dépendance globale cachée.
- **EX-9.** Les fonctions de construction sont pures, versionnées par une empreinte de leur code ou de leurs paramètres, et peuvent s'exécuter localement ou à distance.
- **EX-10.** Le cache a au moins deux niveaux (local, partagé), des politiques par requête, une désactivation automatique d'un magasin lent, et se vide sans perdre de contenu.
- **EX-11.** Le cook est incrémental par défaut et adressé par contenu : un paquet n'est refait que si son empreinte de dépendances change. Un seul mécanisme, sans mode « à dates ».
- **EX-12.** Les dépendances de cook sont captées automatiquement quand c'est possible, et vérifiables quand elles sont déclarées.
- **EX-13.** Le cook est déterministe : mêmes entrées et mêmes réglages donnent des sorties identiques octet pour octet. Un outil de comparaison existe.
- **EX-14.** Le cook est parallèle sans ramasse-miettes : le chargement, la transformation et l'écriture des paquets s'exécutent en parallèle, avec une mémoire bornée et libérée de façon déterministe.
- **EX-15.** Un format par plateforme est produit à partir d'une même source ; l'ajout d'une plateforme n'invalide pas les autres.
- **EX-16.** La sortie du cook est directement un conteneur adressable, ordonné pour l'ordre de lecture, avec compression par blocs, chiffrement optionnel et signature optionnelle.
- **EX-17.** Une collision d'identifiants est détectée dès la création d'un asset, pas à la livraison.
- **EX-18.** Le cook à la volée est supporté : un client demande, le serveur cuit et sert, avec compilation de shaders à la demande.
- **EX-19.** Import, réimport et rechargement s'exécutent hors du thread de jeu autant que possible ; un asset modifié est rechargé à chaud sans balayage global du tas.
- **EX-20.** Le lien entre un asset et son fichier source est stocké avec hash de contenu ; un changement de source déclenche un réimport sans passer par une date.
- **EX-21.** Chaque action de ce système est pilotable de bout en bout par commande, sans fenêtre (voir section 16).
- **EX-22.** Les cooks sont reproductibles et rejouables : une session de cook s'exporte en liste de commandes.
- **EX-23.** La sortie du cook de chaque type d'asset est décrite par un contrat commun (ce qui est retiré, ce qui est écrit pour la plateforme, ce qui est diffusé, ce qui est optionnel) et vérifiable : un rapport de cook dit, pour chaque asset, ce qui est dans le paquet et ce qui est hors du paquet.
- **EX-24.** Aucune donnée source brute n'entre dans un paquet livré ; seule la donnée dérivée de la plateforme cible, adressée par contenu, y entre. Une plateforme sans rendu, sans son ou sans animation n'écrit pas la donnée correspondante, sauf exception déclarée par type.
- **EX-25.** Les charges utiles volumineuses (niveaux de texture, niveaux de maillage, morceaux de son, tuiles) se classent en inline, diffusées et optionnelles ; une charge optionnelle absente n'empêche jamais le chargement.
- **EX-26.** La surveillance de fichiers de chaque plateforme livre des changements compactés (un fichier, un évènement par fenêtre de temps), signale explicitement les pertes et les changements de racine, et déclenche alors un nouveau parcours borné ; elle ne dépend pas d'un test synchrone du disque par évènement.
- **EX-27.** Les changements survenus pendant que l'éditeur est fermé sont retrouvés par comparaison à un état connu par contenu ou par identifiant robuste, sans relire les fichiers inchangés.
- **EX-28.** Un renommage ou un déplacement de fichier source est apparié sans relecture complète du fichier quand le système de fichiers le permet.
- **EX-29.** Un fichier encore en cours d'écriture n'est jamais importé : l'immobilité se prouve (taille et date stables, ou accès exclusif), pas par un délai fixe seul. Ce délai est un réglage.
- **EX-30.** Le navigateur d'assets interroge un index qui ne bloque jamais l'interface : filtrage et tri sur un autre thread, résultats par lots, entrées nouvelles visibles sans saut de la liste, et ouverture d'un dossier de cent mille éléments sans dépasser le budget d'une frame.
- **EX-31.** Le navigateur offre : arbre de chemins avec favoris, grille et liste à vignettes à échelle réglable, recherche texte qualifiable (nom, chemin, classe, type, collection, étiquette), filtres combinables, collections statiques et dynamiques, historique, tri mémorisé.
- **EX-32.** Déposer un fichier du système sur un dossier du navigateur l'importe dans ce dossier, sans bloquer le programme d'origine ; un dossier non modifiable ou une extension non reconnue sont refusés visiblement avant le dépôt.
- **EX-33.** Toute action du navigateur (créer, renommer, déplacer, filtrer, ouvrir une collection, régler l'échelle, importer) est une commande pilotable sans fenêtre, et son état est lisible.

### Questions

- **Q-1.** Quelle est l'identité stable d'un asset : un identifiant opaque, un hash de contenu, un chemin ? Comment concilier lisibilité, déplacement et unicité entre plugins ?
- **Q-2.** Comment une référence souple survit-elle à un renommage sans redirecteur matérialisé ? Où est tenue la table de correspondance ?
- **Q-3.** Quelle est l'unité de cook : le paquet, l'asset, le chunk de contenu ? Comment gérer les contenus qui produisent d'autres paquets ?
- **Q-4.** Comment les dépendances de cook sont-elles déclarées ou captées pour que l'incrémental soit sûr par défaut, y compris pour les types ajoutés plus tard ?
- **Q-5.** Quelle est la frontière entre cache local et cache partagé ? Quelle politique d'éviction, quel service ?
- **Q-6.** Les données dérivées de l'éditeur (copie optimisée des paquets sources) sont-elles utiles quand le format source est déjà lisible sans désérialisation ?
- **Q-7.** Faut-il un format de paquet de développement distinct du format livré, ou un seul format avec des vues ?
- **Q-8.** Comment garantir qu'un cook d'équipe sur plusieurs machines (cache partagé) reste déterministe ?
- **Q-9.** Comment pilote-t-on le cook (progression, annulation, évènements) pour qu'une IA ou la CI le suive ?
- **Q-10.** Le registre est-il un système distinct, ou une vue sur le même index que celui du cook et des conteneurs ?
- **Q-11.** Comment le rechargement à chaud d'un asset interagit-il avec les références détenues par la simulation, le rendu et le script ?
- **Q-12.** Le service local de stockage doit-il être un processus séparé (isolation, partage entre projets) ou intégré (simplicité) ?
- **Q-13.** Faut-il garder la distinction classique entre contenu « source » et contenu « cuit », ou le format de développement peut-il être le format livré, avec des charges utiles optionnelles qu'on retire au besoin ?
- **Q-14.** Comment décrire de façon uniforme, pour tout type d'asset, la frontière inline, diffusée et optionnelle, tout en laissant chaque type la placer selon ses besoins (premier morceau d'un son, petits niveaux d'une texture) ?
- **Q-15.** Sous macOS, l'interface d'évènements du système suffit-elle, ou faut-il la compléter par un parcours périodique borné du dossier, ou par un identifiant de volume et de fichier fournis par le système, pour ne rien perdre ?
- **Q-16.** Quelle empreinte retient-on pour reconnaître un fichier source inchangé : empreinte complète, empreinte partielle (début, fin, taille), ou identifiant du système de fichiers plus date ?
- **Q-17.** Le navigateur doit-il lire le registre directement, ou passer par une couche de sources abstraites où le contenu non-asset (dossiers virtuels, sources distantes, fichiers non importés) se branche ?
- **Q-18.** Les vignettes se stockent-elles dans un cache externe adressé par contenu, ou avec l'asset ? Qui les recalcule quand une dépendance change ?

## 15. Limites de cette spec

- **Lu en profondeur** : interface du registre, gatherer et cache, état et options de serialisation, requêtes, redirection ; noms de paquets, chemins souples, redirections ; sauvegarde de paquets (étapes) ; boucle, états, grappes et incrémental du cooker ; interface d'écriture de paquets cookés ; interface et configuration du DDC, clés des textures et des maillages ; domaine éditeur (digest) ; mise en conteneurs (formats, ordre, collisions, compression) ; rechargement ; renommage. Complété le 2026-12-05 : surveillance de dossiers de plateforme sous macOS en entier, cache de fichiers et moniteur de réimport (machine à états, seuils, réglages par défaut) ; voies de sérialisation cuite des textures, maillages statiques, matières, animations, sons et niveaux ; retrait des objets éditeur à la sauvegarde ; structure du navigateur de contenu (sources de données, vue, filtres, vignettes, glisser-déposer, abonnements au registre).
- **Lu seulement en en-tête ou en survol** : cadre de construction du DDC (travail, ordonnancement, exécution distante), `[à vérifier]` détail du réordonnancement des tâches ; magasins concrets (Zen, HTTP, système de fichiers, S3) ; Interchange ; format interne des archives ; cache de fichiers du moniteur (lu dans son interface et ses chemins de détection de déplacement, pas dans ses chemins d'erreur) ; menus contextuels et widgets du navigateur (lus par leurs données et leurs budgets, pas ligne à ligne). Interchange, avant le design de l'éditeur (P8) ; le reste, avant le design d'assets (P4) seulement s'il est utilisé.
- **Lacunes de la sortie du cook** (annoncées, pas toutes comblées) : instances de matière ; sons dont la donnée est diffusée (taille des morceaux, politique exacte du premier morceau) ; données de collision, de navigation et de physique cuites par asset (voir `physique` et `monde`) ; polices, textures de glyphes et tables de localisation (voir `interface-en-jeu`) ; acteurs et composants d'un niveau non partitionné au-delà de la liste d'acteurs et des données de streaming de textures. À lire avant le design d'assets (P4) si le design touche ces types ; sinon avant le design du type concerné.
- **Non lu** : le serveur Zen lui-même (processus externe) ; politiques d'éviction des magasins de cache ; mécanique exacte du rééquilibrage multi-processus ; traitement de la bibliothèque de shaders (voir `shaders-et-pipelines`) ; fichiers Verse ; virtualisation de données volumineuses (backends). À lire avant le design d'assets (P4), sauf le traitement de la bibliothèque de shaders (voir sa spec).
- **Incertitudes** :
  - `[à vérifier]` plafond mémoire effectif d'un cook de grande taille et seuils réels en production.
  - **`[à vérifier]` — surveillance de fichiers sous macOS** : le code de la plateforme est lu en entier (flux 5) ; ce qui reste à établir est le comportement du système lui-même : si, et dans quels cas, l'interface d'évènements d'Apple fusionne ou perd des évènements, signale un besoin de relire un sous-arbre, ou rejoue l'historique. Source : documentation d'Apple, à lire avant le design d'assets (P4) et celui de l'éditeur (P8). Le design ne doit pas supposer que le système livre un évènement par changement.
  - `[à vérifier]` si le thread principal du système est aussi le thread de jeu sous macOS dans cet éditeur.
  - `[à vérifier]` comportement exact du cache du registre en cas de lecteur partagé en réseau.
  - `[à vérifier]` coût mesuré du démarrage d'un registre de plusieurs centaines de milliers d'assets (aucune mesure faite).
  - `[à vérifier]` exposition réelle des fonctions de registre par script externe (Python) et par commande : seules les fonctions annotées pour les plans graphiques ont été constatées.
  - `[à vérifier]` pour chaque affirmation de la sortie du cook marquée telle dans le flux 4.
- **Renvoi pour le design de la scène (P1)** : la relecture d'un document par une version plus ancienne (versions par domaine, refus d'un document trop récent, renommages déclarés, conservation ou perte des données inconnues), les compositions réutilisables et leurs surcharges, et les identités à travers renommage, déplacement, copie et fusion sont lues dans `core-modele-objet.md`, sections 4.7 à 4.9 : c'est fait, et rien de ces trois sujets n'est à relire ici. Aucune des incertitudes ci-dessus ne touche une décision des designs `scene.md` ou `ecs.md` (elles concernent le cook, le cache, le suivi de fichiers et l'éditeur : P4 et P8). Le cas limite CL-17 (versions de sérialisation) et le défaut `AST-F6` (identité liée au chemin) se lisent avec ces sections.
- **Dépend d'autres specs** : chargement runtime des conteneurs ; formats de textures et de maillages côté rendu ; compilation de shaders ; modèle d'objet (réflexion, ramasse-miettes) ; éditeur (interactions, annuler/rétablir) ; pilotage et automatisation (console, API distante).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Ce qui est constaté dans UE (lu, sauf mention) :

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Lancer un cook complet pour une ou plusieurs plateformes | action | outil en ligne de commande (programme de cook), éditeur (cook depuis le menu), automatisation de build | oui | nombreux options de ligne de commande ; non découvrables par commande |
| Cook incrémental ou recook forcé | réglage | options de ligne de commande, configuration | oui | le mode par défaut dépend de la présence du service Zen |
| Cook à la volée (serveur, client) | action | ligne de commande côté éditeur et côté jeu | oui | messages réseau propres : cuire un paquet, recompiler les shaders, recuire des paquets |
| Demander le cook d'un paquet, le marquer comme modifié | action | code, console de l'éditeur, évènements éditeur | partiel | pas d'API distante générique constatée |
| Annuler un cook, vider les résultats d'une plateforme | action | code uniquement (appels du serveur de cook) | non | `[à vérifier]` accessible depuis la console d'un cook en éditeur |
| Statistiques de cook, progression, paquets en attente, mode de blocage | lecture | journal, commande de statistiques | partiel | pas de sortie structurée ; pas d'abonnement |
| Cook multi-processus (nombre de travailleurs) | réglage | ligne de commande, configuration | oui | journaux des travailleurs redirigeables |
| Construire ou remplir le cache DDC | action | outil en ligne de commande dédié | oui | idem pour nettoyer le cache |
| Choisir le graphe de cache (local, partagé, froid, chaud, création de paquets) | réglage | configuration, variable d'environnement, ligne de commande | oui | trois canaux qui se recouvrent |
| Vérifier le déterminisme du cache (échantillonnage) | réglage | ligne de commande | oui | idem pour rejouer des opérations de cache |
| Statistiques du cache (accès, taux de réussite, temps) | lecture | console, panneau de l'éditeur | partiel | panneau seulement pour la vue complète |
| Scanner des chemins ou fichiers, attendre la fin du scan | action | code, plans graphiques, éditeur | partiel | `[à vérifier]` console |
| Requêtes de registre (par chemin, classe, étiquette, dépendances, référenceurs) | lecture | code, plans graphiques (fonctions annotées), navigateur de contenu | partiel | script externe `[à vérifier]` |
| État du scan (en cours, terminé, progrès) | lecture | code, évènements | partiel | pas de lecture par commande |
| Évènements d'ajout, retrait, renommage, mise à jour, fin de scan | évènement | rappels en code, plans graphiques | non | aucun abonnement externe |
| Dump de l'état du registre, mémoire occupée | lecture | console de développement | oui | dépend de la configuration de build |
| Importer un fichier source | action | éditeur (glisser-déposer, menu), code, script d'éditeur, outil de réimport automatique | partiel | pas de commande générique constatée |
| Réimporter, changer la source d'un asset | action | éditeur, code, script d'éditeur | partiel | idem |
| Surveillance de dossiers de sources | réglage | paramètres de l'éditeur | non | seulement par interface |
| Renommer ou déplacer un asset, corriger les redirecteurs | action | éditeur, code, script d'éditeur | partiel | le chargement des référenceurs passe par des dialogues |
| Recharger un paquet | action | commande de console de l'éditeur, boîte de dialogue, contrôle de version | partiel | |
| Sauvegarder un paquet (hors cook) | action | éditeur, code, commandlet de resauvegarde | oui | resauvegarde en lot possible par commandlet |
| Résoudre un chemin souple, charger | action | code, plans graphiques | partiel | |
| Construire les conteneurs d'E/S, créer une archive, signer, chiffrer | action | outils en ligne de commande, automatisation de build | oui | options nombreuses |
| Règles de répartition en parties livrables | réglage | fichiers de configuration | oui | |
| Choisir la plateforme cible, formats de textures et de shaders de la plateforme | réglage | paramètres du projet, configuration par plateforme | partiel | |
| Activer ou régler la surveillance de sources (dossiers, délai d'immobilité, création et suppression automatiques, invite, détection au démarrage) | réglage | paramètres de l'éditeur (valeurs par défaut du code : voir flux 5) | non | `[à vérifier]` console ; déjà noté plus haut : seulement par interface |
| Ajouter ou retirer un dossier surveillé à l'exécution | action | code (poignée par ajout) | non | pas de commande générique constatée |
| Compter, lister et traiter les changements de sources en attente | lecture + action | invite de l'éditeur, code | non | aucune lecture structurée |
| Filtrer, rechercher, trier, changer d'échelle ou de mode dans le navigateur | action + réglage | interface ; réglages mémorisés par instance en configuration | non | les réglages d'affichage se lisent dans des fichiers de configuration ; aucune commande constatée |
| Créer, supprimer, utiliser une collection (statique ou dynamique) | action | interface, code, extension | partiel | stockée en fichiers texte `[à vérifier]` ; partage par contrôle de version |
| Définir des favoris de chemins | action + réglage | interface, configuration | partiel | |
| Régler les vignettes (pool, temps réel, cache externe) | réglage | paramètres de l'éditeur, configuration | partiel | taille du pool et budget par frame fixés dans le code lu |
| Déposer des fichiers du système pour les importer | action | glisser-déposer, menu d'import, code | partiel | pas de commande ; import de lot par script d'éditeur |

Trous à ne pas reproduire : la plupart des lectures d'état (progression, résultats, caches) n'existent que dans les journaux ou dans des panneaux ; il n'y a pas d'abonnement aux évènements du registre ni du cook hors du code natif ; l'annulation et le nettoyage d'un cook ne sont pas accessibles par commande ; les réglages de surveillance de dossiers et d'import ne sont que par interface.
