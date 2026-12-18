# Étude du registre et de la préparation des assets — partie 4/5 : surveillance des fichiers, balayage de rattrapage, rechargement à chaud
Index : [002-etudes-etude-assets-registre.md](002-etudes-etude-assets-registre.md)

Date de l'état de l'art : 2026-12-18. Marques : **[Wn]** source (liste en fin de partie) ; **[I]** inférence ; **[NV]** non vérifié. Aucun chiffre ne vient d'une mesure de notre moteur.

Cette partie ne répète pas le **flux 8** de `001-etude-reference.md` (ce que garantit FSEvents d'après Apple, Watchman et `notify`). Elle ajoute : Linux et Windows, les démons de surveillance qui marchent (Git), le coût du balayage, la règle « racy » qui touche DEC-295 (3), l'appariement des renommages, les dossiers protégés, et la part « producteur » du rechargement à chaud. Le côté « consommateur » (échange à la frontière d'image) est en 017 (T-IO-11).

**Décisions déjà prises, non rediscutées** (DEC-295) : (2) l'avertissement du système plus un passage régulier et borné qui rattrape les pertes ; (3) une source est inchangée si sa date et sa taille sont inchangées, empreinte complète seulement en cas de doute ; (4) un fichier en cours d'écriture est attendu jusqu'à ce que taille et date ne bougent plus, avec un délai réglable.

---

## 1. Ce que cette partie répond

- Que fournit chaque système d'exploitation, et que perd-il ?
- Combien coûte un balayage de rattrapage, et comment le baisser ?
- Que veut dire « cas de doute » dans DEC-295 (3) ?
- Comment éviter de hacher un fichier qu'on a simplement **déplacé** ?
- Que faire d'un dossier protégé (macOS) ou en réseau ?

---

## 2. Linux et Windows : ce que chaque interface perd

### 2.1 Linux

- **inotify** : un « watch » par **dossier** (pas de récursion). Le nombre est limité par utilisateur. La valeur par défaut varie : 524 288 sur un serveur lu par Baeldung (2022) ; 753 024 sur le serveur d'un billet de 2026 ; 8 192 sur une page de référence du noyau. Elle dépend du noyau et de la distribution : **[NV]** pour notre cible. Un très gros dépôt a 33 000 dossiers (Chromium, selon un billet de 2026). Un dépassement est une erreur ; une file pleine envoie `IN_Q_OVERFLOW`, qui dit « des évènements sont perdus » sans dire lesquels. [W1]
- **fanotify** : peut marquer **tout un système de fichiers** d'un coup, et rapporte création, suppression, déplacement (avec `FAN_RENAME` depuis Linux 5.17) et le nom de l'entrée. Mais **marquer un montage ou un système de fichiers exige `CAP_SYS_ADMIN`**. Sans ce privilège (possible depuis le noyau 5.13), on ne marque que des inodes, sans identifiant de processus : on retombe sur un watch par dossier. [W2]
- **Pour un éditeur lancé par une personne [I]** : inotify, avec lecture de la limite au démarrage. Au-delà de la limite, les dossiers restants passent en **balayage périodique**, et l'éditeur le **dit**. La limite se lit, jamais ne se suppose.

### 2.2 Windows

- **`ReadDirectoryChangesW`** : un tampon fixe par poignée de dossier. S'il déborde, l'appel réussit mais « tout le contenu du tampon est jeté » et **rend zéro octet**, ou rend l'erreur `ERROR_NOTIFY_ENUM_DIR`. La documentation dit : « il faut calculer les changements en énumérant le dossier ou le sous-arbre ». Le tampon n'est pas un anneau : il ne dégrade pas en douceur. Sur un partage réseau, un tampon de plus de 64 Kio échoue. [W3]
- Autre limite : un changement qui ne touche pas l'entrée de dossier (écriture dans une projection mémoire, modification par un lien dur dans un autre dossier) **n'est pas signalé**. [W3]
- **Journal NTFS (USN)** : journal **persistant** de tous les changements du volume. Il permet de rattraper ce qui s'est passé pendant l'absence, sans parcours. Mais le lire exige des **droits d'administrateur** ; il garde un identifiant de journal (à vérifier à chaque lecture) ; les anciens enregistrements sont supprimés pour gagner de la place. [W3]
- **Pour un éditeur sans privilège [I]** : `ReadDirectoryChangesW` avec un grand tampon, un débordement traité comme « relire le sous-arbre », et le journal USN en **option** (outil d'administrateur ou service), jamais comme source de vérité.

### 2.3 Résumé

| Système | Interface sans privilège | Perte possible | Rattrapage après absence |
|---|---|---|---|
| macOS | FSEvents (flux par dossier racine) | regroupement, « relire le sous-arbre », perte noyau ou client (001, flux 8) | historique par identifiant d'évènement : **consultatif** (001) ; sinon balayage |
| Linux | inotify (un watch par dossier) | `IN_Q_OVERFLOW`, limite de watches | balayage |
| Windows | `ReadDirectoryChangesW` | tampon jeté, `ERROR_NOTIFY_ENUM_DIR` | journal USN (administrateur) ou balayage |

**Conclusion commune [I].** Aucun système sans privilège ne fournit un journal rejouable. Le **balayage borné** est donc partout la **source de vérité** de dernier recours, et les évènements ne sont que des **indices** pour le lancer plus tôt. C'est exactement DEC-295 (2). Ce qui reste à décider se joue sur son **coût**.

---

## 3. Un démon de surveillance qui marche : le cas de Git

Git a livré en 2022 un démon intégré (`fsmonitor--daemon`) sur **macOS et Windows**. Il surveille un dépôt avec FSEvents ou `ReadDirectoryChangesW` et répond à `git status` par une liste des chemins changés, sans balayer le disque. Une version Linux (inotify) est annoncée dans Git 2.55 par un billet secondaire de 2026 : **[NV]**. [W4]

**Chiffres publiés par GitHub (2022-06-29)** : énumération des fichiers non suivis, matériel non nommé dans l'extrait lu [W4] :

| Arbre | Fichiers | Sans cache | Avec cache des fichiers non suivis | Cache + démon |
|---|---:|---:|---:|---:|
| Chromium | 393 000 | 5,1 s | 2,3 s | **0,83 s** |
| Synthétique | 1 million | 10,5 s | 6,3 s | **0,59 s** |
| Synthétique | 2 millions | 11,2 s | 6,6 s | **0,75 s** |

Le temps total de `git status` sur Chromium passe de **17,6 s à 0,83 s** selon un billet de 2026 qui reprend ces chiffres (secondaire). [W4]

**Trois enseignements [I].**
1. Le démon rend le coût **presque indépendant de la taille de l'arbre** (0,59 s pour 1 M de fichiers, 0,75 s pour 2 M). C'est le comportement visé pour la cuisson à vide (partie 004, §1.4).
2. **Le premier appel après le démarrage du démon coûte autant qu'avant** (17,9 s puis 19,8 s, puis 1,06 s au suivant). Le démon est donc un **service qui doit rester vivant** (une des raisons de la question « démon séparé » de la partie 002).
3. **Sur un petit arbre, le démon ne gagne rien.** Un banc de 2026-10-08 trouve : 4 100 fichiers, `status` à vide **23,7 ms sans démon contre 28,9 ms avec** ; 20 004 fichiers, **61,5 ms contre 45,3 ms**. Les auteurs disent que « ces deux tailles n'établissent pas un seuil universel ». [W4] Le registre doit donc **adapter** : balayage direct sous un seuil, démon au-dessus.

Git donne aussi une règle utile : **ne pas écrire dans l'arbre surveillé**. Les sorties de build dans l'arbre changent les dates de dossiers et invalident les caches (billet de 2026). [W4] Pour nous : la sortie de la cuisson va **hors** de l'arbre des sources.

Watchman (Meta) a un avertissement : sous macOS, **aucun moyen fiable de synchroniser une requête** avec les évènements déjà émis. Même avec une purge du flux, des évènements d'un gros `git checkout` sont arrivés **après** le fichier-jeton. Leur solution : une **période d'accalmie** (« settle »). Ils refusent aussi de surveiller les volumes réseau (`illegal_fstypes`). [W5] (Voir aussi 001, flux 8.)

---

## 4. Le balayage de rattrapage : combien ça coûte

Le balayage au démarrage lit l'état de tous les fichiers pour le comparer à l'index. L'appel naïf est `readdir` puis `stat` par fichier. Sous macOS, `getattrlistbulk` rend **plusieurs centaines d'entrées avec leurs attributs en un seul appel** (nom, type, taille, date, inode, volume).

Mesures publiées (matériel nommé) :

| Source | Machine | Arbre | `readdir` + stat par fichier | `getattrlistbulk` |
|---|---|---|---|---|
| bootandy/dust#649 (2026-11-09) [W6] | Apple M4 Max, APFS, cache chaud | 98 466 entrées | 1 fil : 0,49 s ; 14 fils : 0,19 s | 1 fil : **0,27 s** ; 14 fils : **0,10 s** |
| szt (2026-10-20) [W6] | Mac Studio M2 Ultra | 667 000 fichiers, 112 000 dossiers | `du` : 17,2 s ; `dust` : 8,1 s | **2,4 s** (8 fils ; au-delà, **plus lent**) |
| rbox-core (2026-07-12) [W6] | MacBook Pro arm64 | 118 384 fichiers, 23 924 dossiers | 5 484 ms | **3 206 ms** (−42 %) |

Autres constats [W6] :
- Le **gain est surtout en CPU** (−38 % sur 98 466 entrées, −41 % sur un arbre synthétique de 107 045). Sur un volume en réseau, il est plus grand : un balayage de 41 000 fichiers sur un partage SMB passe de 34,2 s à 13,3 s (2,6 fois) dans un autre outil.
- **Pas plus de huit fils.** Sur le M2 Ultra, le temps remonte à partir de huit fils : à 24 fils, 200 s de CPU noyau pour 10,6 s de temps réel. Un autre outil limite aussi à 8 fils (« le noyau cesse de passer à l'échelle »). [W6]
- **Cas limite** : un seul dossier de 1 million de fichiers : l'appel groupé à un fil est **plus lent** qu'un `stat` parallèle (1,7 fois), mais avec 6,3 fois moins de CPU. [W6]
- Un appel groupé peut échouer pour un dossier lisible mais non parcourable (`EACCES`) ou sur un système de fichiers qui ne le gère pas (`ENOTSUP`) : il faut un **repli** vers `readdir` + `stat`. [W6]
- Sur Windows, `FindFirstFileW` rend déjà les attributs ; sur Linux, `getdents64` + `statx`. Un banc de crates Rust de parcours (`dirwalk`, 2026-03) mesure, sur Apple M1, 100 000 fichiers : 154 ms en parallèle contre 310 ms pour `walkdir` ; licence de la crate non lue : **[NV]**. [W6]

**Lecture [I].** Un balayage de rattrapage de 10⁵ fichiers coûte de l'ordre de **0,1 à 0,3 s** sur Apple Silicon **si** on lit des attributs groupés et qu'on ne hache rien. Un million de fichiers : plusieurs secondes. Il tient donc dans un **travail de fond** sans gêner la personne ; il ne tient pas dans un démarrage bloquant (D13, EX-5). La combinaison **démon en cours + index persistant** évite ce balayage dans le cas courant ; il ne reste que pour le premier lancement ou après une absence longue.

**Ce que fait Unreal sous macOS** : il reparcourt tout l'arbre à chaque lancement (`001`, flux 1 point 1 : le cache de découverte n'est lu que sous Windows). L'écart est ici net, sous réserve de mesure.

---

## 5. La règle « racy » : ce que veut dire « cas de doute » (DEC-295 (3))

### 5.1 Le problème

Reconnaître une source inchangée par sa **date et sa taille** a un défaut connu et ancien. Si le fichier change **sans que sa date change** et **sans que sa taille change**, on le croit inchangé. Cela arrive quand deux écritures tombent dans la même **résolution de date** (une seconde sur certains systèmes) ou quand un outil conserve la date.

La documentation de Git le décrit sous le nom de **« racy git »** : le fichier `foo` est enregistré, puis modifié sur place sans changer de taille, assez vite pour que `st_mtime` ne bouge pas ; l'index conclut à tort « inchangé ». [W7]

### 5.2 La réponse de Git

1. Une entrée dont la date n'est **pas strictement plus ancienne** que la date du fichier d'index lui-même est « **racily clean** » : Git **compare le contenu**, pas seulement la date. [W7]
2. Quand il écrit un index qui contient de telles entrées, il met leur taille à **zéro**, pour que le test suivant échoue et force une relecture. [W7]
3. Une option `core.checkStat=minimal` ignore l'inode et les fractions de seconde (utile quand plusieurs implémentations partagent un dépôt). [W7]

### 5.3 Pourquoi ce n'est pas qu'un problème d'historien

Deux anomalies de **novembre 2026** montrent que le défaut revient dans des projets neufs :
- Un client Git d'un produit d'infrastructure (issue du 2026-11-13) perdait une édition de **même taille** faite dans la **même seconde** que l'ajout : « le commit suivant garde l'ancien contenu ». Cause : comparaison de dates **à la seconde** sans la règle racy. [W7]
- Un client de synchronisation (issue du 2026-11-26) **ne synchronise jamais** une édition de même taille dans la même seconde, car la vérification racy a été mise en commentaire. [W7]

Git précise aussi (2026-07-31) que les dates à la nanoseconde sont **déconseillées** par défaut, car la précision en mémoire peut dépasser celle du disque : une entrée évincée du cache d'inodes revient avec une autre date ; sur CEPH, CIFS, NTFS et UDF c'est cassé. [W7]

Un courriel de développeur de Git (2015) propose un protocole plus sûr : **relever l'heure du système de fichiers avant de lire**, lire, puis relever la date du fichier ; si la date lue est **≥ l'heure de début**, le résultat est suspect. [W7]

### 5.4 Ce que cela change pour DEC-295 (3) [I]

DEC-295 (3) dit « empreinte complète seulement en cas de doute ». Il ne dit pas ce qu'est un doute. Proposition, par ordre de coût :

| Cas | Test | Action |
|---|---|---|
| Date ou taille différente de l'index | comparaison simple | changé : réimport |
| Date et taille égales, mais date **≥ instant du relevé précédent** (moins une marge de résolution) | règle de Git | **empreinte complète** |
| Date et taille égales, mais **ctime** ou **identifiant de fichier** différent | métadonnées de l'inode | empreinte complète |
| Date dans le futur | horloge fausse | empreinte complète |
| Tout égal, date nettement plus ancienne que le relevé | — | inchangé, **aucune lecture** |

Cette règle garde le gain de DEC-295 (3) (aucune lecture du contenu pour la masse des fichiers) et supprime la fenêtre « même seconde, même taille ». Le surcoût : seuls les fichiers modifiés **juste avant** le dernier relevé sont hachés. [I]

**Piège des clones** : un fichier cloné par `clonefile` ou `reflink` a un **nouvel inode** (partie 003 §10). L'identifiant de fichier ne peut donc servir que de **signal de doute**, jamais de preuve d'identité. [I]

**Matériel et date des relevés** : le test d'égalité de dates suppose la même résolution des deux côtés. Un volume réseau a une résolution et un décalage d'horloge différents (CL-34 de 001). Sur un volume non local, on **hache** (ou on compare par contenu partiel + taille) plutôt que de se fier à la date. [I]

---

## 6. Un fichier en cours d'écriture (DEC-295 (4))

DEC-295 (4) retient « attendre jusqu'à ce que taille et date ne bougent plus, délai réglable ». Cette règle laisse une fenêtre : un outil qui écrit **en deux temps espacés** (annulation, écriture réseau lente) passe le test. D'après les sources lues :

- Les éditeurs de texte n'écrivent pas tous pareil : certains **tronquent** et réécrivent sur place, d'autres **créent un fichier neuf** et remplacent l'ancien. D'où la règle de `notify` : regarder le **dossier parent**, pas le fichier. (001, flux 8.)
- Watchman et Git recommandent une période d'accalmie ; aucun ne prétend **prouver** la fin d'écriture. [W5, W7]

**Contrôle après lecture [I].** Un travail d'import relève la date et la taille **avant** de lire, puis **après**. Si elles diffèrent, ou si la date est dans la fenêtre racy (§5), il **jette** son résultat et remet le fichier en file. C'est le protocole du courriel de 2015 de Git, appliqué à l'import. Il coûte deux appels `stat` par import et **n'attend personne** : le fichier part en traitement dès que la règle de DEC-295 (4) est satisfaite ; si le contrôle échoue, le résultat est refait en arrière-plan.

Un cas de plus sous **Windows** : l'ouverture avec accès exclusif échoue tant qu'un autre programme garde le fichier ouvert en écriture. Cette règle de partage est propre à Windows ; je n'ai pas relu sa documentation ce jour : **[NV]**.

---

## 7. Apparier un renommage sans relire le fichier

Sous macOS et Windows, le système émet « ancien chemin supprimé » et « nouveau chemin ajouté » **sans lien** (001, flux 5 et 8). Unreal hache le fichier nouveau pour retrouver un déplacement (CL-21).

Ce qui existe :
- **macOS** : FSEvents sait joindre à chaque évènement un **identifiant de fichier** (clé `kFSEventStreamEventExtendedFileIDKey`, drapeau `UseExtendedData`, macOS 10.13 et plus). [W8]
- **Windows** : identifiant de fichier de NTFS. **Linux** : inotify donne un « cookie » qui lie les deux moitiés d'un renommage. [W8]
- La crate Rust **`notify-debouncer-full`** recolle les moitiés d'un renommage en un seul évènement, en suivant les identifiants de fichiers sous macOS et Windows (cache `FileIdMap`). Elle fait aussi : un seul `Remove` pour un dossier supprimé, pas de `Modify` après un `Create`, fusion des renommages en chaîne. [W8]
- La crate `file-id` (version 0.2.3) lit ces identifiants ; licences de `notify-debouncer-full` et `file-id` **non lues** : **[NV]**. [W8]

**Pour nous [I].** Le moteur prend les identifiants de fichiers pour **apparier** les renommages sans hacher. Un renommage change le **chemin** de l'asset dans l'index, pas son identité (DEC-145, T-IO-3). **Garde-fou** : l'appariement n'est qu'un **indice** ; en cas de doute (identifiant absent ou réutilisé), on retombe sur l'empreinte (§5). Un identifiant peut être réutilisé après suppression.

**Écritures du moteur lui-même.** FSEvents sait marquer ou ignorer les évènements causés par le **processus lui-même** (`MarkSelf`, `IgnoreSelf`). [W8] Mais la meilleure règle est de **ne rien écrire** dans l'arbre surveillé (§3).

---

## 8. Dossiers protégés et volumes réseau

### 8.1 Dossiers protégés sous macOS

Depuis macOS 10.15, le système exige le **consentement** de la personne avant qu'une application **lise** Documents, Téléchargements, Bureau, iCloud Drive, **les volumes réseau et les volumes amovibles**. Pour « tout le disque », la personne doit accorder l'**accès complet** dans les réglages ; une application ne peut pas se l'attribuer. Depuis macOS 27.3, la personne peut choisir des **dossiers protégés précis** au lieu de tout le disque. [W9]

Précision d'un billet de 2026 (The Eclectic Light Company) : le contrôle porte sur **lire** le **contenu** d'un dossier protégé (lister, ouvrir en lecture). **Écrire** dans ces dossiers n'est limité que par les permissions normales. [W9]

**Ce qui manque encore** : aucune source lue ne dit si **FSEvents livre des évènements** pour un dossier protégé que le programme n'a pas le droit de lire. La documentation d'Apple dit que les évènements sont livrés si la personne peut atteindre le dossier **par les permissions de fichiers**. Elle ne parle pas du consentement. **[NV]** : se constate par un essai sur une machine propre. (Même `[à vérifier]` que dans 001.)

**Ce qu'on peut affirmer [I].** Un **balayage** (§4) d'un dossier protégé sans consentement **échoue** (`EPERM` ou invite de consentement). Le moteur doit donc **traiter l'échec comme un état visible** (« dossier non autorisé »), jamais comme un dossier vide. C'est le piège du « rien n'a changé » faux.

### 8.2 Volumes en réseau

- `notify` : « les systèmes de fichiers en réseau comme NFS peuvent n'émettre aucun évènement » ; le repli est un **balayage par sondage** (`PollWatcher`, 30 s par défaut). [W10]
- Watchman interdit par défaut de surveiller `nfs`, `cifs`, `smb`. [W5]
- Des produits tiers constatent que FSEvents **ne voit pas** les changements faits par une autre machine sur un partage SMB ou NFS, ou les voit en retard. [W10] Une réponse de forum de 2015 dit que `fswatch` marche sur un partage Samba ; c'est un témoignage seul : **[NV]**.
- Le comportement exact d'un partage SMB **monté par macOS** n'est donc pas établi par une source écrite fiable : **[NV]**, à constater par un essai.

**Pour nous [I].** Un volume non local est surveillé par **balayage borné**, avec comparaison par **taille + empreinte partielle** plutôt que par date (§5.4). Le moteur détecte le type de système de fichiers au démarrage (`statfs`) et le dit.

---

## 9. Rechargement à chaud : la part producteur

La partie « consommateur » (poignées, échange à la frontière d'image) est en 017 §2.11 et T-IO-11. Ce que 018 ajoute :

- **Qui déclenche quoi.** O3DE envoie la notification de rechargement **après** qu'un produit a été écrit ; Unity rafraîchit au retour du focus de la fenêtre (ailleurs que sous Windows) ; Bevy reçoit des évènements `AssetEvent::Modified` quand la surveillance est active ; Godot réimporte au retour du focus. [M5, M6, M7, W11]
- **Le piège** : un changement de source déclenche aussi le réimport de **dépendances inchangées** (Godot, ticket de 2026-12). [M5] Sans coupure précoce, le rechargement à chaud recharge trop. **Règle [I]** : l'évènement « asset rechargé » n'est émis **que** si l'empreinte de **sortie** a changé.
- **O3DE** : un travail peut dépendre d'un **produit précis** d'un autre travail ; un changement ailleurs ne le relance pas. [M7]
- **Données en construction pendant l'édition.** EA SEED (GDC 2025) note qu'il faut que les données soient « toujours dans un état exécutable, même non construites », qu'il faut construire **en asynchrone** pendant que la personne édite, puis **échanger à chaud** le résultat. Unreal ne donne qu'un « cadre lâche » pour cela. [M11]

**Pour nous [I].** L'éditeur demande un asset dérivé ; si rien n'est prêt, il reçoit un **substitut** (niveau d'aperçu, maillage simplifié, texture de remplacement) **et** une promesse de remplacement ; le résultat final arrive par l'évènement, filtré par la coupure précoce. La personne n'attend jamais, et ne voit jamais deux fois un résultat identique.

---

## 10. Ce qui est à la mode et ne convient pas

- **Journal NTFS comme source de vérité** : exige l'administrateur. Option seulement. [W3]
- **fanotify sur tout le système de fichiers** : exige `CAP_SYS_ADMIN`. [W2]
- **Historique FSEvents comme source de vérité** : Apple le dit consultatif (001). Accélérateur seulement.
- **Surveiller un dossier réseau par évènements** : rien d'établi. Sondage. [W10]
- **Démon systématique** : à 4 100 fichiers il perd (28,9 ms contre 23,7 ms). Seuil à mesurer. [W4]
- **Dates à la nanoseconde** : Git les déconseille par défaut. [W7]

---

## 11. Comment battre Unreal (cette partie)

| Technique | Ce qu'Unreal fait [source] | Gain visé | Pari ? |
|---|---|---|---|
| Aucun parcours au démarrage quand un démon et un index persistant existent | reparcours complet à chaque lancement sous macOS [001] | démarrage indépendant de la taille du projet | oui : `prep-balayage-demarrage` |
| Balayage groupé (`getattrlistbulk`) quand il faut balayer | `readdir` + date par fichier [001, I] | −38 à −42 % de CPU, ×2 en temps selon bancs tiers | non, mesuré par des tiers |
| Règle racy pour « cas de doute » | date de cache seule ; un fichier restauré ou copié est mal jugé (CL-3) [001] | plus de faux « inchangé » | non, éprouvé (Git) |
| Contrôle après lecture | aucun test de verrou ni de taille stable (CL-22) [001] | un import jamais pris à moitié ; sans attente | non |
| Appariement des renommages par identifiant de fichier | suppression + ajout, hachage du nouveau (CL-21) [001] | un déplacement ne coûte aucune lecture | non |
| Pertes et « relire » traités | écartés par le premier filtre (AST-F15) [001] | jamais de perte silencieuse | non |
| Dossier protégé ou réseau : état visible | non relevé | pas de faux « à jour » | non |

---

## 12. Sources

Lues le 2026-12-18, sauf mention.

- [W1] Baeldung, « inotify and Solving the “upper limit on inotify watches reached!” Error », 2022-01-17, https://www.baeldung.com/linux/inotify-upper-limit-reached ; « inotify and fanotify », https://kernel-internals.org/vfs/inotify ; M. Erbay, « fanotify », 2026-09-06, https://mustafaerbay.com.tr/en/blog/technology/fanotify-dosya-erisimini-izlemek-ve-durdurmak
- [W2] `fanotify_init(2)` et `fanotify_mark(2)`, man7.org, https://man7.org/linux/man-pages/man2/fanotify_init.2.html ; https://man7.org/linux/man-pages/man2/fanotify_mark.2.html ; définitions publiques de fanotify dans le dépôt du noyau Linux (branche principale, lues ce jour)
- [W3] Microsoft Learn : `ReadDirectoryChangesW`, https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw ; « Change Journals », https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals ; « Using the Change Journal Identifier », https://learn.microsoft.com/en-us/windows/win32/fileio/using-the-change-journal-identifier ; R. Chen, « ReadDirectoryChangesW reads directory changes, but what if the directory doesn't change? », 2011-08-12, https://devblogs.microsoft.com/oldnewthing/20110812-00 ; Trail of Bits, 2020-03-16, https://blog.trailofbits.com/2020/03/16/real-time-file-monitoring-on-windows-with-osquery/ ; D. Cosenza, 2026-10-03, https://danielcosenza.com/posts/win-directory-change-notifications
- [W4] GitHub Blog, « Improve Git monorepo performance with a file system monitor », 2022-06-29, https://github.blog/engineering/improve-git-monorepo-performance-with-a-file-system-monitor ; documentation `git-fsmonitor--daemon` (2026-06-29), https://git-scm.com/docs/git-fsmonitor--daemon ; banc `riftri`, 2026-10-08, https://github.com/assistant-ui/riftri/blob/main/docs/benchmarks/fsmonitor-2026-10-08.md ; billet secondaire 2026-11-03, https://blog.authon.dev/git-slow-large-repo-openai-6-settings
- [W5] Watchman (Meta), « sync.md » et « Configuration Files ». https://github.com/meta/watchman/blob/main/watchman/docs/sync.md ; http://facebook.github.io/watchman/docs/config
- [W6] bootandy/dust#649, 2026-11-09, https://github.com/bootandy/dust/issues/649 ; U. Tommi, « Why Disk Usage Tools Are Slow on macOS », 2026-10-20, https://urtti.com/szt/why-its-fast ; `rbox-core`, conception 107 (2026-07-12), https://github.com/BrianVia/rbox-core/blob/main/docs/design/107-darwin-bulk-scan.md ; `fsearch`, 2026-10-08, https://ai.satyajit.si/articles/fsearch ; `dirwalk`, https://codeberg.org/madk/dirwalk ; doublecmd#3266 (2026-12-06), https://github.com/doublecmd/doublecmd/pull/3266
- [W7] Git, « racy-git », https://git-scm.com/docs/racy-git ; Git Rev News n° 137, 2026-07-31, https://git.github.io/rev_news/2026/07/31/edition-137 ; cloudflare/computer#325, 2026-11-13, https://github.com/cloudflare/computer/issues/325 ; haiwen/seafile#3126, 2026-11-26, https://github.com/haiwen/seafile/issues/3126 ; K. Blees, courriel à la liste Git, 2015-09-25, https://public-inbox.org/git/5605D88A.20104@gmail.com/ ; documentation de `core.checkStat`, https://github.com/git/git/blob/master/Documentation/config/core.adoc
- [W8] Apple, `kFSEventStreamEventExtendedFileIDKey`, https://developer.apple.com/documentation/coreservices/kfseventstreameventextendedfileidkey ; liaison .NET des drapeaux de création de flux, https://github.com/dotnet/macios/blob/main/src/CoreServices/FSEvents.cs ; `notify-debouncer-full`, https://docs.rs/notify-debouncer-full/latest/notify_debouncer_full ; https://github.com/notify-rs/notify/blob/main/notify-debouncer-full/src/lib.rs ; guide Apple « Using the File System Events API », 2012-12-13, https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html
- [W9] Apple Support, « Controlling app access to files in macOS », https://support.apple.com/guide/security/controlling-app-access-to-files-secddd1d86a6/web ; « If an app asks for Full Disk Access… », 2026-11-16, https://support.apple.com/en-us/149699 ; The Eclectic Light Company, 2026-04-07 et 2026-04-20, https://eclecticlight.co/2026/04/07/privacy-protected-folders ; https://eclecticlight.co/2026/04/20/privacy-how-locations-are-protected ; guide Apple « File System Event Security », 2012-12-13, https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/FileSystemEventSecurity/FileSystemEventSecurity.html
- [W10] `notify` (docs.rs, « Known problems »), https://docs.rs/notify/latest/notify ; fsnotify (Go), https://github.com/fsnotify/fsnotify ; documentation de DotEdit sur les volumes réseau, https://dotedit.app/docs/faq/network-volumes.html ; question Stack Overflow de 2012 et 2017 (témoignages), https://stackoverflow.com/questions/9491225/watchdog-osx-not-notifying-on-remote-network-changes ; https://stackoverflow.com/questions/46324539
- [W11] Unity, « Reducing Assets Import times in Unity », 2026-01-02, https://discussions.unity.com/t/reducing-assets-import-times-in-unity/1702346 ; Godot « Import process » (4.5).
- [M5, M6, M7, M11] Voir la partie 004.
