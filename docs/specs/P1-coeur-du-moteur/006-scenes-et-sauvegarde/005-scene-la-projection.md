# scene — 3.11 La projection … 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit (partie 1/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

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
L'app de référence) `[à mesurer : bench/cmp-scene-files, B9]`. Un chargement annulé rend ses réservations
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
groupes (un groupe est petit : un objet et son sous-arbre). L'app de référence borne la mise en place par un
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

