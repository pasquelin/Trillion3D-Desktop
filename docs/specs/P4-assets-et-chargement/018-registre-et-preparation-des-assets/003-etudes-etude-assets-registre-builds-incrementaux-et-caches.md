# Étude du registre et de la préparation des assets — partie 1/5 : builds incrémentaux, requêtes mémoïsées et caches
Index : [002-etudes-etude-assets-registre.md](002-etudes-etude-assets-registre.md)

Date de l'état de l'art : 2026-12-18. Marques : **[Bn]** source (liste en fin de partie) ; **[I]** inférence ; **[NV]** non vérifié. Aucun chiffre ne vient d'une mesure de notre moteur.

Cette partie ne répète pas `../017-chargement-des-assets-en-continu/003-etudes-etude-assets-streaming-comment-lire-ce-document.md` (§2.1 à §2.3). Elle ajoute ce que 017 ne dit pas : la théorie des builds, la coupure précoce, les requêtes mémoïsées, la matérialisation différée, le découpage par contenu, la restauration par clonage et le choix du stockage de l'index.

---

## 1. Ce que cette partie répond

- Comment refaire **seulement** ce qui a changé, et comment le prouver ?
- Comment faire qu'un « rien n'a changé » coûte un temps **indépendant** du nombre d'assets ?
- Quel cache local et quel cache d'équipe ?
- Quel stockage pour l'index des assets ?

Décisions déjà prises, non rediscutées ici : DEC-145 (identité du projet partageable), DEC-167 (zstd, LZ4, GDeflate ; cache d'équipe par petit protocole HTTP à nous), DEC-295 (deux états, source et version cuite), DEC-313 (état de l'art à chaque design), T-IO-4 et T-IO-5 (cuisson hermétique, deux niveaux de cache).

---

## 2. La théorie : trois choix indépendants

Un système de build fait trois choix. Il choisit un **planificateur** (dans quel ordre il appelle les tâches). Il choisit une **trace** (ce qu'il retient d'un build pour juger le suivant). Il décide s'il fait la **coupure précoce** (arrêter la propagation quand une tâche rend la même valeur qu'avant). [B1]

| Système | Planificateur | Trace | Coupure précoce | Dépendances dynamiques |
|---|---|---|:---:|:---:|
| Make | topologique | date (bit « sale ») | non | non |
| Ninja | topologique | date | non | non |
| Bazel | à reprise (« restarting ») | trace constructive | oui | oui |
| Buck | topologique | trace constructive profonde | non | non |
| Nix | suspensif | trace constructive profonde | non | oui |
| Shake | suspensif | trace de vérification | oui | oui |

Source : tableau 2 de [B1]. La table dit « Buck » (première version) ; Buck2 ajoute la coupure précoce (voir §3).

Définitions en mots simples [B1] :
- **Trace de vérification** : on garde les empreintes des entrées vues la dernière fois. Si elles n'ont pas bougé, on saute la tâche.
- **Trace constructive** : on garde **aussi la valeur produite**. On peut donc la partager avec d'autres machines (cache d'équipe).
- **Trace constructive profonde** : on ne regarde que les entrées terminales. Le test est rapide (« build superficiel »), mais **sans coupure précoce** : on ne voit pas qu'un intermédiaire n'a pas changé.
- **Planificateur suspensif** : une tâche demande ses dépendances au fil de son exécution. Le planificateur la suspend, construit la dépendance, puis la reprend. C'est le seul qui gère les dépendances découvertes en route avec un travail minimal.

Les auteurs écrivent que le système « le plus intéressant mais pas encore disponible » mêle **planificateur suspensif et traces constructives** : un build minimal, partageable, avec coupure précoce et dépendances dynamiques (« Cloud Shake »). [B1]

**Pour nous [I].** La cuisson d'un asset a des dépendances dynamiques : un glTF cite des textures qu'on ne connaît qu'en le lisant. Elle veut le partage entre machines. Elle veut la coupure précoce, car changer un commentaire dans un fichier source ne doit pas recuire les niveaux qui en dépendent. Le modèle « Cloud Shake » est donc celui qui convient à `t3dd_cook`. Aucun grand système de production ne le propose tel quel : c'est un pari d'architecture, à mesurer.

**Ce que fait Unreal, d'après `001-etude-reference.md` (flux 2) [I].** L'empreinte d'un paquet inclut celles de ses dépendances de build transitives. Un paquet est sauté seulement si **toutes** ces dépendances sont inchangées. La lecture ne montre aucune coupure sur la **valeur de sortie** : une dépendance modifiée mais qui rend la même sortie ne coupe pas. À vérifier au design (non lu dans le code ce jour).

---

## 3. Buck2 : ce qui est publié

Buck2 (Meta) est écrit en Rust. Ses auteurs listent six « astuces de performance » : abstraction, **un seul graphe de dépendances pour le parallélisme et l'incrémental**, exécution à distance avec arbres de Merkle précalculés et BLAKE3, fichiers virtuels (matérialisation différée), Rust sans ramasse-miettes, et « rien en O(dépôt) ». [B5]

Le moteur de calcul incrémental s'appelle **DICE**. Ses propriétés listées : calcul parallèle, partage automatique du travail, suivi des dépendances, gestion d'invalidation, **coupure précoce**, requêtes concurrentes. Conseil de ses auteurs : « conçois les valeurs pour qu'elles se comparent bien ; la coupure précoce est très puissante ». Autre règle : ne laisse jamais passer de donnée qui influence un calcul hors du graphe suivi (pas de champ mutable caché dans une clé). [B4]

**Matérialisation différée.** Avec l'exécution à distance, Buck2 ne télécharge pas les sorties tant qu'une action locale n'en a pas besoin. Chez Meta, cela rend les builds environ **2,5 fois plus rapides**, d'après la documentation de Buck2 (réseau interne très rapide ; machines non données). [B2] Piège documenté : le cache d'actions doit vivre plus longtemps que les sorties qu'il cite, sinon un build échoue ; les serveurs ouverts n'exposent pas cette durée de vie. [B2]

**État sur disque.** Buck2 garde ce qu'il a déjà posé sur disque dans une **base SQLite**, pour ne rien retélécharger après un redémarrage. Il sait ne pas écrire un fichier dont le contenu est déjà là. [B2]

**Pour nous [I].** Trois idées se reprennent : (1) un seul graphe de requêtes pour l'incrémental **et** le parallélisme ; (2) ne pas matérialiser une sortie que personne ne lit (l'éditeur lit directement dans le magasin ; la copie « livrable » n'existe qu'à l'export) ; (3) un état persistant qui évite tout rescannage. La partie « exécution à distance » ne convient pas à un moteur de jeu au départ : la cuisson d'un asset tient sur une machine et les sorties sont des gros fichiers. On garde la porte ouverte par un protocole compatible (§4).

---

## 4. Le protocole commun de cache distant (REAPI)

Bazel, Buck2, Pants et d'autres parlent le même protocole : l'**API d'exécution distante** (« Remote Execution API », REAPI). Il sépare une **carte d'actions** (empreinte de l'action → résultat) et un **stockage par contenu** (empreinte → octets). [B6, B7]

Ce qui est récent et utile pour nous [B6] :
- La liste des fonctions d'empreinte contient **BLAKE3** (valeur 9). Un serveur compatible peut donc stocker nos empreintes BLAKE3 sans adaptation.
- Depuis la version **2.12**, un client peut dire au serveur comment un gros fichier se découpe en morceaux. La version **2.13** remplace les appels d'origine (`SplitBlob`, `SpliceBlob`) par `GetChunkMapping` et `RegisterChunkMapping`.
- Les découpages nommés sont **FastCDC 2020** et **RepMaxCDC**. Le texte conseille un découpage **par contenu** et pas à taille fixe, pour réutiliser les morceaux entre deux versions proches d'un même fichier.
- Les morceaux et le fichier entier peuvent être expulsés du stockage à des moments différents.

**Serveurs, avec licence** (liste officielle du dépôt REAPI, relue ce jour) [B7] :

| Serveur | Licence | Exécution distante | Remarque |
|---|---|:---:|---|
| bazel-remote | Apache-2.0 | non (cache seul) | HTTP et gRPC ; éviction par ancienneté d'usage avec taille maximale [B8] |
| Buildbarn | Apache-2.0 | oui | plus mûr, plusieurs services [B9] |
| BuildBuddy | MIT (cœur) ; code « enterprise » sous licence propre | oui (enterprise) | exécution distante réservée à l'édition entreprise [B9] |
| NativeLink | FSL-1.1-Apache-2.0 | oui | **hors liste blanche** (voir 017) |
| Buildfarm, BuildGrid | Apache-2.0 | oui | |

Ce sont des **services** que l'équipe installe, pas des dépendances du moteur. Seule la licence d'une dépendance compte pour `deny.toml` (DEC-061). [I]

**Deux détails qui comptent [B8, B9].**
- La voie HTTP de bazel-remote nomme le contenu par **SHA-256**, pas BLAKE3. Un adaptateur ou la voie gRPC règle cela.
- bazel-remote vérifie par défaut qu'une entrée de la carte d'actions pointe vers des sorties **encore présentes** dans le stockage. Une carte qui promet un fichier expulsé est un faux « déjà cuit » : le piège de Buck2 vu plus haut.

**Pour nous [I].** Le petit protocole HTTP de DEC-167 reste le bon départ. Il doit reprendre **la forme** de REAPI (carte d'actions plus stockage par contenu, BLAKE3, vérification de complétude) pour qu'un serveur ouvert puisse le remplacer plus tard. L'éviction **par taille maximale et ancienneté** (bazel-remote) est un progrès sur « âge seul sans plafond de taille » relevé dans Unreal (`001-etude-reference.md`, section 6).

---

## 5. sccache : ce qu'il met dans la clé

sccache (Mozilla, Apache-2.0, version 0.21.0 du 2026-12-04) met en cache des compilations, en local et dans plusieurs magasins distants (disque, S3, GCS, Redis, WebDAV…), avec un cache **à plusieurs niveaux** et remplissage automatique du niveau le plus proche. [B10] Ce n'est pas un système d'assets. Ses notes de version montrent pourtant des pièges de clé qui valent pour nous :

- La clé contient le programme (le compilateur), ses arguments, les variables d'environnement utiles et le **contenu** des fichiers lus. [B10]
- **Chemins.** Une variable (`SCCACHE_BASEDIRS`) retire la racine du dépôt des chemins avant de calculer la clé, pour que deux copies du dépôt partagent le cache. Une version de 2026 corrige aussi une clé qui contenait le dossier de build de Cargo. [B10]
- **Dates.** Les en-têtes qui utilisent `__DATE__` ou `__TIMESTAMP__` sont maintenant comparés **par contenu** : un changement de même taille ne sert plus l'ancien objet. [B10]
- **Régions.** Dans l'intégration continue de Firefox, 22 % des échecs de cache d'une région étaient déjà dans le stockage de l'autre région ; un stockage de repli en lecture seule règle cela. [B10]

**Pour nous [I].** Une clé de cuisson ne contient **aucun chemin absolu**, aucune date de la machine, aucun nom d'utilisateur. Un test de CI le prouve en cuisant le même projet dans deux dossiers différents.

---

## 6. Nix : ce que l'on sait de la reproductibilité à grande échelle

Nix est un système de build par contenu. Il est célèbre pour sa reproductibilité. Les chiffres publiés disent autre chose.

- Une étude de 2026 (acceptée par *Empirical Software Engineering*) a reconstruit 1 321 000 paquets sur 29 instantanés de nixpkgs (2015–2024). La reproductibilité **à l'octet** passe de **35 %** (2015) à **93 %** (2024). Les auteurs concluent que « le gestionnaire fonctionnel seul ne garantit pas » l'identité à l'octet. Cause la plus fréquente : la gestion des **dates**. [B11]
- Le suivi communautaire de l'image minimale (2641 chemins) donne **96,59 %** de chemins identiques (2551 sur 2641), avec chaque build lancé deux fois, à des moments différents, sur du matériel et des noyaux différents. [B12]
- Les **dérivations adressées par contenu** de Nix servent à « éviter de reconstruire quand une modification ne change pas la sortie » : c'est la coupure précoce. La fonction reste **expérimentale**, et un jalon de stabilisation est toujours ouvert. [B13]

**Pour nous [I].** (1) Un bac à sable ne donne pas l'identité à l'octet : il faut un **mode de vérification** qui cuit deux fois et compare (partie 007). (2) La coupure précoce par contenu est un gain réel, mais même Nix n'a pas fini de la livrer : on la bâtit dès le départ sur nos propres formats, où l'on maîtrise la sortie.

---

## 7. Requêtes mémoïsées : Salsa et la validation en O(changements)

**Salsa** est la bibliothèque Rust de calcul incrémental née dans rust-analyzer. Une **requête** est une fonction pure `clé → valeur`. Ses résultats sont mémorisés. Quand une entrée change, Salsa détermine quelles valeurs recalculer. Licences Apache-2.0 et MIT ; version 0.29.0, étiquetée « expérimentale » par son auteur. [B14]

Trois mécanismes comptent pour nous [B14] :

1. **Coupure précoce.** Si une requête recalculée rend une valeur égale à l'ancienne, ses dépendantes ne sont pas rejouées.
2. **Numéro de révision global.** Un changement d'entrée ne fait que changer l'entrée et incrémenter le numéro. Tout le reste se fait **à la demande**.
3. **Durabilité.** Chaque entrée porte un niveau (bas : le fichier qu'on édite ; moyen : la configuration ; haut : des bibliothèques qui ne changent pas). Une requête qui ne lit que des entrées durables **n'a pas besoin d'être re-validée** après un changement peu durable. Le billet de rust-analyzer décrit le problème que cela a réglé : valider les requêtes de la bibliothèque standard coûtait environ 300 ms à chaque frappe, sans aucun recalcul (chiffre cité par un billet secondaire ; billet d'origine de 2023, matériel non donné). [B14]

**Pour nous [I].** L'édition d'un asset est le même problème : peu de fichiers changent souvent (un modèle, une texture), beaucoup ne changent presque jamais (cuiseurs, réglages du projet, assets importés d'une bibliothèque). Trois niveaux de durabilité (code des cuiseurs ; réglages ; sources) suppriment le parcours de tout le graphe quand seule une source change. Le « rien n'a changé » devient **un test de numéros de révision**, pas un parcours des paquets.

**Ce que dit Epic de son « cook à vide » (partie 004).** Le coût de l'évaluation des dépendances est mesuré en secondes à minutes quand le nombre de paquets va de milliers à millions, et elle est faite en série aujourd'hui. [M1] C'est ce que la durabilité évite par construction. [I]

**Pourquoi pas Salsa tel quel [I].** Il est étiqueté expérimental, son API change à chaque version, et il garde ses valeurs **en mémoire**. Une cuisson a besoin de sorties **persistantes** et partageables. Le bon usage : reprendre le **modèle** (révisions, durabilité, coupure par égalité) et l'écrire pour nos besoins, ou bâtir dessus un adaptateur de persistance. Le banc `prep-cuisson-vide` (partie 002, §6) tranche.

---

## 8. Builds « en avant » : détecter les dépendances par traçage

Un build **en avant** (« forward ») exécute des commandes dans l'ordre et **découvre** les dépendances en observant les fichiers lus et écrits. Rattle (Mitchell, Spall, Tobin-Hochstadt) est le plus avancé. Il détecte des **dangers** (« hazards ») : lire un fichier qui sera écrit plus tard, par exemple. Une preuve formelle (Agda, 2022) dit qu'un tel système produit le même résultat que l'exécution dans l'ordre, **ou signale une erreur**. [B15]

Limite documentée : Rattle ne modélise que des **fichiers**. Un changement d'état hors fichier (un dossier, un lien, un inode) peut manquer. Riker (USENIX ATC 2022) ajoute les dossiers, les liens et les métadonnées d'inode. [B15]

**Pour nous [I].** Le traçage dépend de la plateforme et il est fragile sur macOS (aucune source lue ce jour ne décrit un traceur simple et sans privilège sur macOS : **[NV]**). Les cuiseurs sont **notre** code, en Rust : on peut interdire l'accès ambiant au disque par construction (partie 007, §4) au lieu de l'observer. Le traçage reste utile comme **contrôle** en CI sur Linux (mode de vérification), pas comme mécanisme de base.

---

## 9. Découper par contenu : FastCDC

**FastCDC** découpe un fichier en morceaux dont les bordures dépendent du **contenu**. Insérer des octets au début ne change que les morceaux voisins. L'article de 2020 annonce 3 à 12 fois moins de temps que les autres découpages par contenu, pour un taux de déduplication proche ou meilleur (matériel non donné dans le résumé). [B16] La crate `fastcdc` (pure Rust, version 5.0.0) donne **les mêmes coupes pour la même entrée** ; licence **non lue** : **[NV]**. [B16]

Usage cité par des sources secondaires : un lanceur de jeu (League of Legends) a remplacé ses deltas binaires par un découpage FastCDC et déclare un gain d'un facteur dix sur la vitesse de mise à jour (billet de 2026 qui renvoie à un article de 2019 de l'éditeur ; **[NV]**, article d'origine non lu). [B16]

**Pour nous [I].** Deux usages possibles, séparables :
- **Cache d'équipe** : envoyer seulement les morceaux manquants d'une texture cuite de 100 Mo après une retouche. Gain réel seulement si la sortie cuite d'une retouche ressemble à l'ancienne ; ce n'est **pas garanti** après compression par blocs (un bloc compressé change tout son voisinage). À mesurer avant de payer la complexité.
- **Mises à jour du jeu livré** : ce sujet relève de la livraison (P7, `jeu-livre`), pas du registre. On le signale, on ne le tranche pas ici.

---

## 10. Restaurer sans copier : le clonage de fichiers

Quand le cache local contient la sortie voulue, la copier vers un dossier de travail coûte du temps et du disque. Les systèmes de fichiers modernes savent **cloner** un fichier : le nouveau fichier partage les blocs de l'ancien jusqu'à la première écriture.

| Système | Appel | Remarque |
|---|---|---|
| macOS, APFS | `clonefile` (10.13 et plus) | clone aussi un dossier entier en un appel [B17] |
| Linux, btrfs / XFS (reflink) | `FICLONE` | XFS avec `reflink=1` ; ext4 : copie normale [B17] |
| Windows, ReFS, Dev Drive | duplication d'extents | la crate prévient : implémentation « non testée et probablement boguée » [B17] |

La crate `reflink-copy` (version 0.1.34, licence MIT ou Apache-2.0) offre `reflink_or_copy` : clone si possible, copie sinon. [B17]

**Deux pièges publiés [B17].**
- Un clone reçoit un **nouvel inode**. Git rehache chaque fichier suivi une fois après un clone d'arbre. Notre index ne doit donc **jamais** se fonder sur l'inode seul.
- Source et destination doivent être sur le **même volume**.

**Pour nous [I].** Le magasin de contenu est un dossier **local au projet ou à la machine**, sur le même volume que le projet quand c'est possible. Une texture cuite est lue **en place** par le chargeur (c'est le but de la matérialisation différée) ; le clonage ne sert qu'à poser un fichier là où un outil externe en veut une copie (export, paquetage). Gain non mesuré : banc `prep-cache-partage`.

---

## 11. Vitesse du hachage

Le hachage décide du coût d'un contrôle « par contenu ». Mesures publiées le 2026-09-09 (Rust 1.95, une seule demande de 1 Mio, meilleur débit relevé par machine) : [B18]

| Machine | BLAKE3 (Go/s) | SHA-256 (Go/s) |
|---|---:|---:|
| Apple M4 Max (portable de développement) | 2,635 | 2,971 |
| AWS Graviton4 | 1,452 | 1,544 |
| AMD EPYC 9R45 | 10,93 | 2,233 |
| Intel Xeon 6975P-C | 7,624 | 1,905 |

L'auteur du banc écrit lui-même que c'est « une comparaison initiale, pas une étude contrôlée ». [B18]

**Lecture [I].** Sur les puces Apple et ARM, SHA-256 (instructions matérielles) **égale ou bat** BLAKE3 sur un seul cœur ; sur x86 récent, BLAKE3 est 3 à 5 fois plus rapide. Le moteur vise tous les matériels (DEC-148) : on ne choisit pas la fonction d'empreinte sur la machine de mesure. BLAKE3 reste le bon choix de départ (T-IO-4) pour trois raisons : sa vitesse sur x86, le parallélisme interne sur un gros fichier, et sa place dans REAPI. Le banc `prep-cuisson-cache` mesure les deux sur la machine de mesure et sur une machine x86, **avant** de figer.

Hors liste cryptographique, `xxh3` va plus vite que les deux (ordre de 10 à 30 Go/s sur gros blocs dans des billets de 2026, matériels variés, **[NV]** : sources secondaires) mais ne protège pas contre une collision voulue. Il convient à un test **local** « ce fichier a-t-il changé ? », jamais à une clé d'un cache **partagé**. [I]

---

## 12. Stocker l'index des assets

L'index persistant (T-EDI-10) doit tenir 10⁶ assets, rester lisible pendant une écriture, et s'ouvrir sans tout relire. Options relevées :

| Option | Licence | Lecture aléatoire (1 fil) | Lecture (32 fils) | Remarque |
|---|---|---:|---:|---|
| redb 4.4.0 (Rust pur) | Apache-2.0 ou MIT | 1,18 M clés/s | 20,3 M clés/s | fichier stable ; écritures individuelles : 1,11 K transactions/s [B19] |
| LMDB par `heed` | MIT + licence OpenLDAP du code LMDB | 1,59 M clés/s | 33,6 M clés/s | la licence OpenLDAP **n'est pas** sur la liste blanche de 017 (inférence) [B19] |
| RocksDB | Apache-2.0 | 0,42 M clés/s | 2,07 M clés/s | bien plus petit sur disque après compactage ; plus lourd à lier [B19] |
| fjall 3.1.13 (Rust pur, LSM) | Apache-2.0 | 0,36 M clés/s | 6,55 M clés/s | écritures groupées rapides [B19] |
| SQLite | domaine public | 0,37 M clés/s | 2,26 M clés/s | Buck2 l'emploie pour l'état de son matérialiseur [B2, B19] |

Matériel des chiffres de redb : Ryzen 9950X3D et SSD Samsung 9100 PRO, benchmark publié par son auteur (lecture, 2026-12). [B19]

**Lecture [I].**
- Pour 10⁶ entrées d'environ 100 octets, l'index tient en mémoire (de l'ordre de 100 Mo). La base sert alors à la **persistance** et à la reprise, pas aux requêtes chaudes.
- Le modèle « instantané immuable en mémoire + journal d'ajouts » (T-EDI-10) est plus simple qu'une base générale, et peut s'écrire sans dépendance. Le modèle « base B-arbre » donne des écritures atomiques gratuites.
- **Decima** (Guerrilla) a pris la voie « toutes les métadonnées en mémoire » : l'éditeur et le jeu marchent « sans lire de fichier » (partie 004). C'est le but visé.
- On ne choisit pas ici. Le banc existant `prep-editeur-index-assets` compare trois montages : instantané + journal ; redb ; SQLite.

---

## 13. Ce qui est à la mode et ne convient pas

- **Exécution distante complète (Bazel, Buck2, NativeLink)** : utile pour une monorepo de millions de fichiers de code. Pour des assets, le travail lourd (encodage de texture, maillage) tient sur une machine et les entrées sont de gros fichiers. Le cache partagé suffit au départ. NativeLink est hors licence. [I, B7]
- **Dérivations adressées par contenu de Nix** : expérimentales après des années. On prend l'idée, pas l'outil. [B13]
- **Traces constructives profondes (Buck, Nix)** : rapides à tester, mais sans coupure précoce. Mauvais choix pour des assets où un changement de métadonnée ne change pas la sortie. [B1]
- **Rattle et sa spéculation** : parallélise en devinant, puis rejoue sans parallélisme si le pari échoue (la chute de vitesse est reconnue par les auteurs). Pas adapté à un cuiseur à latence faible. [B15]
- **Matérialisation différée sans garde de durée de vie** : un cache qui cite des sorties expulsées casse un build. Il faut la vérification de complétude (§4). [B2, B9]

---

## 14. Comment battre Unreal (cette partie)

| Technique | Ce qu'Unreal fait (source) | Gain visé | Pari ? |
|---|---|---|---|
| Requêtes mémoïsées avec coupure précoce par contenu de sortie | empreinte avec dépendances transitives ; évaluation des dépendances en série, secondes à minutes sur des millions de paquets [M1, I] | cuisson à vide en **O(changements)**, pas en O(paquets) | oui : banc `prep-cuisson-vide` |
| Niveaux de durabilité (cuiseurs / réglages / sources) | pas d'équivalent relevé | un seul test de révision pour « rien n'a changé » | oui |
| Lecture directe dans le magasin (matérialisation différée) | copie des paquets cuits vers un dossier de sortie [001, flux 1 point 6] | pas de copie ; démarrage éditeur plus court | oui |
| Cache d'équipe : carte d'actions + contenu, BLAKE3, vérification de complétude | service Zen ; âge seul comme éviction [001, §6] | éviction par taille et ancienneté ; serveur remplaçable | non, éprouvé (bazel-remote) |
| Restauration par clonage | pas relevé | restauration en temps constant sur APFS, btrfs, XFS | oui, selon volume |
| Découpage par contenu des grosses sorties | pas relevé | envoi de deltas seulement | oui, peut ne rien rendre |

---

## 15. Sources

Lues le 2026-12-18, sauf mention.

- [B1] A. Mokhov, N. Mitchell, S. Peyton Jones, « Build systems à la carte: Theory and practice », *Journal of Functional Programming* 30, e11, 2020-04-21. https://www.cambridge.org/core/journals/journal-of-functional-programming/article/build-systems-a-la-carte-theory-and-practice/097CE52C750E69BD16B78C318754C7A4 (version ICFP 2018 : https://dl.acm.org/doi/10.1145/3236774)
- [B2] Buck2, « Deferred Materialization » (date non lue). https://buck2.build/docs/users/advanced/deferred_materialization/
- [B3] Buck2, « Architectural Model » (date non lue). https://buck2.build/docs/concepts/architecture/
- [B4] C. Hopman, « Modern DICE » (diapositives, date non lue). https://buck2.build/assets/Modern_DICE.pdf
- [B5] N. Mitchell, « Buck2 optimizations and BXL » (diapositives), 2023-10-23. https://ndmitchell.com/downloads/slides-buck2_optimizations_and_bxl-23_oct_2023.pdf
- [B6] Dépôt `bazelbuild/remote-apis`, fichier `remote_execution.proto` (branche principale, lu ce jour) : fonctions d'empreinte, découpage par contenu. https://github.com/bazelbuild/remote-apis/blob/main/build/bazel/remote/execution/v2/remote_execution.proto
- [B7] Dépôt `bazelbuild/remote-apis`, README, liste des serveurs et licences. https://github.com/bazelbuild/remote-apis
- [B8] Dépôt `buchgr/bazel-remote`, README (Apache-2.0). https://github.com/buchgr/bazel-remote
- [B9] Dépôt `firefly-engineering/turnkey`, « local-re-api-servers.md » (comparaison de serveurs ; bazel-remote 2.6.2) ; dépôt `buildbuddy-io/buildbuddy` (LICENSE MIT, dossier `enterprise/` à part). https://github.com/firefly-engineering/turnkey/blob/main/docs/research/local-re-api-servers.md ; https://github.com/buildbuddy-io/buildbuddy/blob/master/LICENSE
- [B10] sccache v0.21.0, notes de version, 2026-12-04 ; v0.20.0, 2026-11-23 ; page crates.io (Apache-2.0). https://github.com/mozilla/sccache/releases/tag/v0.21.0 ; https://crates.io/crates/sccache
- [B11] J. Malka, S. Zacchiroli, T. Zimmermann, « A Decade of Software Reproducibility in the Nix Package Ecosystem », HAL, 2026-05-22. https://luj.fr/assets/20260522T000000==public--decade-reproducibility-paper.pdf
- [B12] NixOS, suivi de reproductibilité de l'image minimale (date non lue). https://reproducible.nixos.org/nixos-iso-minimal-r13y/
- [B13] Manuel de Nix 2.21.5, « Experimental Features » (`ca-derivations`) ; jalon de stabilisation. https://releases.nixos.org/nix/nix-2.21.5/manual/contributing/experimental-features.html ; https://github.com/NixOS/nix/milestone/35
- [B14] Salsa (dépôt, crates.io 0.29.0, docs de `Durability`) ; M. Kladov, « Durable Incrementality », 2023-07-24. https://github.com/salsa-rs/salsa ; https://crates.io/crates/salsa ; https://rust-analyzer.github.io/blog/2023/07/24/durable-incrementality.html
- [B15] S. Spall, N. Mitchell, S. Tobin-Hochstadt, « Forward Build Systems, Formally », CPP 2022, 2022-01-11 ; dépôt Rattle ; Riker, USENIX ATC 2022. https://dl.acm.org/doi/10.1145/3497775.3503687 ; https://github.com/ndmitchell/rattle ; https://par.nsf.gov/servlets/purl/10428535
- [B16] Crate `fastcdc` 5.0.0 ; W. Xia et al., « The Design of Fast Content-Defined Chunking… », IEEE TPDS, 2020-09 ; billet secondaire sur la déduplication, 2026-02-16. https://crates.io/crates/fastcdc ; https://ieeexplore.ieee.org/document/9055082 ; https://rickwinfrey.com/writings/content-defined-chunking-part-3
- [B17] Crate `reflink-copy` 0.1.34 ; dépôt `clonetree` (matrice de systèmes de fichiers) ; crate `git-cow` (nouvel inode après clone). https://crates.io/crates/reflink-copy ; https://docs.rs/reflink-copy/latest/reflink_copy/fn.reflink.html ; https://github.com/cortesi/clonetree ; https://crates.io/crates/git-cow
- [B18] `a10y/hash-bench`, résultats du 2026-09-09. https://github.com/a10y/hash-bench
- [B19] Dépôt `cberner/redb` (README, benchmark, Ryzen 9950X3D) ; dépôt `meilisearch/heed` (licences) ; « Embedded key-value stores in 2026 », 2026-11-01. https://github.com/cberner/redb ; https://github.com/meilisearch/heed ; https://revisit.tech/blog/embedded-key-value-stores-in-2026-revisit-rocksdb-lmdb-and-pebble-before-you-build-another-storage-layer
- [M1] Voir la partie 004 (talk d'Epic, Unreal Fest Chicago 2026).
