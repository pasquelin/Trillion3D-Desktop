# scene — 3.11 La projection … 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit
Index : [scene.md](../scene.md)

### 3.11 La projection

**Une cible de projection** est un monde de l'ECS (une piste de `frame.md`) et une **carte**
objet → entité (un `EntityHandle` par objet, 8 octets). Un document peut avoir plusieurs cibles :
le monde d'édition de l'éditeur, un aperçu, une partie en cours dans l'éditeur, des vignettes.
Chacune a sa carte ; aucune ne connaît les autres.

**La projection initiale** (ouverture, ajout d'une cible) :

1. résoudre les compositions et les inclusions (§3.9, §3.10) en une suite d'enregistrements à
   plat : identité, parent, rang d'ordre, nom, valeurs des composants connus et valides ;
2. réserver les `EntityHandle` de tous les objets par `World::reserve_entities(out)` (`ecs.md`
   §3.3, `15dd586` : l'appelant fournit la tranche à remplir, aucune allocation dans le monde), au
   nœud S4 « projection de scène » du lot de service de la piste cible (`frame.md` §3.8), le seul
   endroit où le chargeur tient le monde ; **par tranches** : chaque passage au nœud S4 réserve au
   plus ce que son budget permet (12 octets écrits par entité ; le compte d'une tranche suit la
   durée mesurée de la précédente, contrôlée entre deux tranches de `scene.load.reserve_chunk`
   entités), et le reste au passage suivant ; la tranche de handles est un tampon que le travail
   de fond possède et rend (capacité gardée d'un chargement à l'autre). Les handles sont de vrais
   `EntityHandle`, connus d'avance, dans un ordre qui ne dépend que de la table (le même à chaque
   partie) ;
3. dès qu'une tranche de handles est réservée, le travail de fond remplit, **hors de la frame**, les
   champs `entity_ref` et `ParentLink` des objets de cette tranche vers n'importe quel objet déjà
   réservé ; un objet dont la cible n'est pas encore réservée attend la tranche suivante (les
   tranches suivent l'ordre « parents d'abord », donc un parent est toujours réservé avant ses
   enfants ; seules les références croisées entre champs `entity_ref` attendent) ; réservation et
   remplissage avancent ainsi **en même temps**, une tranche d'écart ;
4. ranger les enregistrements par archétype, en **groupes** : un objet et son sous-arbre, ou un
   ensemble déclaré, jamais coupés ; parents avant enfants (profondeur croissante) ;
5. remplir les colonnes des `CreationBatch` depuis les colonnes typées du document (une copie par
   colonne, pas par valeur) ;
6. appliquer dans le **lot de service** de la piste cible, au nœud S4 (`frame.md` §3.8 ; point 2 du
   tour d'accord) : `apply_pending(track, &mut World, budget)`, sous
   `ecs.apply.batch_budget_fraction` du pas nominal (0,125, `ecs.md`), borné par ce qui reste du
   budget du lot (`frame.service.budget_fraction`, un quart du pas), groupe par groupe (§3.12).

**Pourquoi réserver d'avance.** `ecs.md` (`15dd586`) ne garde que cette forme ; la première
(`5734fe3`) en offrait une seconde, des références notées dans le lot et écrites à l'application,
que ce design avait déjà écartée : elle coûtait une **écriture réfléchie par référence**, à
l'application, au moins une par objet qui a un parent (10⁶ objets : 10⁶ écritures de plus dans les
tranches que la piste paie à chaque pas, D13). La réservation ne coûte que 12 octets écrits par
entité au nœud S4, découpés en tranches sous budget, et un délai : un lot de service de la piste
entre la première tranche réservée et le premier remplissage, **une fois par chargement**, puisque
les tranches suivantes se recouvrent avec le remplissage. Le délai est compté dans B9 (ouvrir face à
Unreal) `[à mesurer : bench/cmp-scene-files, B9]`. Un chargement annulé rend ses réservations
restantes (génération avancée, `ecs.md` §3.3). Une édition qui crée des objets à la frontière
réserve dans la même frontière, dans la tranche de son tampon d'édition (capacité gardée) ; une piste
qui reçoit un **paquet** (§3.15) réserve elle-même, à sa frontière ou à son nœud S4.

Chaque entité reçoit : les composants `authored` connus de l'objet ; `StableIdentity` ; `Name`
si l'objet a un nom ; `ParentLink` si l'objet a un parent ; son `Placement` (le monde calcule
`GlobalPlacement` et `HierarchyLinks`, `ecs.md` §3.12). Rien de ce que l'ECS dérive n'est écrit
par la scène.

**La projection incrémentale** (une édition, D16). Une commande `scene.*` produit un **ensemble de
changements** (§3.14) : objets créés ou retirés, composants ajoutés, retirés ou changés (champ
par champ), parents, noms, surcharges, instances. La projection le traduit en opérations
minimales, pour chaque cible : un champ changé devient une écriture de ce seul composant
(`insert_reflected`), qui marque la ligne changée dans l'ECS et ne réveille que les systèmes qui
la lisent ; un objet créé, une création ; une surcharge changée, l'écriture sur la seule entité
dérivée qu'elle vise ; une source de composition changée, les seules entités dérivées des objets
touchés, dans chaque instance. Coût : O(changements), jamais O(document) (Trillion3D compare
toutes les entrées de sa projection à chaque synchronisation, étude §5).

**Où et quand chaque monde reçoit sa projection** (détail en §3.15) : le monde de la **piste
d'édition** du document la reçoit dans la frontière même de la commande, tant que le budget de
la frontière le permet, et le reste dans le lot de service suivant de cette piste ; chaque **autre
monde cible** la reçoit sous forme d'un **paquet de changements** déposé dans sa file, appliqué à
sa propre frontière (ou à son lot de service s'il est gros). Le document, lui, est à jour dès la
frontière de la piste d'édition : une lecture `scene.*` voit toujours la dernière révision.
L'événement `scene.projected {document, world, revision}` dit quand un monde la reflète.

**Du monde vers le document : jamais implicitement.**

| Cas | Ce qui se passe |
|-----|-----------------|
| la simulation déplace un objet dans un monde projeté | le document n'est pas touché ; `scene.projection.diff {document, world}` liste les champs `authored` qui diffèrent |
| un glisser dans la vue 3D (P3b) | un geste de commandes `scene.object.set` à chaque frame (`commandes.md` §3.8.1) : le document mène, la projection suit, un seul pas d'annulation ; aucune exception « l'objet mène » (Trillion3D en a une, étude §5) |
| l'auteur veut garder ce que la simulation a fait (positions au repos après la physique) | `scene.world.import {document, world, objects, types}` : lit les composants `authored` dans le monde (`read_reflected`) et les écrit dans le document, comme un pas annulable |
| un jeu tourne dans l'éditeur | il tourne sur **son propre monde** (une autre cible, ou le processus enfant de P8) ; le monde d'édition n'avance pas (`frame.md` §3.4) ; ce que le jeu change n'atteint jamais le document. Une édition faite pendant la partie se projette aussi dans le monde de la partie si `scene.play.live_edit` est vrai |

Ce qui est enregistré est le document, donc seulement les composants de rôle `authored` et
leurs champs `saved` (`ecs.md` §3.15) : ce qui est `runtime` ou `derived` n'y entre jamais.

### 3.12 Le chargement

**Le chemin**, de la commande à la dernière entité :

| Étape | Où | Coût | Ce qui ne peut pas arriver |
|-------|----|------|----------------------------|
| 1. `scene.open` est une commande de portée globale (`commandes.md` §3.15) : acceptée à la frontière de la piste principale, exécutée dans le lot de service qui suit ; elle inscrit le document au catalogue (§3.15) et lance un travail de fond (`commandes.md` §3.7.1) | lot de service de la piste principale | une entrée de catalogue, un travail | — |
| 2. lire le fichier (ou les tranches) | tâche **déclarée bloquante**, famille de service seulement (`ordonnanceur.md` §3.10, plafond `task.service.max_blocking`) ; P4 la remplace par des lectures asynchrones | taille du fichier | aucune lecture de fichier sur un worker de frame |
| 3. découper en blocs | travail de fond en pas | une recherche de motif sur le texte | — |
| 4. décoder les blocs, migrer, valider | **travail de fond en pas**, sur tous les workers qui en prennent (ci-dessous), une tranche de `scene.load.chunk_bytes` par travail, chacun avec son tampon possédé | O(octets) ; mesuré (Q-SC1, Q-SC2, §12) : 163 Mo/s par travail dans la forme du moteur, et 10⁶ objets (602,6 Mo) lus en 0,73 s sur 8 threads avec les tranches de 1 Mio du défaut, découpage compris (0,69 s avec des tranches de 64 Kio ; accélération 5,4 à 5,7 fois) | aucun verrou partagé : chaque travail rend ses résultats par sa fin |
| 5. ouvrir les compositions et les inclusions (récursivement, une fois chacune), détecter les cycles, résoudre | travail de fond en pas | O(liens + objets des sources) | — |
| 6. bâtir le document (édition) ; compter les objets et ranger les groupes | travail de fond en pas | une copie des valeurs | — |
| 7. fin du travail de fond : suite interne de `scene.open` (commande globale) au nœud S2 du lot de service de la piste principale (`commandes.md` §3.7.1) ; S2 crée la piste si `into: new_track` (**en pause**, `frame.md` §3.8) et pose le chargement prêt dans son monde neuf ; pour une piste existante, il le dépose dans la file datée de cette piste (suite interne `scene.projection.set`), que sa frontière range dans sa ressource ; puis le nœud S4 de la piste cible réserve les handles **par tranches** sous son budget (§3.11, étape 2) | S2 de la piste principale ; frontière et S4 de la piste cible | une entrée de file ; 12 octets par entité | aucun travail réfléchi dans la frame |
| 8. remplir les colonnes des lots de création avec les handles réservés, tranche par tranche, pendant que les tranches suivantes se réservent | travail de fond en pas | une copie par colonne | — |
| 9. installer le document dans le monde de sa piste d'édition (§3.15) et appliquer la projection | **lot de service** de la piste, nœud S4, sous `ecs.apply.batch_budget_fraction` du pas nominal, borné par ce qui reste du lot ; un groupe entier ou rien ; ce qui reste continue au lot de service suivant | O(entités du groupe) par lot | jamais plus d'un groupe au-delà du budget |
| 10. fin : reprendre la piste créée selon `scene.load.resume` (ci-dessous) | lot de service, puis la réponse | — | `scene.loaded` (ou `scene.opened`), résultat du travail |

Le nœud 1(e) de la frontière de `frame.md` §3.7 (« un `CreationBatch` de chargement sous son
budget ») n'est pas employé par la scène : tout ce qu'elle applique en volume passe par le lot de
service (point 2 du tour d'accord).

**Rien ne bloque une frame** (D13, T-LAT-6) : les étapes 2 à 6 et 8 tournent hors de toute étape ;
une piste ne voit que les nœuds S4 des étapes 7 et 9, bornés en **durée**, contrôlés entre deux
groupes (un groupe est petit : un objet et son sous-arbre). Unreal borne la mise en place par un
nombre d'objets entre deux contrôles d'échéance : un objet lourd dépasse (CL-34).

**Des travaux de fond écrits en pas, pour que toute la machine charge** (`ordonnanceur.md` §3.13,
seconde passe). Quand aucune étape ne tourne (un écran de chargement), les workers de frame
prennent aussi le travail de fond ; pendant le jeu, ils ne le prennent qu'entre deux étapes. Pour
être pris ainsi, chaque travail de décodage, de résolution et de préparation respecte trois
règles :

1. il est **écrit en pas** : chaque appel traite des blocs **un par un** et rend `Continue` dès que
   `should_yield()` le demande, sinon `Done` à la fin de sa tranche ; un bloc n'est jamais coupé ;
2. la durée d'un pas est bornée par `task.background_step_budget_fraction` (`ordonnanceur.md`
   §3.13 : un seizième de la période d'image visée, environ 0,52 ms à 120 images par seconde,
   1,04 ms à 60) : le test de
   `should_yield()` se fait **à chaque objet**, entre deux blocs (la règle de `ordonnanceur.md` :
   « au moins à chaque objet ou à chaque millier d'octets »), et un bloc se décode en quelques
   microsecondes (mesuré, Q-SC1 : 3,7 µs par objet d'environ 600 octets, un thread, forme du
   moteur) ; un bloc plus gros
   que `scene.load.large_block_bytes` (une longue liste dans un composant) est décodé à part, par
   un travail de la seule famille de service, pour qu'aucun pas ne dépasse son budget ;
3. il ne fait **aucune entrée-sortie** : la lecture des fichiers (étape 2) est un autre travail,
   déclaré bloquant, qui ne tourne que sur la famille de service ;
4. il est **reprenable** (un curseur dans ses propres données : tranche, rang du bloc), **possède**
   ses entrées et ses sorties, ne touche à aucun monde, lit `is_cancelled()` entre deux pas ; sa
   fin revient dans la piste cible comme une **suite interne** déposée dans sa file datée
   (`commandes.md` §3.7.1), que la frontière reçoit et laisse au nœud S4. Un travail qui dépasse
   son budget trois fois de suite est rangé à la famille de service jusqu'à sa fin
   (`ordonnanceur.md` §3.13) : c'est compté, et B10 le surveille.

**Ce qu'on voit pendant le chargement** (`scene.load.reveal`) :

| Mode | Effet | Pour |
|------|-------|------|
| `progressive` (défaut) | les groupes apparaissent dans le monde au fil des lots de service, parents d'abord ; chaque groupe est entier ; la ressource d'état de la scène dit « en chargement » jusqu'à la fin | un monde ouvert, un chargement pendant le jeu |
| `at_once` | tout est décodé et préparé hors de toute étape, puis appliqué dans **un seul** lot de service, au-delà de son budget ; **seulement pour une piste en pause** (`frame.md` §3.8) : demandé pour une piste qui joue, le chargement passe en `progressive` et la réponse le dit (`scene.reveal_downgraded`) | un écran de chargement |

**Quand une piste créée pour le document se met à jouer** (`scene.load.resume`, demandé par
`frame.md` §3.8 : la piste naît en pause et c'est la scène qui la relance). Défaut `at_end` : la
scène la relance (`frame.resume`) au lot de service qui applique le dernier groupe, jamais avant :
un monde qui simulerait avec la moitié de ses objets jouerait une autre partie (un objet qui tombe
parce que son sol n'est pas encore là). `never` : la piste reste en pause et l'appelant la relance
(un aperçu figé, un outil). Une **piste d'édition** créée pour le document n'est jamais relancée :
un monde d'édition n'avance pas (`frame.md` §3.4) ; `scene.load.resume` ne s'applique qu'à une
cible de jeu.

**Ce que fait `at_once` aux autres pendant ce lot long** (`frame.md` §3.8). Seule la piste qu'on
charge attend, et elle est de toute façon en pause : la durée du lot est relevée
(`frame.service.overrun`). Les
**autres pistes** continuent leurs lots sur les autres workers (le lot de service n'occupe que les
workers de ses nœuds, un par magasin au plus pour l'application de l'ECS) ; sur une machine à peu de
cœurs, leurs pas peuvent prendre du retard, compté comme tout retard. L'**étage d'images**
continue de présenter avec les emplacements déjà publiés ; l'interpolation de la piste chargée
reste sur son dernier pas, et les images sans nouveauté de cette piste sont comptées
(`frame.image_skipped`, `frame.md` §3.8). Conséquence pour l'auteur d'un jeu : un écran de
chargement **animé** vit dans une autre piste (ou dans l'interface, à partir de P3b), pas dans la
piste qu'on charge ; c'est ce que dit la documentation d'utilisation du réglage.

**Annuler** (`job.cancel` sur le travail du chargement) : les travaux s'arrêtent au pas suivant ;
ce qui est déjà appliqué est retiré du monde, par lots de service sous budget ; le monde revient à
son état d'avant. Le résultat le dit (`stopped`, entités retirées). Un document ouvert en édition
et annulé n'est pas ouvert.

**Les erreurs** : en **édition**, un document abîmé s'ouvre toujours (c'est pour le réparer) :
chaque bloc fautif est gardé tel quel et listé ; en **jeu**, `scene.load.on_error` décide : `fail`
(défaut : rien n'est appliqué, et la décision se prend avant l'étape 7, parce que l'application
ne commence qu'après le décodage complet) ou `continue` (ce qui se lit est chargé, le reste
signalé). Au plus `scene.load.max_reported_errors` erreurs détaillées, puis un compte.

**Un million d'entités.** Mesuré sur le jeu du banc (Q-SC7, Q-SC1, Q-SC2) : un fichier de
602,6 Mo ; sa lecture prend 3,7 s sur un thread et 0,73 s sur 8, aux tranches de 1 Mio du défaut (sans la réflexion ni la
projection, que mesurera `bench/scene-document`) ; décodage proportionnel aux octets, réparti sur les workers qui prennent le travail de fond ; application par l'ECS en
parallèle par magasin (`ecs.md` §3.8). Seuils proposés en §12 (B1, B2, B9). La mémoire de pointe
d'une ouverture en jeu est d'environ deux fois les valeurs (les lots, puis le monde) le temps de
l'application ; le texte du fichier est rendu dès le décodage de sa tranche.

**Rien ne suppose le nombre de cœurs** (DEC-105). Le travail est découpé en **octets**, pas en
nombre de workers : un fichier donne `taille / chunk_bytes` travaux, que les workers prennent à
mesure, quel que soit leur nombre, et même s'il change pendant le chargement.

| Machine | Ce que donne la règle |
|---------|-----------------------|
| un cœur | un worker de frame et la famille de service se partagent le cœur ; sur un écran de chargement, le worker de frame prend les pas de chargement ; pendant le jeu, ils passent entre deux étapes ; aucune frame n'attend un verrou |
| deux à quatre cœurs | sur un écran de chargement, tous les workers chargent ; pendant le jeu, la famille de service seule, plus les creux entre étapes |
| la machine de mesure (exemple, pas un défaut) | sur un écran de chargement, les douze workers chargent (huit de frame, quatre de service : `ordonnanceur.md` §3.13) ; pendant le jeu, les quatre de service et les creux |
| 32 à 64 cœurs et plus | autant de travaux que de tranches (un fichier de 256 Mio en tranches de 1 Mio : 256 travaux) ; l'étape séquentielle restante est le plan d'application de l'ECS, O(objets), que `ecs.md` découpe par archétype s'il devient le goulot (son §13) |

**Relire le texte à chaque lancement ?** Jusqu'à P4, chaque lancement d'un jeu en développement
relit et décode le texte de ses scènes. Un **cache local de la forme décodée**, hors du dépôt,
adressé par l'empreinte du fichier, a été pesé :

| | |
|---|---|
| Ce qu'il rendrait | le décodage du texte remplacé par la lecture d'une forme binaire en colonnes ; sur 10⁶ objets, le décodage est l'essentiel du temps d'ouverture en jeu `[à mesurer : bench/scene-document, B1]` ; le reste (lire le fichier pour en calculer l'empreinte, appliquer au monde) demeure |
| Sa clé | l'empreinte du fichier (`ContentHash`, déjà calculée pour détecter un fichier changé, §3.13), plus les empreintes de forme et les versions des types utilisés, plus la version du format : un type changé ou un moteur différent ne relit jamais un cache périmé |
| Ce qu'il coûterait en P1 | un format binaire en colonnes, son écrivain et son lecteur, ses règles d'éviction et de taille sur le disque ; c'est, à la compression près, le format cuit de P4 (§3.17) et le cache local de son cook (`assets-registre-et-cook` EX-10) ; l'écrire en P1, c'est l'écrire deux fois |
| Ce qu'il change en P1 | peu : les scènes de P1 (l'exemple, les tests, les bancs) comptent de 10³ à 10⁵ objets ; le seuil proposé pour 10⁵ objets en jeu est 0,5 s (§12, B1) |

**Décision** : ne pas l'écrire en P1 ; **P4 le fournit**, par le cache local de son cook, adressé
par la même clé, et `scene.open {mode: "play"}` dans un hôte de développement le consultera d'abord.
Ce que P1 prépare : la clé (définie ici) et la forme résolue (§3.17). Si `bench/scene-document`
montre qu'une scène de 10⁵ objets dépasse son seuil en P1, la question se repose avant P4.

**Décharger** (`scene.close` en mode jeu, ou retrait d'une cible) : le module connaît les
entités de la scène (sa carte ou la liste rendue par le chargement) ; il les détruit par
tranches dans le lot de service de la piste. Aucune collecte globale, aucun parcours du monde (contraire de
`OBJ-F37`, CL-33).

### 3.13 L'enregistrement

| Étape | Où | Ce qui se passe |
|-------|----|-----------------|
| 1. `scene.save` | frontière de la **piste d'édition** du document (§3.15) | rien à faire si la révision est celle du dernier enregistrement : `unchanged`, aucun fichier touché. Sinon : les **tranches sales** (celles qui contiennent un objet modifié, ou l'en-tête) sont listées |
| 2. instantané | frontière de la piste d'édition, sous `scene.save.snapshot_budget_fraction` du pas nominal ; ce qui reste, au nœud S4 des lots de service suivants de la piste | chaque page d'objets d'une tranche sale est **copiée** (enregistrements et valeurs, en binaire, par colonnes) dans un tampon possédé, remis à un travail de fond. Une édition qui touche une page pas encore copiée la copie d'abord : l'instantané est l'état au moment de `scene.save`, sans verrou et sans arrêter l'édition |
| 3. sérialiser | travail de fond en pas, un par tranche (§3.12) | écrivain canonique ; texte en mémoire |
| 4. écrire | tâche déclarée bloquante, famille de service | **un seul** `PersistCtx::replace_files` pour toutes les tranches sales de l'enregistrement, le fichier racine en dernier (`commandes.md` §3.4.1, ci-dessous) ; la commande ne répond qu'après |
| 5. fin | suite interne du travail (`commandes.md` §3.7.1), appliquée à la frontière de la piste d'édition | révision enregistrée, document propre si aucune édition n'a eu lieu entre-temps ; `scene.saved {document, revision, files, bytes}` |

**Ce que fait une synchronisation sous macOS** (lu le 2026-11-17 dans le source de la bibliothèque
standard au commit de la toolchain du dépôt, 1.99.1, `58cf8f9c35b3`, fichier
`library/std/src/sys/fs/unix.rs` ; et dans la page de manuel `fcntl(2)` de la machine) :

| Appel | Sous macOS | Ce que dit le système |
|-------|-----------|-----------------------|
| `File::sync_all` | `fcntl(fd, F_FULLFSYNC)` (sur toute plateforme Apple ; `fsync` ailleurs) | « fait ce que fait `fsync`, puis demande au disque d'écrire sur le support permanent tout ce qu'il garde en tampon » ; comme elle **vide toute la file du disque** et fait **barrière**, « les données passées par `fsync` sur le même disque auparavant sont garanties durables quand l'appel revient » ; disponible sur APFS |
| `File::sync_data` | **la même chose** : `F_FULLFSYNC` (la bibliothèque standard n'offre pas de synchronisation plus légère sur une plateforme Apple) | — |
| `fsync` seul (la page `fsync(2)`) | les données quittent la machine pour le disque, mais le disque peut les garder en tampon et les écrire dans le désordre : après une coupure, « seulement une partie, ou rien » | — |

Sous **Linux** (page `fsync(2)`, https://man7.org/linux/man-pages/man2/fsync.2.html, lue le
2026-11-17), `sync_all` est `fsync`, qui « écrit au travers du cache du disque, s'il y en a un » ;
la page ajoute que `fsync` ne rend pas durable l'**entrée de dossier** du fichier, et qu'il faut pour
cela un `fsync` du dossier. Sous **Windows** (source de la bibliothèque standard au même commit,
`library/std/src/sys/fs/windows.rs`), `sync_all` et `sync_data` sont `FlushFileBuffers`, et
`fs::rename` est `MoveFileExW` avec `MOVEFILE_REPLACE_EXISTING`, **sans** `MOVEFILE_WRITE_THROUGH` ;
la documentation de `FlushFileBuffers`
(https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers) ne parle
que des fichiers et des volumes (ce dernier réservé à un administrateur), pas des dossiers. Linux et
Windows sont **conçus sans être mesurés** (machine de mesure : macOS seul).

**Comment la scène écrit ses fichiers : par le mécanisme commun** (`commandes.md` §3.4.1 ;
DEC-072). Un enregistrement écrit toutes ses tranches sales par **un seul**
`PersistCtx::replace_files`, dans l'ordre de ce mécanisme : temporaires sous verrou, synchronisés
selon `persist.sync` ; la version précédente de chaque tranche gardée dans la réserve commune (par
**lien dur** quand le système le permet, sinon par copie, jamais zéro copie) ; une fiche de
reprise ; avec `full` et `once`, sous macOS et Linux, les dossiers des temporaires, de la réserve
et des fiches synchronisés **avant le premier renommage** ; les renommages, puis la synchronisation
des dossiers d'arrivée ; enfin la fiche retirée. La scène n'a ni fiche, ni réglage de
synchronisation, ni réglage ou commande de copie à elle : `persist.sync`, `persist.backups_kept`,
`persist.backup_dir`, `backup.list`, `backup.restore`, `persist.pending.list` et
`persist.pending.resume` sont communs. Ce que promet chaque valeur de `persist.sync` après une
coupure, par système, est la table de `commandes.md` §3.4.1, qui s'appuie sur les tables
ci-dessus ; son défaut est décidé par Q-SC6 et la règle 6 (§12) : **`full`**, puisque 16 fichiers
de 1 Mio s'enregistrent en 77 ms (médiane, écart interquartile 6,6 ms, p95 82 ms), sous le seuil de
200 ms ; `rustix` n'entre pas. Ce que cela coûte à une grosse scène en tranches : 256 tranches de
1 Mio réécrites d'un coup prennent 1,29 s avec `full` (0,13 s avec `once`), en travail de fond, sans
toucher la frame ; un enregistrement courant ne réécrit que les tranches sales.

**Ce que voit l'ouverture d'un document dont l'enregistrement a été coupé.** Un document en
tranches n'est jamais écrit d'un bloc : une coupure pendant les renommages laisse des tranches
nouvelles et des anciennes, et c'est la fiche du mécanisme commun qui permet de terminer ou de
revenir. L'ouverture est une **lecture** : pour chaque fichier du document, elle interroge
`persist::pending_write(path)` (une lecture du dossier `pending/`), ne **réécrit rien**, lit la
version que la reprise laissera, et dit ce qu'elle a trouvé, au niveau du document :

| Ce que `pending_write` dit | Ce que l'ouverture lit | Le document s'ouvre | Ce qui est dit |
|----------------------------|------------------------|---------------------|----------------|
| rien pour aucun fichier du document | les fichiers | normalement | — |
| une écriture coupée qui se **terminera** (temporaires synchronisés et intacts) | les versions nouvelles, que la reprise mettra en place | **éditable** : le prochain `scene.save` passe par le mécanisme, qui termine d'abord l'écriture coupée (`persist.write_interrupted` dans sa réponse) | avertissement et événement `scene.save_interrupted {document, batch, tranches, outcome: "completes"}` |
| une écriture coupée qui **reviendra** (un temporaire absent ou abîmé, ou temporaires non synchronisés : `persist.sync = none`, quand la fiche de reprise a survécu) | les versions précédentes, que la reprise remettra | **éditable**, pour la même raison | `scene.save_interrupted {…, outcome: "rolls_back"}` : les éditions du dernier enregistrement sont perdues, et la réponse le dit |
| un fichier qui n'a ni l'empreinte ancienne ni la nouvelle (changé par un autre outil depuis), ou une tranche déjà renommée dont la copie gardée est absente ou abîmée, quand l'écriture ne peut pas se terminer : l'état `persist.write_torn` du mécanisme | les fichiers tels qu'ils sont | **en lecture seule** : écrire par-dessus mélangerait trois versions | `scene.save_torn {document, batch, tranches}` ; on en sort par `persist.pending.resume {batch, accept: true}` (garder le disque tel qu'il est) puis `scene.reload`, ou par `scene.reload {backup: n}` (remettre dans le document la version gardée de chaque tranche) |

**Avec `persist.sync = none`**, la promesse est celle de `commandes.md` §3.4.1, et la même ici :
après un arrêt du processus seul, une écriture coupée se termine ou revient ; après une coupure de
courant ou un arrêt du système, **rien n'est promis**, ni le contenu ni la détection : si la fiche
de reprise a survécu, l'écriture coupée est signalée (`scene.save_interrupted`), et ramenée à la
version gardée si celle-ci est intacte. Quand la fiche n'a pas survécu, une tranche vide ou tronquée
se voit comme une erreur de lecture (`scene.parse_failed`), rien de plus.

Pourquoi deux codes de la scène en plus de ceux du mécanisme : `persist.write_interrupted` et
`persist.write_resumed` parlent **d'une écriture**, au moment où elle est reprise ; les codes de la
scène parlent **d'un document**, au moment où on l'ouvre (quelles tranches, éditable ou non, et ce
que l'auteur perd ou garde). Une même coupure donne donc d'abord `scene.save_interrupted` à
l'ouverture, puis `persist.write_resumed` au prochain enregistrement.

Tests : ceux du mécanisme (`persist_cut_before_first_rename_keeps_old`,
`persist_cut_between_renames_completes`, `persist_cut_between_renames_unsynced_rolls_back`,
`persist_read_reports_without_writing`, `persist_torn_file_untouched`, `persist_keeps_backup` :
`commandes.md` §3.4.1) ; et ceux qui éprouvent la scène, par le point d'échec de test du mécanisme :
`scene_open_after_cut_reads_what_resume_leaves` (coupure entre deux renommages : l'ouverture lit
les versions nouvelles, n'écrit rien, dit `scene.save_interrupted`, et le `scene.save` suivant
termine puis enregistre) ; `scene_open_after_unsynced_cut_reads_previous` (`none`, la fiche
de reprise ayant survécu : versions précédentes, `outcome: "rolls_back"`) ; `scene_torn_opens_read_only` (lecture seule, puis sortie
par `persist.pending.resume {accept}` et par `scene.reload {backup: 1}`) ;
`scene_save_is_one_batch` (toutes les tranches d'un enregistrement dans un seul lot, la racine en
dernier).

**`F_BARRIERFSYNC`, pesée.** La même page `fcntl(2)` décrit une barrière **sans vidange** :
« ordonner deux phases d'opérations sur un ensemble de fichiers et garantir qu'aucun fichier ne peut
être rendu persistant avec l'effet de la seconde phase sans l'effet de la première » (`fsync` de
chaque fichier, une barrière, puis la seconde phase), « implémentée sur HFS et APFS ». C'est
exactement « l'ancienne ou la nouvelle tranche », sans la vidange. Elle n'est pas retenue, pour
deux raisons écrites en §11 : elle ne rend **rien durable** quand la commande répond (une
personne qui voit « enregistré » puis subit une coupure perd son travail) ; et aucune
bibliothèque admise ne l'offre derrière une interface sûre (`rustix` 1.1.6 n'a que
`fcntl_fullfsync`, lu dans son source) : l'appeler demanderait un `unsafe`, que rien ne justifie
ici (DEC-083). Si une interface sûre existe un jour, elle se proposera comme valeur de
`persist.sync` (`commandes.md`).

**Remettre une copie dans un document ouvert** : c'est ce que la scène garde en propre.
`backup.restore` (commun) remet un **fichier** sur le disque ; `scene.reload {document, backup: n}`
remet dans le **document ouvert** la copie de rang `n` du document, prise dans la réserve commune,
et un `scene.save` l'écrit ensuite. Le rang se compte en **groupes** (amendement 20 point 6 (d) ;
`commandes.md` amendement 43 point 61 (d)) : c'est l'état de chacun de ses fichiers juste avant le
n-ième groupe le plus récent qui en a touché un, jamais des versions de dates différentes ; un
groupe incomplet rend `backup.unknown_copy` avec le fichier qui manque. Toute commande qui remplace un fichier de scène
(`scene.save`, `scene.migrate`, `scene.save_as` sur un chemin qui existe) passant par
`replace_files`, ces commandes sont récupérables, donc `persist` : `scene.save {overwrite}` (les changements de
l'autre outil sont dans la réserve), `scene.migrate {drop_retired, drop_unknown_fields}` (les blocs
effacés sont dans la réserve).

**Un fichier changé par quelqu'un d'autre.** À l'ouverture, le module garde l'empreinte
(`ContentHash`) de chaque fichier lu ; avant d'écrire, il la compare à celle du fichier sur le
disque. Si le fichier a changé (un `git pull`, un autre outil), l'enregistrement est refusé
(`conflict`, « le fichier a changé depuis l'ouverture », avec `scene.reload` dans `hint_command`) ;
l'option `overwrite` passe outre, explicitement, l'autre version allant dans la réserve de copies commune.

**Relire depuis le disque** (`scene.reload {document, backup?}`, classe `control`). Refusée si le
document a des changements non enregistrés (`scene.unsaved_changes`, avec `scene.changes.clear`,
classe `destroy`, pour qui veut les abandonner) : elle ne perd donc rien d'écrit nulle part ailleurs.
Sans `backup`, un fichier qui porte encore l'empreinte gardée à l'ouverture ou au dernier
enregistrement rend `unchanged`, sans rien toucher, historique compris (amendement 20 point 6 (c)). Sinon, le fichier
est relu par un travail de fond, comme une ouverture ; **ce travail garde d'abord la version en mémoire
des fichiers qu'un autre outil a réécrits** (leur empreinte n'est plus celle gardée), seule version qui
en reste : sérialisée par l'écrivain de `scene.save` (les seules tranches dont le fichier a changé),
copie d'origine `discarded` dans la réserve commune, un groupe ; si elle ne s'écrit pas, rien n'est
remplacé (amendement 22 point 2) ; puis, au nœud S4 de la piste d'édition, le
nouveau document remplace l'ancien : l'**historique est vidé** (`history.changed` ; ses pas parlent
d'un état qui n'existe plus : l'une des deux exclusions écrites de PIL-9, `commandes.md` amendement
43 point 60 (c) ; l'essai à blanc compte les pas qui partiront), la révision avance, et la **projection** suit par la différence entre l'ancien et le
nouveau document, calculée par identité dans le travail de fond (seuls les objets changés sont
touchés dans chaque monde cible, par groupes, comme un chargement).

**Enregistrer sous** (`scene.save_as {document, path, switch?}`) : écrit le document à `path` avec
une **identité de document neuve** et des identités d'objets neuves, références internes remappées
(une copie). Le fichier d'origine **n'est pas touché** : ni effacé, ni modifié ; les liens des autres
documents vers lui restent valides. Avec `switch` (vrai par défaut), la session continue sur le
nouveau fichier ; sinon, sur l'ancien. Ce n'est jamais un déplacement. **Déplacer, renommer et supprimer** un fichier de scène ne sont pas
des commandes de P1 : ce sont des opérations sur les fichiers du projet, qui vont ensemble à
`assets.md` (P4), avec corbeille et reprise ; en P1, le système de fichiers et le contrôle de
version. Un fichier de scène déplacé ou renommé hors du moteur est **retrouvé par son identité** :
l'index des documents (§3.10) le relit au prochain `scene.document.list {refresh}` ou à la
prochaine résolution d'un lien qui échoue ; l'indication de chemin des liens qui le visent est
rafraîchie au prochain enregistrement des documents qui les portent ; s'il n'est plus sous
`scene.index.roots`, le lien rend `scene.document_not_found`, avec l'identité cherchée.

### 3.14 Les éditions et l'annulation

**Une édition est une fonction pure.** Chaque commande `scene.*` de classe `edit` décrit son
effet par une **édition** (`Edit`, une valeur), que la fonction pure `plan(&DocumentView, &Edit)`
transforme en **ensemble de changements** (`ChangeSet`) sans rien modifier. C'est ce qui sert :

- l'**essai à blanc** (`commandes.md` §3.6) : le plan est le `ChangeSet`, plus les entités que la
  projection créerait, retirerait ou toucherait ;
- l'**application** : le `ChangeSet` est appliqué au document, son **inverse** est calculé au même
  moment (anciennes valeurs, objets retirés avec tout leur contenu), la projection suit (§3.11) ;
- la **validation** : une édition qui laisserait le document invalide (cycle, valeur hors bornes,
  parent inexistant) est refusée par `plan`, avant toute modification.

**Un pas d'annulation** (`UndoEntry`) = le `ChangeSet` appliqué et son inverse, avec les clés qu'il
touche (objet, type, champ). Il garde des valeurs **encodées** (un encodage binaire compact piloté
par la réflexion), dans l'arène de l'historique du document : un champ changé coûte son ancienne
et sa nouvelle valeur, pas une copie de l'objet (contraire de `OBJ-F36`).

| Opération | Ce que garde le pas |
|-----------|---------------------|
| changer un champ | (objet, type, chemin de champ), ancienne valeur, nouvelle valeur |
| ajouter, retirer un composant | la valeur ajoutée, ou la valeur retirée |
| créer des objets | leurs enregistrements et valeurs, **et les identifiants tirés** (refaire les réutilise) |
| retirer des objets | leur contenu entier : composants, blocs inconnus, surcharges, commentaires, sous-arbre |
| changer de parent, d'ordre, de nom | anciennes et nouvelles valeurs |
| poser, retirer une surcharge ; choisir une variante | la surcharge avant et après |
| réglage de scène | la valeur avant et après |

**L'historique est par document**, une pile de pas, chacun avec un numéro (`StepNumber`, croissant
dans le document, le même au rejeu), le nom de la commande la plus extérieure, sa révision. Les
règles de `commandes.md` §3.8.1 s'appliquent : un appel produit au plus un pas par document
touché ; deux appels sont deux pas (`two_calls_same_objects_two_steps`) ; un lot atomique est un
pas par document ; une commande sans effet rend `unchanged` et ne pousse rien.

**Les éditions longues : découpées, jamais d'un bloc dans la frontière** (D13, D15). Une édition
peut toucher un million d'objets : `scene.object.destroy` d'une racine, `scene.identity.set
{scope: "document"}`, `scene.instance.set {detach}` d'une grosse instance, `scene.world.import`,
`history.undo {cascade}`. Aucune n'est faite en entier dans la frontière :

| Temps | Où | Borne |
|-------|----|-------|
| validation (existence, droits, cycles) sur les seuls objets **nommés** par la commande ; taille estimée sans parcours (chaque enregistrement d'objet garde le nombre de ses descendants, tenu à jour à chaque changement de parent en O(profondeur)) | frontière de la piste d'édition | O(objets nommés) |
| application au document, objet par objet, avec le pas d'annulation qui grandit en place | frontière, sous le budget des commandes (`command.boundary_budget_permille`), l'échéance vérifiée entre deux objets ; ce qui reste continue comme **suite interne** aux frontières suivantes de la même piste (`commandes.md` §3.7.1 : « une application longue se découpe en suites successives, une par frontière ; le pas d'annulation reste un seul pas ») | un objet au-delà du budget, au plus |
| projection | comme toute projection : la part qui tient dans le budget, puis le nœud S4 | un groupe au-delà du budget, au plus |

Pendant qu'une édition longue est en cours, le document est **en cours d'édition** : toute autre
commande qui le nomme (lectures comprises, pour ne jamais lire un état à moitié écrit) attend sa
fin dans la file de la piste, dans son ordre, et rend `pending` si l'appelant n'attend pas ;
`scene.status` la montre avec sa progression. Une édition longue ne peut pas être annulée au
milieu : elle va au bout, puis `history.undo` la défait, découpée de la même façon : le pas de
scène rend `UndoProgress::Continue` à `revert` et `reapply` tant qu'il n'a pas fini, et le même pas
continue comme suite interne à la frontière suivante (`commandes.md` §3.8.2, `b561a7d`). L'essai
à blanc d'une édition longue rend les comptes (tirés des nombres de descendants) et les
`scene.diff.max_entries` premiers changements, pas la liste entière. B6 mesure la latence de
frontière jusqu'à 10⁶ objets : aucune frontière ne dépasse son budget de plus d'un objet.

**Ce qui relit le disque** (`scene.changes.clear`, `scene.reload`) ne le fait jamais dans la
frontière : la relecture est un travail de fond, comme une ouverture ; le remplacement du document
par `scene.reload` se fait au nœud S4 (§3.13), et le pas de `scene.changes.clear` s'applique comme
une édition longue (amendement 20).

**Regrouper un glisser.** Un geste (`gesture.open` … `gesture.close`) fait un seul pas de tous ses
appels sur un même document. Dans ce pas, deux écritures successives du même champ ne gardent que
la première ancienne valeur et la dernière nouvelle (remplacement en place, sans croissance) : un
glisser de dix secondes à 120 images par seconde reste un pas de quelques dizaines d'octets.

**Annuler, en P1 : linéaire.** `history.undo {document}` défait le dernier pas ; `history.undo
{document, step, cascade: true}` défait du plus récent jusqu'à ce pas compris, dans l'ordre.
`history.redo` refait le dernier pas défait ; une nouvelle édition vide la pile de ce qui peut être
refait. **Défaire un pas précis sans les suivants** (l'annulation sélective par clés : un agent qui
défait son pas sans défaire ce qu'une personne a fait après) est **bloqué** depuis la troisième passe
(T-NON-55, T-EDI-14) : le point d'accroche reste (les `keys` de chaque pas, l'argument `step` sans
`cascade`), mais le chemin n'est pas écrit et rend `history.selective_undo_blocked` avec sa raison,
jusqu'à la lecture des brevets d'édition collaborative par le conseil ; P8 le lève par amendement
(`commandes.md` §3.8.2). La scène n'a rien à changer pour cela : ses pas portent déjà leurs clés.

**Bornes, annoncées.** L'historique d'un document est borné en nombre de pas
(`history.max_steps`) et en octets (`history.max_bytes`). Au-delà, les pas les plus anciens sont
retirés ; la réponse de la commande qui l'a causé porte l'avertissement, et `history.trimmed`
part (EX-30 ; contraire de CL-32, où la perte est silencieuse). Un pas plus gros que la borne à lui
seul (retirer un million d'objets, de l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est gardé seul, les autres partent, et c'est dit.

**Propre ou modifié.** Le document est propre quand le pas courant est celui de l'enregistrement
(par identité du pas, pas par compteur) : défaire jusqu'à l'état enregistré rend le document
propre.

**Ce qui n'est pas un pas d'édition, et comment on revient** (titre et lignes accordés par
l'amendement 20, point 6 (e)).

| Action | Classe | Comment on revient |
|--------|--------|--------------------|
| `scene.save`, `scene.save_as`, `scene.migrate` | `persist` | elles écrivent hors du processus, par `replace_files`, qui garde la version précédente dans la réserve commune (`commandes.md` §3.4.1) ; `backup.restore` remet un fichier, `scene.reload {backup}` une copie dans le document ouvert : récupérables |
| `scene.changes.clear` (oublier les changements non enregistrés) | `destroy` | **annulable** (amendement 20) : un pas, que `history.undo` défait, et une copie de ce qui est abandonné dans la réserve commune ; la seule commande `destroy` de ce design (ci-dessous) |
| `history.clear` | `control` (`commandes.md` §3.8.2) | il ne perd rien : les pas retirés vont dans la réserve du document, d'où `history.restore` les remet |
| `scene.open`, `scene.create`, `scene.projection.add` | `control` | état de session ; n'ajoutent que |
| `scene.close`, `scene.reload`, `scene.projection.remove` | `control`, marquées destructrices | refusées si le document a des changements non enregistrés ; le contenu d'un document propre est son fichier : `scene.open` le rouvre, `scene.projection.add` reprojette ; quand un autre outil a réécrit le fichier depuis l'ouverture, `scene.close` et `scene.reload` gardent d'abord la version en mémoire en copie (`scene.reload {backup}` la remet ; amendement 22 point 2) ; l'historique d'un document propre part (exclusion écrite, `commandes.md` amendement 43 point 60 (c)), et c'est dit |
| les lectures | `observe` | — |

Tout le reste (créer, retirer, changer, surcharger, instancier, inclure, réglages de scène,
identités) est `edit` : un pas par appel.

**`scene.changes.clear` : abandonner, et pouvoir revenir** (amendement 20 ; `commandes.md`
amendement 43 points 60 et 61 : PIL-9 fait foi). C'est la seule commande `destroy` de ce design. Elle ne
vide plus l'historique et ne remplace plus le document d'un bloc : elle **pousse un pas**, calculé
en comparant **enregistrement par enregistrement**, sur tout ce que l'écrivain écrit (commentaires,
blocs gardés, champs inconnus, table des conflits, disposition et clés d'ordre compris), le document
ouvert et son fichier relu (amendement 20 point 6 (a) : l'égalité au fichier tient par construction,
essai `changes_clear_matches_file`), jamais par les pas passés (ni la pile de ce qui peut être refait ni un pas déjà sorti sous la borne ne sont
nécessaires) ; ce pas s'applique comme une édition longue (découpé sous le budget, ci-dessus), son
inverse est calculé au même moment, et le document devient propre (le pas de l'enregistrement est ce
pas). Avant d'appliquer, son travail de fond garde le document abandonné en **copie dans la réserve
commune** (`commandes.md` §3.4.1, origine `discarded`) ; si la copie ne s'écrit pas, rien n'est
abandonné. `history.undo` remet les changements abandonnés, `history.redo` les abandonne de nouveau ;
après une fermeture, un rognage de l'historique ou un redémarrage, `scene.reload {backup}` remet la
copie. L'essai à blanc dit ce qui sera abandonné (comptes, premières entrées de la différence) et si
le fichier a changé depuis l'ouverture.

**Où vit l'historique.** Les règles ci-dessus ne sont pas propres aux scènes : les matières (P3),
les interfaces (P3b) et les autres documents à venir auront chacun leur historique (étude de
Trillion3D, §4.2). **La pile par document est donc générique et vit au socle**, dans
`t3dd_command`, avec `StepSink` et les commandes `history.*` (point 10 du tour d'accord) ;
`t3dd_scene` en fournit les pas (`UndoEntry` de scène, §4). Physiquement, la pile d'un document
de scène est rangée **avec lui**, dans le monde de sa piste d'édition (§3.15) : la frontière de
cette piste est son seul écrivain, comme le dit la ligne « historique d'annulation d'un
document » de `commandes.md` §3.15.

**Rejeu identique.** Les pas sont déterministes : même document de départ, mêmes commandes, mêmes
identifiants tirés, mêmes numéros de pas, mêmes octets enregistrés (test
`replay_gives_same_file`).

### 3.15 Un document, un écrivain ; plusieurs clients, plusieurs pistes

**Le problème.** Un document a plusieurs mondes cibles, donc plusieurs pistes (édition, aperçu,
partie en cours) ; leurs lots tournent en parallèle, chacun avec sa frontière (`commandes.md`
§3.15, `frame.md` §3.4). Deux commandes sur le même document peuvent arriver au même instant sur
deux frontières. Aucun verrou n'est permis. La réponse suit celle du registre des réglages
(`reglages.md` §3.10 : un écrivain, des paquets déposés dans la file de chaque piste, le pas
d'application relevé pour le rejeu), dans le cadre de `commandes.md` §3.15.

**Où vit le document : dans le monde de sa piste d'édition.** Chaque document ouvert en édition a
**une** piste d'édition, choisie à l'ouverture (`into`) : son monde porte le document, son
historique, sa carte de projection et sa boîte de paquets sortants, dans une **ressource privée
du module** (`EditedDocuments` ; son type n'est pas exporté, aucun système ne peut la déclarer).
Le document voyage donc avec ce monde, comme entrée possédée de ses lots (R1, point 1 du tour
d'accord) : il est tenu en `&mut` par celui qui tient ce monde en exclusif, et par personne
d'autre. Son **seul écrivain** est, à chaque instant, soit le nœud de frontière de cette piste
(commandes), soit le nœud S4 « projection de scène » du lot de service de cette piste (`frame.md`
§3.8 : installation, projection en attente, suite d'un instantané d'enregistrement). Les deux ne
coexistent jamais : un monde est dans un lot à la fois.

**La ligne « document de scène » de `commandes.md` §3.15, définitive** (ce texte fait foi) :

| Donnée | Qui l'écrit | Comment c'est sans verrou |
|--------|-------------|---------------------------|
| document de scène ouvert en édition, son historique, ses révisions | la **frontière de sa piste d'édition** (toute commande qui nomme le document, `scope = track` sur cette piste), ou le **nœud S4 du lot de service de cette même piste** (installation, projection en attente, suite d'un instantané) ; **jamais** la tâche des commandes globales (S2) : une commande globale qui concerne un document ouvert (fermer les documents à la fermeture du projet ou à l'arrêt du module) dépose une demande que le S4 de la piste d'édition exécute | le document vit dans le monde de sa piste d'édition (ressource privée du module) : il a l'écrivain de ce monde, par possession (R1) |

**Comment les commandes atteignent la ressource.** `WorldAccess` ne rend pas de référence nue sur
une ressource : l'accès passe par une fermeture (`with_resource`, `with_resource_mut`, `ecs.md`
§3.16 ; `EditCtx` s'y aligne). Une édition se fait donc en trois temps, sans allocation : (1) dans
la fermeture sur `EditedDocuments`, `plan`, application au document, pas d'annulation, et les
opérations de projection écrites dans un **tampon de projection** que la ressource garde, qui est
**sorti** de la ressource à la fin de la fermeture (`std::mem::take` d'un `Vec` dont la capacité
est gardée) ; (2) hors de la fermeture, ces opérations sont appliquées au monde ; (3) une seconde
fermeture remet le tampon vidé à sa place. Le monde et le document ne sont jamais empruntés en
même temps, et aucun tampon n'est réalloué en régime établi.

| Donnée | Où elle vit | Son seul écrivain | Comment c'est sans verrou |
|--------|-------------|-------------------|---------------------------|
| document, historique, révisions | ressource privée du monde de la piste d'édition | la frontière de cette piste, ou le nœud S4 de son lot de service | possession du monde (R1) |
| carte de projection d'un monde cible, état de la scène chargée | ressource privée de **ce** monde | la frontière ou le nœud S4 de cette piste | idem |
| paquets de changements vers un autre monde | boîte sortante (dans le monde de la piste d'édition), puis **file d'entrée datée de la piste cible**, comme suite interne d'une commande (`commandes.md` §3.7.1) | produits par la frontière de la piste d'édition ; consommés par la frontière de la piste cible | la file d'entrée de `commandes.md` §3.15 : plusieurs producteurs, un consommateur |
| travail en attente d'une piste (chargement prêt, reste d'un paquet, suite d'un instantané) | ressource privée du monde de cette piste | posé par sa frontière (qui reçoit la suite interne de fin d'un travail de fond), consommé par son nœud S4 | possession du monde ; un drapeau atomique par piste dit au conducteur qu'un S4 est à demander |
| catalogue des documents ouverts (identité → piste d'édition, chemin, état) et index des documents | état du module, hors de tout monde, prêté au lot de service de la piste principale comme un module (`frame.md` §3.8) | le nœud S2 (commandes globales) du lot de service de la piste principale | un écrivain ; ses lecteurs sont les commandes globales, au même nœud ; capacité réservée à l'allumage du module (`scene.documents.max_open`) |
| fichiers | le disque | les travaux d'écriture de §3.13, un par tranche | un fichier par tâche |

**À quelle frontière une commande prend son rang.**

| Commande | Portée (`commandes.md` §3.15) | Où elle prend son rang | Où elle s'exécute |
|----------|-------------------------------|------------------------|-------------------|
| toute commande qui nomme un document ouvert en édition : `scene.*` d'édition et de lecture, `history.*` | `track`, la piste **d'édition du document** | la frontière de cette piste : `(piste d'édition, pas, rang)` ; toutes les commandes sur un même document, de tous les clients, passent par cette seule file : **ordre total par document** | la même frontière (écritures au nœud 1, lectures au nœud 2 de `frame.md` §3.7) |
| `scene.open`, `scene.create`, `scene.list`, `scene.document.*`, `scene.migrate`, `scene.validate` et `scene.diff` sur des chemins | `global` | la frontière de la piste principale | le lot de service qui suit (`commandes.md` §3.15) ; un travail de fond pour le lourd |
| `scene.close` d'une scène chargée en jeu, `scene.projection.*` | `track`, la piste du monde visé | sa frontière | sa frontière, puis son lot de service |

**Comment une commande arrive à la bonne piste.** Par l'enveloppe, comme toute commande
`scope = track` (`commandes.md` §3.15, « Nommer sa piste ») : elle porte `track`, la piste
principale par défaut. Trois règles suffisent, sans rien demander de plus au point d'entrée :

1. un document s'ouvre par défaut dans la **piste principale** (`into` absent) : le cas courant —
   un éditeur, un agent, un document — ne nomme jamais de piste ;
2. `scene.open` rend la piste d'édition du document, et `scene.list` la donne pour chaque document
   ouvert : un client qui a ouvert ailleurs sait où envoyer ;
3. une commande qui nomme un document dont la piste d'édition n'est pas celle de l'enveloppe rend
   `scene.wrong_track`, avec la bonne piste dans `hint_command` ; un document fermé, ou dont la
   piste d'édition a changé entre-temps, rend la même erreur : jamais une écriture au mauvais
   endroit, et le client renvoie sans rien perdre.

Un **routage automatique** (le point d'entrée lit la piste d'édition dans une table publiée par le
module) est écarté pour P1 (§11) : il ferait lire au point d'entrée un état propre à un module, et
ne retire qu'un renvoi dans le cas rare d'un document ouvert hors de la piste principale.

**Comment chaque monde cible reçoit sa projection, et à quel pas.**

| Monde | Quand | Comment |
|-------|-------|---------|
| celui de la **piste d'édition** | au pas où la commande est appliquée | dans la même frontière, après la commande, tant que le budget de la frontière (`command.boundary_budget_permille`) n'est pas dépassé, changement par changement, l'échéance vérifiée entre deux changements ; ce qui reste passe au lot de service qui suit ce pas. C'est ce que devient « la projection petite dans la même frontière » : une borne en durée, et non plus en nombre de changements |
| un **autre monde cible** (aperçu, partie en cours avec `scene.play.live_edit`) | au **premier pas que sa piste n'a pas encore commencé** quand le paquet est déposé | la frontière de la piste d'édition produit, pour chaque cible, un **paquet** : le `ChangeSet` de la révision, valeurs encodées, possédé, marqué `(document, révision)` ; elle le dépose dans la **file d'entrée datée de la piste cible** comme une **suite interne** (`commandes.md` §3.7.1 : un appel de `scene.projection.set`, qui n'est pas offert aux clients ; le tampon du paquet est une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation) ; la frontière de la cible l'applique au nœud 1, sous le budget des commandes, et laisse le reste à son nœud S4 ; les paquets d'un document s'appliquent dans l'ordre des révisions (une seule piste les produit, une seule file les reçoit). File pleine : le paquet attend dans la boîte sortante, la cible prend du retard et le dit (`scene.projection.list`) ; au-delà de `scene.projection.outbox_max_bytes`, la cible est reprojetée depuis un instantané |
| un monde cible **ajouté** (`scene.projection.add`) | quand sa projection initiale est prête | le nœud S4 de la piste d'édition prend un instantané du document (comme §3.13), un travail de fond prépare les lots de création, le lot de service de la cible les applique ; les paquets de révision postérieure à l'instantané suivent |

**Ce que lit un `scene.*` venu d'une autre piste** : rien d'une autre piste. Toute lecture qui nomme
un document passe par sa piste d'édition, au nœud de lecture partagé de sa frontière ; elle voit le
document **après** les écritures de ce pas. Le monde d'une autre piste se lit, lui, par `entity.*`
et `component.*` sur cette piste (la projection, pas le document).

**Le rejeu redonne le même document et les mêmes mondes.**

1. Chaque commande sur un document est relevée par sa piste d'édition avec `(pas, rang)`
   (`commandes.md` §3.8.2) ; rejouées à leur pas, elles redonnent le même document, les mêmes
   identifiants tirés (§3.8), les mêmes numéros de pas d'annulation, donc les mêmes paquets.
2. Chaque paquet arrive dans la piste cible comme une **suite interne**, donc comme un appel : le
   relevé des appels de la cible l'inscrit avec `(piste, pas, rang)` (`commandes.md` §3.8.3), comme
   toute commande. Le rejeu remet chaque appel dans la file de sa piste, à son pas (`frame.md`
   §3.11) : le paquet est appliqué à ce pas, ni avant ni après ; si la piste d'édition rejouée ne
   l'a pas encore produit à cet instant, la cible l'attend à ce pas, comme elle attend un appel du
   script. Rien de propre à la scène n'est ajouté au rejeu ; ce que le nœud S4 applique ensuite
   suit l'ordre des groupes, le même à chaque partie, et son pas est relevé avec la tranche.
3. Les commandes globales (`scene.open`…) ont leur pas et leur rang dans l'ordre de la piste
   principale ; la fin d'un chargement arrive dans la piste cible comme une suite interne, relevée
   avec son pas comme un paquet ; l'installation du document au nœud S4 suit.

Test `replay_two_tracks_same_documents_and_worlds` : un document projeté dans deux mondes, des
commandes de deux clients, rejoué au plus vite sur un worker ; empreintes du document et des deux
mondes égales à chaque pas relevé.

**Plusieurs clients sur le même document.** Une personne dans l'éditeur, un ou plusieurs agents
par MCP : toutes leurs commandes sur un document passent par la file de sa piste d'édition et
sont appliquées dans **un ordre total**. Chaque commande voit l'état laissé par la précédente :
il n'y a jamais de lecture d'un état à moitié écrit.

**Une révision par document, une par objet.** Le document a une révision (`Revision`, entier
croissant à chaque pas, à chaque annulation et à chaque réfection) ; chaque objet garde la
révision de sa dernière modification. Toute commande d'édition accepte, au choix :

| Argument | Contrôle | Si le contrôle échoue |
|----------|----------|------------------------|
| aucun | — | appliquée sur l'état courant : la dernière écriture gagne, champ par champ |
| `expect_revision` | la révision du document vaut celle donnée | `conflict`, avec la révision courante et la liste des pas depuis (numéro, commande, objets touchés) pour relire ce qui a changé |
| `expect_objects {objet: révision}` | chaque objet nommé n'a pas changé depuis | `conflict`, avec les objets en cause et leur révision : deux agents qui travaillent sur des objets différents ne se gênent pas |

C'est la forme des requêtes conditionnelles de HTTP (§8). Les lectures rendent toujours la
révision du document et celle de chaque objet rendu.

**Une personne au milieu d'un geste.** Les gestes ouverts sont propres à la piste (`commandes.md`
§3.15) ; ceux d'un document sont donc tous dans sa piste d'édition. Une commande d'un autre
appelant qui touche des objets qu'un geste ouvert est en train de modifier attend la fin du geste,
au plus `scene.edit.gesture_wait_ms` (elle rend `pending` si l'appelant n'attend pas) ; au-delà,
elle rend `conflict` (« une modification en cours touche ces objets »). Une commande qui touche
d'autres objets passe tout de suite : son pas se range avant celui du geste, et les deux se défont
indépendamment (clés disjointes). La règle porte sur les objets, pas sur qui appelle.

**Ce que l'appelant reçoit**, en plus de l'enveloppe de `commandes.md` : la révision après la
commande, le numéro du pas, les identifiants créés, et les avertissements (historique coupé,
références devenues pendantes, surcharges devenues orphelines).

**Une piste naît avec son monde** (`frame.md` §3.4 et §3.8, `ecs.md` §13). C'est
`scene.open {into: "new_track"}` qui la demande : à la fin du travail de fond, une commande
globale « piste nouvelle pour ce document » passe au nœud S2 du lot de service de la piste
principale, qui crée un monde neuf (`World::new`) et la piste, **en pause** ; la projection
initiale arrive ensuite par S4 ; la scène la relance selon `scene.load.resume` (§3.12). Fermer le
document (`scene.close`) retire la piste s'il l'a créée et que rien d'autre ne s'y trouve : une
commande globale au nœud S2, au retour du monde (`frame.md` §3.8). Ni `world.create` ni
`frame.track.create` n'existent : une piste naît avec le monde que crée la commande qui en a
besoin.

### 3.16 Les réglages de scène

La source « scène » de `reglages.md` (rang 4) est **par monde** : c'est la table `[settings]` du
**document racine de chaque monde** (celui qu'on a ouvert ou chargé dans la piste, pas ceux qu'il
inclut ou instancie) : `[settings.values]` (valeurs directes) et `[settings.select]` (choix de
profils), mêmes clés et même sens que les sections `[values]` et `[select]` du format
`t3dd.settings.v1`. Elle ne porte que des réglages `scope = track` (`reglages.md` §3.4).

| Règle | |
|-------|---|
| un réglage global dans la table d'une scène | `scene.setting.set` le refuse (`setting.source_not_allowed`, code de `reglages.md`) ; trouvé dans un fichier, il est **gardé** tel quel et signalé, jamais appliqué |
| un document inclus ou instancié qui porte des réglages | ses réglages ne sont pas appliqués ; `scene.settings_ignored` le dit une fois (REG-14 : rien sans effet en silence) ; ils redeviennent actifs s'il est ouvert comme racine d'un monde |
| au chargement | la table est lue par le **même lecteur de valeurs** que les fichiers de réglages (`ReflectReader`, §3.4), avec la position de chaque entrée (document, ligne, colonne), puis remise comme une source préparée (`reglages.md` §3.11) ; une valeur refusée est gardée telle quelle dans le document et signalée avec sa position, une erreur par entrée |
| un monde qui **naît** de son document (`into: new_track`, ou ouverture dans une piste vide) | la table, validée par le travail de fond du chargement, est donnée à la naissance de la piste par le nœud des réglages du lot de service qui l'installe : elle vaut **dès le pas 0** (`reglages.md` §3.11) |
| un document ouvert dans une piste qui joue déjà | la version qui en sort vaut à l'étape 1c du premier pas de cette piste pas encore commencé, relevé pour le rejeu |
| un réglage d'un module absent | gardé tel quel, signalé (`setting.module_absent_kept`, `reglages.md` §3.11), reprend effet si le module est ajouté (EX-18 de `pilotage`) |
| prise d'effet | au pas où la piste applique la version (`reglages.md` §3.10, étape 1c), relevé pour le rejeu |
| commandes | `scene.setting.set`, `scene.setting.clear`, `scene.setting.list` : classe `edit`, un pas par appel, à la frontière de la piste d'édition (§3.15) ; la nouvelle table part ensuite, comme une source préparée, vers la tâche de réglages |

### 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit

**Laissé à `assets.md` (P4)** : la disposition binaire, la lecture sans désérialisation, la
compression, le regroupement par cellule, les variantes par plateforme, le choix de garder ou non
les compositions très instanciées sous forme « cuite + surcharges ».

**Garanti** : tout document se réduit, par `resolve`, à une **forme résolue** que le cook consomme :

| Garantie | |
|----------|---|
| à plat | compositions, variantes, surcharges et inclusions appliquées ; identités finales (tirées ou dérivées) ; références d'entité en identités stables |
| à jour | toutes les valeurs à la version courante de leur type ; la version et l'empreinte de forme de chaque type utilisé sont listées, pour que le lecteur cuit vérifie qu'il a le même code (contraire de CL-24, le document « sans version ») |
| déterministe | même document et mêmes types : même forme, mêmes octets (cook adressé par contenu, `assets-registre-et-cook` EX-11, EX-13) |
| complet ou dit | ce qui n'est pas projetable (inconnu, invalide, trop récent) n'y est pas, et la liste en est rendue ; le cook décide d'échouer ou non |
| ses dépendances | documents inclus et instanciés ; types et modules utilisés ; table des réglages de scène |
| par objet | une empreinte de contenu (`ContentHash`) par objet résolu, pour un cook incrémental qui ne refait que ce qui a changé (`monde` Q-15) |

**Le format cuit se choisit par banc en P4** (seconde passe, DEC-154, T-DOC-7) : P1 ne garantit que
la forme résolue et son empreinte ; blocs bruts alignés, `rkyv`, `bitcode`, `wincode` et `postcard`
se départagent sur de vraies scènes résolues par `prep-cuisson-formats` (début de P4), et aucun
chiffre d'une autre machine ne ferme la porte avant.

