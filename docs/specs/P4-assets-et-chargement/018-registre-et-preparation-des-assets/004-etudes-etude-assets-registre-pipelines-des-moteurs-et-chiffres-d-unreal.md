# Étude du registre et de la préparation des assets — partie 2/5 : pipelines des moteurs et chiffres d'Unreal
Index : [002-etudes-etude-assets-registre.md](002-etudes-etude-assets-registre.md)

Date de l'état de l'art : 2026-12-18. Marques : **[Mn]** source (liste en fin de partie) ; **[I]** inférence ; **[NV]** non vérifié. Aucun chiffre ne vient d'une mesure de notre moteur.

`001-etude-reference.md` décrit **comment** Unreal est écrit. Cette partie dit **ce qu'Epic publie** sur la vitesse de sa cuisson, et ce que font les autres moteurs. Unreal est le concurrent à battre, jamais un modèle (DEC-323).

---

## 1. Les chiffres qu'Epic publie sur la cuisson incrémentale

### 1.1 La source

Epic a présenté « Incremental Cooking in UE 5.7 » à l'Unreal Fest de Chicago 2026. La vidéo date du 2026-09-01. La page de la communauté date du 2026-12-09. L'orateur est Matt Peters, de l'équipe « données et pipelines » d'Epic. [M1]

**Réserves.**
- Les chiffres ci-dessous viennent de la **transcription automatique** de la vidéo. Une erreur de transcription est possible : **[NV]** jusqu'à une relecture de la vidéo.
- Le titre dit 5.7. L'orateur dit « prêt à l'emploi en 5.8 ». La description de la vidéo dit que le mode incrémental est « le défaut de 5.7 ». La transcription dit : la **collecte** des dépendances est active par défaut, mais **cuire de façon incrémentale reste à demander** (argument `-cook incremental`). La lecture de la transcription est la plus précise ; on la retient. [M1]

### 1.2 Les mesures citées dans la présentation [M1]

| Projet | Paquets | Cuisson complète | Cuisson « à vide » (rien n'a changé) |
|---|---:|---|---|
| Lyra | environ 4 000 | 2,7 min (la diapositive des étapes dit 145 s) | 28 s (« cinq fois moins ») |
| City Sample | environ huit fois Lyra | 14 min | 68 s |
| Fortnite | 1,5 million | 10,5 h (un processus) ; 1,5 h avec 8 travailleurs | 30 min |

Autres chiffres de la même présentation [M1] :
- Sur Lyra, charger et sauvegarder chaque paquet domine la cuisson complète. Le reste est de la comptabilité.
- Vérifier seulement que tout est à jour prendrait « 4 secondes » (valeur idéale citée pour l'idée du gain).
- Détail de la cuisson à vide de Lyra : **22 s** de corps de commande, dont 9 s de paquets de démarrage, 5 s de shaders globaux, 2 s de registre d'assets, 2,7 s d'évaluation des dépendances.
- Sur Fortnite, la cuisson à vide n'est pas vide : **2 500 paquets** de classes non sautables sont recuits à chaque fois.
- Sur Fortnite, une cuisson **typique** touche **611 000 paquets** (environ un tiers du total). Le gain par rapport à la cuisson complète tombe de 1 h à **35 min**.
- La collecte des dépendances coûte « quelques points de pourcentage de CPU » et du stockage ; la part est la même sur petit et gros projet.
- L'évaluation des dépendances se fait **en série**. Epic prévoit de la paralléliser.
- Conseil explicite d'Epic : **ne pas cuire une version livrée de façon incrémentale**. « Même 0,1 % de chance d'envoyer des données périmées aux joueurs est trop. » Faire une cuisson complète pour la version candidate.

### 1.3 Ce que disent les utilisateurs (forum d'Epic)

- Un projet avec 2 500 paquets recuits à chaque fois : **plus de 20 min** par déploiement sur 5.6. Cause donnée par Epic : seules les classes du **moteur** sont autorisées au saut ; les classes du projet ne le sont pas tant qu'on ne les autorise pas. Après autorisation : 10 à 15 min, avec encore environ 250 paquets recuits sans raison claire. [M2, 2025-10-27]
- Un autre projet : gain moyen de **8 %** avec l'incrémental (une minute en moyenne) ; « import Zen + cuisson prend à peu près autant qu'une cuisson complète ». Après autorisation des classes du projet : environ 2 min. [M2, 2026-10-05]
- Epic fournit deux outils de diagnostic : `-IncrementalValidate` (vérifie que les paquets sautés auraient produit la même sortie) et `-CookIncrementallyModifiedDiagnostics` (écrit **quelle dépendance** a fait recuire chaque paquet). [M2]

Une source de presse japonaise du 2025-12-19 (conférence GTMF) rapporte que pour City Sample, la cuisson de 5.7 prend environ **un quart** du temps de 5.1, avec moins de mémoire. Matériel non donné. [M3]

### 1.4 Ce que cela montre [I]

1. L'incrémental d'Unreal **marche**, mais il est **opt-in**, il demande une autorisation explicite par classe, et Epic le déconseille pour la livraison. Cause : il repose sur des dépendances que le code **déclare à la main** ou que la réflexion capte ; ce qui n'est ni l'un ni l'autre peut rester caché.
2. Le coût d'un « rien n'a changé » **grandit avec le nombre de paquets** : 28 s, 68 s, 30 min. C'est la signature d'un parcours complet.
3. La part « incrémentale » de gain sur un changement typique est limitée par le taux de **recuisson inutile** : sur Fortnite un tiers de la cuisson est refait par un changement ordinaire.
4. Epic a déjà un diagnostic « pourquoi ce paquet est recuit » et une vérification « le saut était-il correct ». Ce sont des **parités** à atteindre, pas des gains.

---

## 2. Unity

**Identifiant d'import.** Unity calcule, pour chaque asset, un `ImportResultID` (avant : `ArtifactID`). Il dépend des **entrées** de l'import. Une dépendance « de produit » (un asset qui lit le **résultat** d'un autre) relance l'import quand cet identifiant change. [M4]

**Changement annoncé pour Unity 6.4.** Les équipes d'Unity prévoient de passer à un `ImportResultOutputID`, fondé « uniquement sur les données qui sortent du pipeline d'import, pas sur les entrées ». C'est la **coupure précoce** : si l'import d'un asset rend la même sortie, ses dépendants ne sont pas réimportés. [M4, billet du 2025-10-20 ; « prévu » à cette date : **[NV]** pour la version livrée]

**Import hors du processus de l'éditeur.** « Parallel Import » lance des **travailleurs d'import** (instances sans fenêtre de l'éditeur). Il couvre textures, modèles, sons, vidéos, shaders, préfabs, matières. Les autres types restent séquentiels. Le nombre de travailleurs par défaut vaut **25 %** des cœurs logiques, « pour que l'éditeur reste réactif ». Les post-processeurs écrits par les projets doivent être **autonomes et déterministes** : ils tournent dans le travailleur. [M4]

**Cache d'équipe (Accelerator).** Il garde les résultats d'import, la compilation des shaders et la compression des textures. Le **cache des résultats d'import est désactivé par défaut** dans les nouveaux projets après Unity 6.5. La documentation en donne la raison : un résultat peut être **non déterministe** à cause de dépendances non enregistrées, de post-processeurs qui modifient la sortie sans contrôle, et d'**écarts de calcul flottant**. [M4]

**Défauts relevés par un utilisateur (2025-02-26).** L'Accelerator ralentit l'import parallèle : un import fini attend l'envoi du précédent. Résultat : « quatre imports pendant 250 ms, puis un envoi pendant 800 ms ». Le téléchargement traite aussi les imports par lots de 128 en série. Version d'Unity non donnée dans l'extrait : **[NV]**. [M4]

**Surveillance.** La préférence « Directory Monitoring » n'existe que sous **Windows**. Ailleurs, l'éditeur parcourt tout le projet quand la fenêtre reprend le focus. [M4]

**Ce qui est bien [I].** Les travailleurs d'import hors processus et la coupure précoce (annoncée). **Ce qui ne convient pas :** le cache d'équipe désactivé par défaut montre que le déterminisme n'est pas tenu.

---

## 3. Godot

- **Détection.** Un fichier d'import `<asset>.import` à côté de la source, un dossier caché `.godot/imported/` hors du suivi de version, et une somme **MD5** de la source. Si la somme change, l'asset est réimporté. [M5]
- **Identité.** Un UID par ressource, stocké dans le fichier d'import. Depuis Godot 4.4, un fichier `.uid` suit aussi les scripts et les shaders, pour qu'un déplacement ne casse pas les liens. [M5]
- **Fil de l'import.** Un importeur ne tourne en parallèle que s'il le déclare (`_can_import_threaded`, faux par défaut). [M5]
- **Défaut relevé (ticket du 2026-12-15).** Quand un fichier change, Godot **réimporte aussi toutes ses dépendances**, même celles dont la source et les réglages n'ont pas bougé. Cas cité : une modification d'un glTF réimporte toutes ses textures, avec leur compression ; sur un niveau, 85 % du temps d'import va à quatre assets inchangés. [M5]
- **Débat sur le hachage (2020).** Les mainteneurs préfèrent un hachage plus rapide que MD5 plutôt que plus sûr, parce que des utilisateurs importent des gigaoctets. [M5]

**Lecture [I].** Godot est simple et lisible, mais sans coupure précoce : le coût d'un changement grandit avec les dépendants. C'est le défaut que la coupure par contenu de sortie supprime.

---

## 4. Bevy

- Les fichiers `.meta` sont écrits à côté de la source. Le processeur calcule un **BLAKE3** sur les octets de l'asset plus ceux du `.meta` (`hash`), et un `full_hash` qui y ajoute le `full_hash` de chaque dépendance de traitement. [M6]
- Le code lu relit **tout le fichier** pour le hacher, sans raccourci par date. Un ticket de suivi de 2023 liste « stocker la date de dernière modification pour éviter le hachage coûteux » comme tâche à faire. Le ticket peut être périmé : **[NV]**. [M6]
- Le journal des transactions du processeur sert à reprendre après un arrêt brutal. [M6]
- Le processeur reste un chantier actif en 0.18 (2026-01-13) : nouveaux noms courts de processeurs ; la page du livre le présente comme une fonction de « publication ». [M6]

**Lecture [I].** C'est le modèle le plus proche de DEC-295 en Rust (hachage BLAKE3, empreinte transitive), mais sans le raccourci date + taille que le mainteneur a choisi.

---

## 5. O3DE (Open 3D Engine)

- Un **processus de fond** « Asset Processor » surveille les dossiers sources, appelle les **constructeurs** (« builders »), et range les **produits** dans un cache. Une base de données garde pour chaque fichier la date, l'empreinte du contenu, et pour chaque travail l'empreinte et ses produits. [M7]
- **Empreinte du travail** : dates des sources et des dépendances, plus la **version du constructeur**. Si la version change, tout ce qu'il a produit est refait. [M7]
- **Dépendance précise sur les produits.** Un travail peut dépendre de **sous-identifiants** précis d'un autre travail. Il ne se relance que si **l'empreinte de ces produits** change. C'est une coupure précoce partielle, par produit. [M7]
- **Démarrage « rapide »** : le mode explique son coût par étapes (collecte des dates : très faible ; requête de chaque constructeur sur chaque source : très élevé). On saute l'analyse d'une source si sa date, celles de ses dépendances et la version du constructeur sont inchangées et si le dernier travail a réussi sans avertissement. [M7]
- Hypothèse du système : l'Asset Processor est **le seul** à toucher le cache. Si on le modifie à la main, « les changements ne sont pas suivis ». [M7]
- Le même processus envoie les notifications de rechargement à chaud à l'éditeur et au jeu. [M7]

**Lecture [I].** Bon modèle de séparation « un processus de fond, un cache qu'il est seul à écrire ». Il fait confiance aux **dates** au démarrage (la faiblesse de DEC-295 point 3 sans la règle « racy » ; voir partie 006). Notre version : un démon, des empreintes de contenu, la coupure par sortie.

---

## 6. Les studios AAA qui ont publié

Les sources ci-dessous sont des diapositives de conférences. Les textes d'extraction sont parfois tronqués ; ce qui est ambigu est marqué.

### 6.1 Far Cry 5 (Ubisoft Montréal, GDC 2018)

Conférence de R. Quenin. [M9]

- **Échelle.** Une construction de nuit = 560 Go de sorties, plus de 4,5 To d'E/S (lecture + écriture, trois plateformes), **plus de 20 millions de nœuds** dans le graphe, plus de 120 types d'assets. Une nuit type : 116 exports d'éditeur (20 à la fois), 20 millions de nœuds évalués, shaders des trois plateformes en **10 min en incrémental**. Une machine, 2 h 00 pour la partie citée à 4,5 To d'E/S.
- **Cuisson à vide.** « No-Op build (1,5 M nœuds) : **28 s** (654 000 relevés de date, 267 listages de dossier). »
- **Clé de cache.** MD5 de : nom du nœud (fichier), **version du processeur**, **réglages du processeur**, **CRC du contenu** de la source. La valeur contient la sortie et les dépendances d'exécution émises. Une « boîte à sable » redirige les sorties.
- **Détection des lectures non déclarées.** Ils **interceptent les appels système de fichiers** de Windows (API « hooking ») pour savoir ce que lit un traitement tiers.
- **Moteur « en service ».** Le moteur ne consomme que des données binarisées ; il n'a **aucun chemin de code pour les données d'outil**. Une cuisson « juste à temps » (JIT) binarise un asset **à la demande, seulement si nécessaire**. Le constructeur d'assets existe aussi en **mode service** pour l'édition en direct.
- Le graphe de dépendances est **évalué une seule fois** par nœud (« une seule opération d'E/S par fichier »).

Pour Far Cry 4 (GDC 2015), le même auteur décrit un **cache réseau d'assets binarisés** sur des machines ordinaires qui bat du matériel commercial à un million de dollars (résumé de la conférence ; chiffres non lus). **[NV]** [M9]

### 6.2 Overwatch (Blizzard, GDC 2017)

Conférence de D. Clyde, « The Data Building Pipeline of Overwatch ». [M8] Extrait lu seulement (une page) :
- « DataBuild --incremental : ne reconstruis pas ce que tu as déjà construit » ; « doit être fiable à 100 % ».
- Pour chaque asset, on récupère **l'arbre complet de ses dépendances, on le trie, on le hache**.
- Contrôle à plusieurs niveaux : d'abord au niveau du **type**, puis une base **par branche**, puis une base « sans branche » qui associe l'empreinte d'entrée aux enregistrements de sortie, **indépendante de la branche et de la configuration**.

Le reste de la conférence n'a pas été lu : **[NV]**.

### 6.3 Frostbite (EA / DICE)

Diapositives « Scaling the Pipeline » de S. Boberg (Frostbite), vers 2014, relues sur un site tiers : **[NV]** pour la date exacte et l'événement. [M10]

- Échelle de Battlefield 3 : 500 Go de sources DCC, 80 Go de données natives (100 000 fichiers), environ **18 Go** de données cuites (PC), **100 000 étapes de construction**.
- **Cache.** Clé = SHA-1 du **contenu** des entrées + réglages + **version de la fonction de construction « manuelle »**. Une fonction cachable se coupe en deux phases : la première **déclare ses entrées**, la seconde fait le travail. Le planificateur lance la première, interroge le cache, et ne lance la seconde qu'en cas d'échec.
- **Mesures.** Meilleur cas : **15 min 30 s** (SSD, deux Xeon 2687W, 32 Go), dont **45 s d'« indexation »** (relations, métadonnées, SHA-1 de tous les fichiers…). Système vierge, données prises sur le réseau : 25 min (débit : environ 500 Mo/min). Charge « limitée par le CPU, peu parallèle ».
- Objectifs écrits : « temps passé à attendre le build = gaspillage » ; optimiser le démarrage à froid, le débit **et le temps de retour des builds itératifs**.

**Lecture [I].** La « version manuelle de la fonction » est le même défaut que celui d'Unreal (CL-9 de `001-etude-reference.md`). La séparation en deux phases (déclarer d'abord, calculer ensuite) est une bonne idée : elle se traduit chez nous par des cuiseurs qui **reçoivent** leurs entrées au lieu de les lire (partie 007).

Une présentation d'EA SEED (GDC 2025) sur les « jeux de textures » dit que le moteur ne donne qu'un cadre « lâche » pour construire des données **en arrière-plan pendant que la personne édite**, et qu'il faut déclencher à la main des évènements pour tout garder synchronisé. [M11]

### 6.4 Decima (Guerrilla, Horizon Forbidden West, GDC 2023)

Conférence de D. Marcelis. Résumé de l'éditeur : la base d'assets et le chargement ont été refaits pour tenir **des millions de fichiers**. Tout le contenu est servi **depuis un seul serveur**, et les **métadonnées de tous les assets sont tenues en mémoire**. « Nous pouvons travailler sur le jeu sans lire aucun fichier. » [M12] Diapositives non lues : **[NV]** pour les chiffres.

### 6.5 id Tech (id Software)

- idStudio (outil de création de mods) : l'assistant de construction permet de **ne compiler que ce qu'on veut tester**. Les lumières précalculées « peuvent prendre jusqu'à quelques jours » ; il est conseillé de les laisser pour la fin du projet. [M13]
- Les paquets d'assets v2 ajoutent une **base de contenu** qui suit contenu local et distant, des blocs de 5 Go pour les téléchargements, et réduisent le temps de démarrage d'idStudio de 20 %. [M13]
- SIGGRAPH 2025 (A. Sousa) : estimation pour l'éclairage global de id Tech 7 appliqué à de plus grands niveaux : **de 4 h à 10 h par niveau** de calcul préalable, pour quatre à dix fois plus grand : **de 16 h à 100 h**. Ce constat motive un nouvel éclairage dans DOOM The Dark Ages. Il rappelle que **le plus lent d'une cuisson n'est souvent pas la texture** mais la lumière et les données de monde précalculées. [M13]
- Rien n'a été trouvé de public sur le système de clés de cache d'id Tech : **[NV]**.

### 6.6 The Machinery (Our Machinery)

- Le modèle de données (« The Truth ») est **en mémoire** et fait foi. Les objets ont des propriétés typées. Les **tampons binaires** (textures, maillages, sons) sont **opaques** pour le modèle et ne se fusionnent pas. Toute modification se note `(objet, propriété, ancienne valeur, nouvelle valeur)`, ce qui donne annuler/rétablir et collaboration. [M14]
- L'import d'une scène est une **tâche asynchrone**. Elle donne une représentation intermédiaire (`dcc_asset`) avec « le minimum de traitement, juste assez pour la visualiser » ; des **graphes de création** font ensuite le travail fin. [M14]
- Les derniers billets du blog lus datent d'avril 2022. L'entreprise est un exemple de **conception**, pas un état de l'art maintenu : **[NV]** sur la suite.

**Lecture [I].** « Représentation intermédiaire persistante de l'import, minimale » est la réponse de The Machinery à la question Q-19 de `001-etude-reference.md`. Notre réponse : le graphe d'import est une **donnée dérivée du cache** (clé = empreinte de la source + version de l'importeur + réglages), pas un troisième état d'asset. DEC-295 (1) reste intacte.

---

## 7. Tableau de synthèse : la clé de cache de chacun

| Moteur | Ce qui entre dans la clé | Coupure par sortie | Version de la fonction |
|---|---|:---:|---|
| Far Cry 5 | nom, version et réglages du processeur, CRC du contenu | non relevé | explicite |
| Frostbite (BF3) | SHA-1 des entrées, réglages | non relevé | « manuelle » |
| Overwatch | arbre de dépendances complet, trié, haché | non relevé | non lu |
| Unity | identifiant + empreinte des entrées | annoncée (6.4) | version d'importeur |
| Godot | MD5 source + réglages | non | version d'importeur |
| Bevy | BLAKE3 octets + méta ; `full_hash` transitif | non | type du processeur |
| O3DE | dates + version du constructeur ; empreinte de produits ciblés | partielle (par produit) | version du constructeur |
| Unreal | empreinte des dépendances transitives, classes autorisées | non relevée [I] | déclarations de classes |

« Non relevé » veut dire : aucune source lue ne le dit. Ce n'est pas la preuve d'une absence.

---

## 8. Comment battre Unreal (cette partie)

| Technique | Ce qu'Unreal fait [source] | Gain visé | Pari ? |
|---|---|---|---|
| Cuisson à vide proportionnelle aux changements | 28 s, 68 s, 30 min (Lyra, City Sample, Fortnite) [M1] | un coût qui **ne grandit pas** avec le nombre de paquets | oui |
| Incrémental sûr **par construction**, donc permis pour la livraison | opt-in ; autorisation par classe ; « ne pas livrer en incrémental » [M1, M2] | aucune recuisson « par prudence » ; livraison incrémentale si le mode vérifié passe | oui : demande la partie 007 |
| Coupure précoce par contenu de sortie | non relevée [I] ; Unity l'annonce, Godot ne l'a pas [M4, M5] | un changement qui ne modifie pas la sortie ne se propage pas | non : déjà éprouvé (Salsa, Shake) |
| Aucune attente de l'éditeur | « Editor Defer Compression » existe pour les textures [M15] ; cuisson dans l'éditeur sur le thread de jeu [001] | travail en démon, résultat à la demande, placeholder en attendant | oui |
| Index en mémoire sans lecture de fichier | scan au démarrage sous macOS [001, flux 1] | démarrage sans parcours (Decima) | oui |
| Pourquoi recuit ? et vérifié ? | `-CookIncrementallyModifiedDiagnostics`, `-IncrementalValidate` [M2] | **parité** : à offrir dès le départ | non |

---

## 9. Sources

Lues le 2026-12-18, sauf mention.

- [M1] Epic Games, « Incremental Cooking in UE 5.7: A Dive Into the UE Cook Pipeline », Unreal Fest Chicago 2026 (M. Peters). Vidéo : https://www.youtube.com/watch?v=6L4Mz4FtMuY (2026-09-01, transcription automatique) ; page : https://dev.epicgames.com/community/learning/tutorials/9m8Xd/unreal-engine-incremental-cooking-in-ue-5-7-a-dive-into-the-ue-cook-pipeline-unreal-fest-chicago-2026 (2026-12-09).
- [M2] Forum d'Epic : « Best practices for incremental cook », 2026-10-05, https://forums.unrealengine.com/t/best-practices-for-incremental-cook/2850821 ; « Content being re-cooked every time… », 2025-10-27, https://forums.unrealengine.com/t/content-being-re-cooked-every-time-using-latest-modified-dependencies-incremental-cooking-what-is-best-practice-here/2704868
- [M3] GameBusiness.jp, compte rendu de la conférence GTMF 2025 d'Epic Games Japan, 2025-12-19. https://www.gamebusiness.jp/article/2025/12/19/25802.html
- [M4] Unity : « Narrowing Artifact Dependencies in Unity 6.4 », 2025-10-20, https://discussions.unity.com/t/narrowing-artifact-dependencies-in-unity-6-4/1690877 ; documentation de l'Accelerator, https://docs.unity.com/en-us/engine/7000.0/manual/assets-and-media/importing-caching-assets/accelerator-caching ; « Import assets out of process », https://docs.unity.com/en-us/engine/7000.0/manual/assets-and-media/import-assets/parallel-import ; préférences d'asset pipeline (6000.7), https://docs.unity.cn/6000.7/Documentation/Manual/preferences-asset-pipeline.html ; S. Schöner, « A non-exhaustive list of faults in Unity's Cache Server », 2025-02-26, https://blog.s-schoener.com/2025-02-26-unity-cache-server
- [M5] Godot : « Import process » (4.5), https://docs.godotengine.org/en/4.5/tutorials/assets_pipeline/import_process.html ; `EditorImportPlugin` (4.5), https://docs.godotengine.org/en/4.5/classes/class_editorimportplugin.html ; ticket #126521, 2026-12-15, https://github.com/godotengine/godot/issues/126521 ; proposition #1386, 2020-08-18, https://github.com/godotengine/godot-proposals/issues/1386 ; « UID changes coming to Godot 4.4 », 2025-01-15, https://godotengine.org/article/uid-changes-coming-to-godot-4-4
- [M6] Bevy : `bevy_asset/src/meta.rs` (branche principale), https://github.com/bevyengine/bevy/blob/main/crates/bevy_asset/src/meta.rs ; Bevy 0.18, 2026-01-13, https://bevy.org/news/bevy-0-18 ; livre, « Asset Processing », https://bevy.org/learn/book/assets/processing ; ticket de suivi #9714 (2023-09-07), https://github.com/bevyengine/bevy/issues/9714
- [M7] O3DE : « Asset Processor Faster Scanning Mode », https://docs.o3de.org/docs/user-guide/assets/asset-processor/faster-scanning ; « Asset Database », https://docs.o3de.org/docs/user-guide/assets/asset-processor/asset-database ; « Asset Dependencies and Identifiers », https://www.docs.o3de.org/docs/user-guide/assets/pipeline/asset-dependencies-and-identifiers/ ; « Asset Cache », https://docs.o3de.org/docs/user-guide/assets/pipeline/asset-cache (dates non lues ; licence d'O3DE non relue : **[NV]**).
- [M8] D. Clyde, « The Data Building Pipeline of Overwatch », GDC 2017-03-07 (une page lue). https://media.gdcvault.com/gdc2017/Presentations/Clyde_David_TheDataBuilding.pdf
- [M9] R. Quenin, « The Asset Build System of Far Cry 5 », GDC 2018-03-26, https://media.gdcvault.com/gdc2018/presentations/Quenin_Remi_The%20Asset%20Build%20System%20Of%20FarCry5.pdf ; entretien, 2017-12-06, https://www.gamedeveloper.com/production/gdc-speaker-q-a-building-the-data-pipeline-for-ubisoft-s-i-far-cry-5-i- ; « Fast Iteration for Far Cry 4 », GDC 2015, https://media.gdcvault.com/gdc2015/presentations/Quenin_Remi_Fast_Iteration_FarCry4.pdf
- [M10] S. Boberg, « Scaling the Pipeline » (Frostbite), diapositives relues sur un site tiers daté du 2014-07-17. https://www.slideserve.com/vashon/scaling-the-pipeline
- [M11] EA SEED, « Revolutionizing Texture Pipelines », GDC 2025-03-20. https://media.contentapi.ea.com/content/dam/ea/seed/presentations/seed-gdc2025-texturesets-revolutionizing-texture-pipelines.pdf
- [M12] D. Marcelis, « Scaling Tools for Millions of Assets for Horizon Forbidden West », GDC 2023 ; page de Guerrilla du 2023-05-02. https://www.guerrilla-games.com/read/scaling-tools-for-millions-of-assets-for-horizon-forbidden-west
- [M13] idStudio, « Workflow Best Practices » et « Asset Packs » (dates non lues), http://idstudio.idsoftware.com/getting-started/workflow-best-practices ; http://idstudio.idsoftware.com/asset-packs ; A. Sousa, « Fast as Hell », SIGGRAPH 2025-08-14, https://advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf
- [M14] Our Machinery, « The Story behind The Truth », 2018-11-07, https://ruby0x1.github.io/machinery_blog_archive/post/the-story-behind-the-truth-designing-a-data-model ; « The Machinery Asset Pipeline », 2019-05-29, https://ruby0x1.github.io/machinery_blog_archive/post/the-machinery-asset-pipeline ; index du blog, 2022-04-28, https://ruby0x1.github.io/machinery_blog_archive
- [M15] Epic, « Texture Asset Editor in Unreal Engine » (documentation 5.9), https://dev.epicgames.com/documentation/en-us/unreal-engine/texture-asset-editor-in-unreal-engine
