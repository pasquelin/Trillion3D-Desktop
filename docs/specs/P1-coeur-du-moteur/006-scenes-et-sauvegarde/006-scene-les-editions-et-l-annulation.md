# scene — 3.11 La projection … 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit (partie 2/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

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

