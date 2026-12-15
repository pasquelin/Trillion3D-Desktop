# ecs — 3.8 Les changements de structure différés (T-CPU-8, EX-19) … 3.11 Ce que coûte chaque opération chaude
Index : [ecs.md](../ecs.md)

### 3.8 Les changements de structure différés (T-CPU-8, EX-19)

Pendant les systèmes, aucun ne change la structure du monde : il **enregistre** ses
changements. Ils sont appliqués en lot par les nœuds d'application du pas (ci-dessous).

**Enregistrer.** Un système qui crée, détruit, ajoute ou retire déclare le paramètre
`DeferredWriter` (accès `Structural`, §3.9). Depuis DEC-136, sa déclaration peut dire **ce qu'il
touche** : les types qu'il crée, ajoute ou retire, et un filtre des entités qu'il peut détruire
(attribut `#[system(touches(A, B), destroys_with(C))]`, porté par le descripteur du système comme ses autres accès, §3.9) ; sans
cette précision, il compte comme touchant tous les types. Seule la portée `all` d'un monde qui
prédit s'en sert (§3.17.2) : dans un tel monde, L10 branche au nœud de plan un contrôle des
enregistrements (`RecordCheck`, §3.17.1) qui vérifie qu'un enregistrement reste dans ce que son
système a déclaré ; ailleurs, rien n'est branché et rien n'est lu. Sa tâche y écrit, sans aucune opération partagée :

- une suite d'enregistrements de taille fixe : `Create { pending }`, `Destroy { entity }`,
  `Add { target, key }`, `Remove { entity, key }`, `SetRef { entity, key, field, pending }`
  (ranger une entité en attente dans le champ d'une autre) ; basculer un commutateur n'en est
  pas un : c'est une écriture (§3.5) ;
- les **valeurs** à insérer, dans une file typée par type de composant, dans l'ordre
  d'enregistrement ;
- et les **arguments des commandes** que le système envoie (`frame.md` §3.7, tour d'accord,
  point 5), dans une file typée par commande (`FrameBuffer<C::Args>`), avec la même clé d'ordre :
  c'est le même paramètre qui les porte ; `CommandSender` de la première écriture de
  `commandes.md` n'est pas un second paramètre, c'est `DeferredWriter::send`.

**Où vivent ces tampons.** Dans le monde, et non dans l'état du système : les nœuds
d'application et la barrière de frontière (qui vide les commandes) doivent les atteindre, et
un nœud ne peut pas atteindre l'état d'un autre nœud. Le monde tient, par système qui déclare
`DeferredWriter` :

- une **voie par participant** de l'ordonnanceur (une voie est un tampon : enregistrements,
  et une cellule par type de valeur ou de commande, créée au premier usage) ; c'est un
  **rangement**, pas une réduction : l'ordre ne se lit jamais dans les voies ;
- une **sortie rangée par bloc** (`BlockOutput` de `ordonnanceur.md` §3.18) : une case par
  bloc du plan, où le lot qui traite ce bloc écrit où sont ses enregistrements (participant,
  début, fin, dans chaque file de la voie). Elle est rangée **dans le monde** (`WorldCells`),
  pas dans l'état du nœud du système, pour la même raison que les voies : le nœud de plan et le
  nœud de frontière du pas suivant doivent la lire.

Le nombre de voies suit le nombre de participants lu au démarrage ; une voie de plus est créée
(et comptée par C-2) quand la règle des workers en ajoute un, puis gardée. Une tâche emprunte
la voie de son participant en exclusif, sans attente (un participant ne fait qu'une tâche à la
fois) ; chaque file garde sa capacité (`FrameBuffer`, `recycle` à l'application). En régime
établi, enregistrer n'alloue rien.

**L'ordre d'application, fixé sans clé fournie par l'auteur : rang de bloc, jamais rang de
lot.** La clé d'un enregistrement est `(rang du système dans le graphe, rang du bloc dans le
plan du système, ligne dans le bloc, rang de l'enregistrement pour cette ligne)` — la clé que
`ordonnanceur.md` §3.18 écrit « rang du nœud, rang du bloc, rang dans la tâche ». La ligne est
celle que la tâche traitait quand elle a enregistré : le paramètre `DeferredWriter` ne s'obtient que
par la vue d'un bloc ou d'une ligne, qui la connaît ; un système à un seul élément (sans
requête) a un seul bloc et la ligne zéro. Le nœud de plan lit les cases de la sortie rangée
**dans l'ordre des blocs**, et dans chaque case les enregistrements dans l'ordre où la tâche
les a écrits : il n'y a **rien à trier ni à fusionner**. Une tâche écrit les enregistrements
d'un bloc dans l'ordre de ses lignes ; si elle s'en écarte (une boucle à rebours), sa case le
note et ce bloc se trie avant l'application (tri par paquets sur la clé, dans l'arène de
tâche).

**Les commandes qu'un système envoie, et ce que lit la frontière du pas suivant.**
`DeferredWriter::send::<C>(args)` range `args` dans la file de `C` de la voie du participant, et
note sa place dans la case du bloc en cours, comme un enregistrement de structure ; la clé est
la même (rang du système, rang de bloc, ligne dans le bloc, rang de l'enregistrement), donc les
commandes et les changements d'un même système gardent leur ordre relatif. Le point
d'application qui suit le système **ne touche pas** aux files de commandes : il rejoue la
structure et laisse les commandes en place. Au **nœud 1 du pas suivant** (frontière, exclusif),
`World::drain_sent_commands(sink)` parcourt les systèmes par rang, puis leurs cases dans l'ordre
des blocs, et pour chaque commande appelle la fonction de vidage monomorphisée de `C`, inscrite à
la déclaration de la commande (`commandes.md`), avec `&C::Args` : elle exécute la commande sur
`&mut World`, sans sérialisation et sans effacement de type par valeur. Puis les files se
vident sans rendre leur capacité. Une commande qu'un système n'a pas le droit d'envoyer (par
exemple `setting.*`, tour d'accord, point 5) est refusée **à la compilation** : la déclaration de
la commande porte une constante « envoyable par un système », et `send` la vérifie par une
assertion évaluée à la compilation (bloc `const`, stable depuis Rust 1.79) ; l'erreur montre la
règle et l'appel fautif, avec le type de la commande.
Ainsi toutes les commandes envoyées au pas k sont appliquées au nœud 1 du pas k+1, avant les
commandes des surfaces, dans un ordre qui ne dépend ni des workers ni du découpage.

**Invariance : le monde est le même quelle que soit la machine** (point A2). La clé ne
contient ni le worker, ni le rang du lot : le regroupement des blocs en lots, et qui prend
quel lot, ne changent pas l'ordre de lecture. Et le **rang de bloc** ne fait pas dépendre
l'ordre de la taille des blocs : le plan range ses blocs archétype par archétype (dans l'ordre
des archétypes de la requête), et dans un archétype dans l'ordre des lignes ; l'ordre
« (rang de bloc, ligne dans le bloc) » est donc exactement l'ordre « (rang de l'archétype,
ligne dans l'archétype) », quelle que soit la taille des blocs — seules les valeurs de la clé
changent, pas l'ordre qu'elle donne. Or :

- le rang du système vient du graphe, qui ne dépend que des déclarations (`ordonnanceur.md`
  §3.7 : l'ordre des conflits est l'ordre de déclaration) ;
- le rang des archétypes est leur ordre de création, et les lignes leur ordre dans
  l'archétype ; les deux ne dépendent que de la suite des changements appliqués, pas de la
  taille des blocs (un bloc n'est qu'un rangement des lignes) ;
- les handles des entités créées sont donnés à l'application, dans cet ordre (§3.3).

Donc la taille des blocs, le nombre de workers et le découpage en lots — trois valeurs qui
suivent la machine (DEC-105) — **ne changent pas le monde**. Deux limites, écrites :

1. Une **réduction en flottants** dont le résultat entre dans le monde (une somme sur toutes les
   lignes) dépend de l'ordre des additions. La sortie rangée par bloc de `ordonnanceur.md`
   suffit pour qu'elle ne dépende ni des workers ni des lots ; mais une somme « bloc par bloc,
   puis les blocs dans l'ordre » dépendrait encore de la **taille des blocs**, qui suit la
   machine (§3.5, DEC-105). Le monde fournit donc `ReduceInOrder`, une somme **par paires
   alignées sur le rang de ligne** : l'arbre des additions est fixé par les seuls rangs de
   ligne dans l'archétype (la ligne 2i s'ajoute à la ligne 2i+1, puis les paires deux à deux,
   et ainsi de suite ; une ligne absente ou filtrée laisse passer l'autre branche sans
   addition). Comme un bloc a un nombre de lignes en puissance de deux et commence à un
   multiple de ce nombre (§3.5), **chaque bloc calcule exactement un nœud de cet arbre** ; il
   l'écrit dans sa case de la sortie rangée ; le nœud suivant lit les cases dans l'ordre des
   blocs et finit l'arbre au-dessus, puis additionne les archétypes dans leur ordre. Le résultat
   est le même au bit près pour toute taille de bloc, tout nombre de workers, tout découpage.
   Deux gains de plus : l'erreur d'arrondi croît comme log₂ n au lieu de n (somme par paires) ;
   et l'addition de voisins se vectorise. **Mesuré** (Q-ECS11, §12) : le résultat est le même au
   bit près aux deux tailles de bloc extrêmes (16 et 256 Kio), à 1 et à 8 threads, sur 1 000 000
   et 4 000 000 de lignes ; écrit **niveau par niveau** (l'addition des voisins de chaque niveau,
   que le compilateur vectorise par un chargement désentrelacé et une addition verticale, `ld2.4s`
   puis `fadd.4s` ; l'addition par paires `faddp` n'apparaît pas, pour le même résultat ; code
   machine relu sur `c07be57` en Rust 1.99.1, pas sur le commit mesuré), il coûte
   0,115 à 0,137 ns par ligne sur un thread, **0,13 à 0,15 fois** la somme en suite (0,90 à 0,94 ns,
   qui ne se vectorise pas), au-delà du bruit ; écrit par moitiés récursives, 5,0 ns par ligne, et
   cette écriture est écartée. Erreur relative à la somme exacte : à 1 000 000 de lignes,
   2,3·10⁻⁷ pour les paires, contre 2,9·10⁻⁸ et 1,7·10⁻⁷ pour la somme en suite (selon la taille
   des blocs) : les paires n'y sont **pas** plus justes ; à 4 000 000, 7,5·10⁻⁷ contre 9,0·10⁻⁶
   et 1,0·10⁻⁵, douze fois mieux, sur une seule série de données. La somme en suite, elle, change
   avec la taille des blocs. `ReduceInOrder` est donc la somme par paires niveau par niveau : la
   seule des trois qui ne dépende pas des blocs, et la plus rapide ; pour la justesse, la mesure
   ne permet de dire que « du même ordre ou mieux », selon la taille.
   Il n'y a plus de taille de paquet à fixer (l'ancienne constante `REDUCTION_ROWS` disparaît).
   Une réduction de flottants écrite à la main dans un `WorkerLocal` de `ordonnanceur.md`
   n'a pas cette garantie et ne doit pas écrire dans le monde : le test d'invariance la trouve.
2. Les **mathématiques** d'une machine à l'autre : une même suite d'opérations donne le même
   résultat sur la même cible ; d'une architecture à l'autre, seulement avec la voie
   déterministe de `t3dd_math` (`math.deterministic`, `core.md`).

Test : la même suite de pas, avec deux tailles de bloc (la plus petite et la plus grande
admises) et à 1, 2, 3, 8 et 64 participants, donne la **même empreinte `layout`** à chaque pas
(§3.16, §12). L'empreinte `layout` ne dépend de rien de la machine : elle range les entités par
index, les composants par nom stable et les lignes par leur rang dans l'archétype ; elle ne lit
ni la taille des blocs, ni les clés de type, ni les adresses.

**Appliquer : trois nœuds, dans le graphe du pas** (forme R1, accordée avec
`ordonnanceur.md` et `frame.md`) :

1. **Plan** — nœud **exclusif** (une barrière : aucun autre nœud du pas ne tourne) : dans
   l'ordre de la clé, pour chaque enregistrement, l'archétype de destination (par l'arête
   gardée, §3.5), la ligne de destination, la suite des retraits par échange qu'il provoque, et
   les handles des entités en attente. Il produit, **pour chaque magasin concerné**, sa liste de
   déplacements (`FrameBuffer` rangé dans le monde, une cellule par magasin), avec pour chaque
   valeur à pousser sa voie d'origine ; et, pour la table des entités, la liste des nouvelles
   positions. Une entité créée puis détruite dans le même pas ne touche aucun magasin.
2. **Données** — **un nœud par magasin concerné**, en parallèle : chacun prend **son** magasin en
   exclusif (un emprunt sans attente) et les files de **son** type dans les voies, puis rejoue
   sa liste — déplacer une ligne d'une colonne à une autre (`<[T]>::get_disjoint_mut`), retirer
   par échange, pousser une valeur prise, dans l'ordre, dans la file de sa voie. Les références
   d'entités en attente que portent les valeurs sont remplacées au passage (réflexion, genre
   `entity_ref`). Comme chaque magasin rejoue la même suite d'échanges pour un archétype donné,
   les lignes restent alignées. Un nœud de magasin sans déplacement a un plan nul et ne coûte
   que l'appel de son plan. Le plan d'un nœud de magasin rend un bloc et, comme estimation de son
   coût, le **nombre de déplacements** (`WorkPlan { blocks: 1, rows: Some(déplacements) }`,
   accepté par `ordonnanceur.md` `13a337d`) : c'est l'ordonnanceur, seul à découper (A5), qui
   décide de réveiller des workers ou d'enchaîner les petits nœuds sur le même worker. Sa règle
   (`ordonnanceur.md` `0430d6e`, §3.20) : un nœud d'un seul bloc **n'est jamais coupé** ; des
   nœuds prêts ensemble sont enchaînés sans réveil tant que leur coût estimé (déplacements ×
   coût par ligne qu'il apprend sur cette machine) reste sous `task.wake_worth_ratio` fois le
   coût d'un réveil étalonné, et répartis au-delà. La
   première écriture de ce design avait un seuil à lui (`ecs.apply.parallel_min_moves`, 1 024
   « à mesurer ») ; il est retiré : un nombre mesuré sur une seule machine n'aurait rien dit des
   autres (DEC-105).
3. **Entités et journal** — nœud **exclusif** : nouvelles positions dans la table des entités,
   générations des destructions, index des identités stables, journal de structure, compteur
   de changements du monde.

Mass applique ses commandes en série sur le thread de jeu (`OBJ-F22`) ; ici, seuls les deux
nœuds exclusifs sont séquentiels, et ni l'un ni l'autre ne touche une donnée de composant. Le
coût de chaque nœud se mesure (`bench/ecs-structure`, banc annoncé).

**Visibilité (EX-19).** Un changement enregistré au pas k devient visible à tout nœud qui suit
le nœud « entités et journal » du pas k. Par défaut, le graphe d'un pas (`frame.md`) n'a qu'un
point d'application, après tous les systèmes : un changement est visible au pas k+1 et aux
réactions de la fin du pas k. Un graphe qui veut un point de plus en ajoute un : c'est la même
suite de trois nœuds.

**L'accès exclusif et ce qui reste au conducteur.** Un nœud exclusif reçoit `&mut World` :
l'entrée possédée du lot (`frame.md`), en exclusif. Comme les nœuds de systèmes tiennent la
possession partagée de `WorldCells` (§3.9), `&mut World` ne donne pas `Arc::get_mut` ; ses
méthodes prennent en exclusif, sans attente, chaque cellule qu'elles touchent (un magasin, une
voie, la table des entités) — ce qui réussit toujours à une barrière, puisque aucun autre
nœud ne tourne ; sinon elles rendent `EcsError::Busy`, un défaut d'ordonnancement nommé, jamais
une course. **Restent au lot de service**, entre deux lots de pas, sur les workers et jamais
sur le conducteur (`frame.md` §3.8, nœuds S1 à S6) : la création et la destruction d'un monde
(S2), l'allumage et l'extinction d'un module (S3 ; ils changent le graphe), `World::trim` (S5),
la liaison d'un graphe compilé, où se prennent les `StorageShare` (temps 2 : S6 pour une piste
qui tourne, S2 pour une piste qui naît, §3.9), et son installation (S6), le regel du registre des
types (P7).

**Accès immédiat.** Dans un nœud exclusif — la barrière de frontière (commandes), un système
`exclusive`, le chargement — `World::create_now`, `insert_now`, `destroy_now` changent la structure
tout de suite, sans tampon : rien d'autre ne tourne.

**Chargement en masse sous budget (EX-31, pour `scene.md` §3.11, §3.12).** Un `CreationBatch` se
remplit **hors de la frame** (travail de fond du chargeur), puis s'applique dans un nœud
exclusif qui tient le monde — le nœud de frontière (`frame.md` §3.7, 1e) ou un nœud du lot de
service (`frame.md` §3.8) —, en plusieurs pas si besoin. Ce qu'il porte :

- des **sections**, une par archétype : l'ensemble trié des types, et une **colonne détachée**
  par type (ci-dessous), remplie par copie de lignes ;
- les **handles** des entités, réservés d'avance en bloc (§3.3, `reserve_entities`), une par
  ligne de section ; ou, à défaut, des handles pris à l'application (un lot sans références
  entre ses objets) ;
- une **table des groupes** : chaque groupe est une suite de plages (section, première ligne,
  nombre de lignes), dans l'ordre où elles s'appliquent (parents avant enfants). Un groupe — un
  objet et son sous-arbre, ou un ensemble que la scène déclare — **ne se coupe jamais**.

**L'origine d'un lot** (DEC-136). Celui qui applique un lot dit d'où il vient
(`BatchOrigin`) :

- `Service { owner }` pour un service dont l'état vit hors du monde, `owner` étant le nom du
  module tel que l'annuaire le connaît (`ModuleName`, `t3dd_base`, `core.md` §4). C'est le cas
  des lots de la scène, qu'ils soient appliqués au nœud S4 du lot de service (un chargement) ou
  à l'étape (e) du nœud 1 de la frontière (les paquets de projection et les éditions venus d'une
  autre piste, `frame.md` §3.7) : `owner = scene` ;
- `World` pour un lot du jeu (un préfabriqué, une vague d'ennemis), rempli dans le pas à partir
  du monde ;
- `Cell { cell, version }` (troisième passe, DEC-195, T-MON-5) pour le contenu d'autorité d'une
  cellule de monde : une fonction pure de l'empreinte de la cellule et de son écart, entrée par un
  événement daté comme une commande, coupée par des comptes comme un lot `World`, rejouée par le
  retour en arrière **sans faire monter le plancher** (§3.22.2).

**L'origine passe par l'observateur de structure, pas par le journal** (seconde passe, remarque
R-b de la dernière relecture : la première écriture rangeait une entrée de journal sous
`#[cfg(feature = "rollback")]` dans le lot L5, un lot du socle, où aucun code d'option ne doit
vivre). `apply_creation_batch` appelle déjà, à sa fin, les observateurs de structure inscrits à la
création du monde (point d'extension de L3, §14) ; il leur passe désormais **d'où vient
l'application** : `AppliedFrom::StepPoint` pour un point d'application du pas,
`AppliedFrom::Batch { origin, births }` pour un lot (son `BatchOrigin` et la plage des naissances
qu'il couvre, deux entiers). L5 ne range rien de plus et ne connaît aucune option : sans observateur
inscrit, l'appel parcourt une liste vide ; le journal de structure garde sa forme de 16 octets par
enregistrement, sans champ d'origine. C'est l'observateur du retour en arrière, inscrit par L10
sous l'option `rollback` (son seul code), qui garde **une entrée par application de lot** dans ses
segments et fait monter le plancher pour un lot `Service` (§3.17.2). Un jeu solo livré n'a donc ni
l'entrée ni son code ; l'argument `origin` reste dans la signature, pour la coupe ci-dessous. Tests
`batch_origin_reaches_observer` (L5 : un observateur de test reçoit l'origine et la plage de
chaque lot, et rien pour un point d'application ordinaire ; la crate compile et passe ses tests de
L5 sans l'option) et `rollback_never_crosses_a_service_batch` (L10, inchangé).

**Application, et où un lot se coupe.** `World::apply_creation_batch(&mut batch, origin)`
applique des groupes entiers jusqu'à sa borne, et rend où il s'est arrêté ; la borne dépend de
l'origine :

- un lot `World` se coupe **par des comptes, jamais par l'horloge, dans tout monde** : au plus
  `ecs.apply.world_batch_rows_per_step` lignes et au plus `ecs.apply.world_batch_bytes_per_step`
  octets copiés par pas (lignes × taille des types du lot, connue sans la machine), la plus petite
  des deux bornes s'appliquant (§9) : le compte de lignes borne le travail par entité, celui
  d'octets les lignes lourdes (une ligne de plusieurs centaines d'octets).
  **Ce qui le surveille, sans changer la coupe** : chaque application mesure sa durée ; si elle
  dépasse `ecs.apply.batch_budget_fraction` du pas, elle est comptée (`world_batch_over_budget`
  dans `world.status`) et un avertissement le dit (`ecs.world_batch_over_budget`, avec le lot,
  la durée et les deux bornes), pour que l'auteur règle ses bornes ; la coupe, elle, ne dépend
  jamais de cette mesure. Couper à l'horloge ferait couper
  au gré de la machine et du worker : deux mondes d'une paire couperaient à des pas différents,
  un rejeu sur une autre machine aussi (PIL-8, `same_world_any_machine`) ; ne pas couper du tout
  ferait déborder le pas d'une vague de 10⁵ entités (D4, D15). Le réglage est de famille
  `simulation` (donc par piste, imposé au miroir d'une paire, `reglages.md` §3.17) et **ne se
  calcule pas d'après la machine** : c'est une propriété du jeu, comme sa cadence, et la même
  valeur doit donner les mêmes coupes partout (DEC-148). Test `world_batch_cut_by_rows` (L5) ;
- un lot `Service` se coupe au **budget d'horloge** (une lecture d'horloge par groupe) : une
  **fraction de la durée nominale du pas** (`ecs.apply.batch_budget_fraction`, `frame.md` donne
  la durée), jamais une durée fixe. Ses coupes n'ont pas à être les mêmes partout : il n'est
  jamais rejoué, et le plancher du retour monte à lui (§3.17.2).

Un groupe plus gros que la borne s'applique entier, seul dans son pas, et se compte
(`ecs.apply.oversized_groups`, dans `world.status`) : la scène, ou le jeu, sait ainsi qu'il doit
couper ses groupes autrement. Pour chaque plage, les lignes
sont **déplacées** des colonnes détachées vers les blocs de l'archétype (une copie de tranche
par type, sans conversion par valeur) ; les entités reçoivent leur place dans la table, le
journal de structure et la table de hiérarchie sont tenus comme à un point d'application ; les
lignes sont marquées ajoutées. L'ordre de mise en place et ce qui se voit pendant le chargement
sont à `scene.md`.

**La colonne détachée** (`scene.md` attente 1). Une colonne typée d'un type de composant, **hors
de tout archétype**, créée depuis la déclaration du composant (`ComponentDecl::detached`, comme
`erased` crée un magasin), derrière le trait `DetachedColumn` : pousser une valeur depuis
`&dyn Reflect` (conversion vérifiée, bornes vérifiées), lire et écrire une ligne par la
réflexion, retirer par échange, **copier des lignes** vers une autre colonne détachée du même
type (dont celles d'un `CreationBatch`). Le document de la scène y range les valeurs de ses objets :
une allocation par colonne, pas par valeur, et aucune conversion par valeur à la projection. La
copie est monomorphisée par type (une copie de tranche pour un type `Copy`, `clone` ligne à ligne
sinon) ; c'est pourquoi la dérivation exige `Clone` pour un composant de rôle `authored`
(`scene.md` attente 7), avec un message lisible (`#[diagnostic::on_unimplemented]`). Un
composant `runtime` ou `derived` a aussi sa colonne détachée (un jeu peut charger en masse ses
propres composants), mais sans `Clone` exigé : on y pousse et on en déplace, et sa copie rend
`EcsError::NotCopyable`.

### 3.9 Les systèmes, leurs accès, et l'accès au monde depuis les tâches

**Déclarer un système.** Un système est une fonction annotée par `#[system]` ; ses paramètres
sont de vrais types du moteur : `Query<'w, D, F>`, `ResourceRead<T>`, `ResourceWrite<T>`, `DeferredWriter`,
`EventInbox<E>`, `EventOutbox<E>`, `WakeAt`, ou une structure qui dérive `SystemNeeds` (un
regroupement de paramètres). La macro ne lit pas la signature pour en deviner les accès :
elle génère un appel au trait `SystemNeed` de chaque paramètre, qui écrit ses accès dans la
déclaration quand le système est **construit** (au démarrage du module, hors frame). La
déclaration :

| Champ | Sens |
|-------|------|
| `name`, `module` | nom stable `module.system` (`physics.integrate`), module propriétaire |
| `accesses` | liste de `(AccessKey, Read \| Write)` : un type de composant, une ressource, un type d'événement ; plus `Structural` s'il enregistre des changements différés |
| `activation` | sur changement (défaut), à chaque pas, à une échéance, `always` (§3.6) |
| `exclusive` | vrai s'il lui faut `&mut World` : il devient un nœud exclusif, une barrière dans le graphe |
| `order` | contraintes d'ordre déclarées (`after`, `before`, par nom ou par ensemble nommé : un ensemble nommé est un module, `frame.md` amendement 13 point 88) |
| `phase` | la phase de frame où il tourne — noms et sens fixés par `frame.md` |
| `family` (seconde passe) | la famille à cadence et à budget dont il est membre (`#[system(family = "npc_decide")]`), ou aucune ; la famille, sa cadence et son budget sont déclarés par le module auprès de `frame.md` (`SystemFamily`, §3.16, point 9). Un nom de famille est un **`NameKey`** de `core.md` (`SystemFamily.name`, `frame.md` §4) : **un seul segment**, grammaire `[a-z][a-z0-9_]*`, de 1 à 31 octets, sans point (`npc_decide`, jamais `npc.decide`) ; il devient le segment `<famille>` de la seule clé de budget, `frame.family.<famille>.budget_permille` (`frame.md` §9). La dérivation vérifie le texte de l'attribut avec la même grammaire, dès la compilation, et son message cite le code du socle `base.name_key_invalid` ; un nom déjà pris par une autre famille est refusé par `frame.md` à la déclaration (`frame.family_duplicate`, `frame-L3`), pas ici |

**Un système d'une famille à cadence et à budget** (seconde passe, `frame.md` §3.16, point 9 ;
études des PNJ, de la physique et de l'animation). La décision des PNJ, la recherche du « motion
matching » ne tournent pas à chaque pas, ou pas en entier ; les sous-pas de physique tournent plusieurs
fois par pas. Ce que le monde
en porte, et rien de plus : le gabarit du pas (`frame-L3`) tient la porte de cadence, le régulateur
et le relevé du quota.

- **L'attribut** `#[system(family = "…")]` remplit le champ `family` de la déclaration. Un système
  `exclusive` ne peut pas en être (`ecs.family_on_exclusive`, refus à la construction : un nœud
  exclusif est une barrière, il ne se découpe pas en quota). Un système hors famille ne change pas :
  le champ vaut `None`, et rien n'est lu de plus.
- **La porte, au plan, en une comparaison.** Le trait `SystemNeed` reçoit une méthode `gate`, vraie
  par défaut ; le paramètre `StepQuota` de `frame.md` la donne : faux hors de la cadence de la
  famille, ou si le quota du pas vaut zéro. Le plan l'appelle **avant** de comparer les versions et
  rend alors zéro bloc ; le nœud ne coûte qu'une lecture par pas (test `family_gate_plans_zero`).
- **Le budget n'a qu'un nom** : `frame.family.<famille>.budget_permille`, déclaré par `frame.md`, avec son défaut posé par le module de la famille. Aucun réglage de ce design, ni d'un module (`anim.*`, `npc.*`…), ne redéclare un budget de famille (`reglages.md` §3.18).
- **Le quota, une donnée relevée.** `StepQuota` dit combien d'unités le système sert à ce pas ; il est
  posé par le gabarit avant les nœuds de la famille, à partir de la valeur **relevée** du pas (le rejeu
  la réimpose, `frame.md` §3.11), jamais d'une mesure faite pendant le pas. Le corps sert les
  lignes dans l'ordre du parcours de la requête, qui ne dépend ni des blocs ni de la machine (§3.8),
  à partir d'un **curseur** rangé dans une ressource du module ; la ressource est `predicted` quand
  les systèmes de la famille le sont, donc un retour en arrière la remet (§3.17.2). Le curseur est un
  rang dans cet ordre ; une création ou une destruction le décale de la même façon sur toute machine,
  si bien que le rejeu sert les mêmes lignes. Ce qui ne tient pas dans le quota attend le pas suivant.
- **La phase d'une entité** (étaler une cadence « un pas sur n » sur toutes les entités) est l'une des
  deux formes qu'offre déjà le monde, au choix du module : une **clé de groupe** (§3.19), si
  l'archétype n'en porte pas d'autre, pour que le parcours ne lise que le groupe dû ; sinon une
  colonne dense d'un octet, tirée à la naissance par `t3dd_math::draw` (paramètre `Random` : clé de
  l'entité, pas de naissance, rang de la famille ; §3.17.1), comparée ligne par ligne. Les deux donnent les mêmes lignes ; B4
  (`prep-ecs-groupes`) dit laquelle coûte le moins.
- **Plusieurs passages dans un pas** (`FamilyCadence::SubSteps(n)`, `frame.md` §3.16, point 9 ;
  T-PHY-2 ; `OneIn` et `SubSteps` prennent tous deux un `NonZeroU32`). L'exemple est la physique :
  `physics_solve`, à `SubSteps(4)` pour une pile instable, un sous-pas par défaut. Le gabarit du pas
  joue les nœuds de la famille **n fois de suite** dans le pas, chaque passage sur `dt / n`, dans le
  même ordre à chaque passage ; `n` est un réglage du module (sa valeur et sa borne), lu à la frontière
  du pas et relevé quand il change, donc rejoué tel quel. Ce que le monde en dit, sans rien de plus :
  la porte est vraie à chaque passage ; la durée qu'un système lit est celle que `frame.md` lui donne
  pour ce passage, il ne divise rien lui-même ; un passage voit les écritures de composants du passage
  précédent (elles sont immédiates, et la version de type avance, §3.6) ; les **changements de
  structure** enregistrés pendant les passages s'appliquent une seule fois, au point d'application qui
  suit le dernier passage, dans l'ordre (rang du passage, puis la clé habituelle, §3.8), donc dans un
  ordre total qui ne dépend pas de la machine ; une entité créée au passage k n'est visible qu'après
  ce point, comme pour tout système. Les sous-pas **par îlot** restent à la physique, à l'intérieur
  d'un passage (P5). Tests : `family_substeps_run_n_times` (`frame-L3`), et ici
  `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6).
- **Prédiction.** Une famille dont les systèmes sont `predicted` reçoit un quota fixe ou celui de
  l'autorité (`frame.md` §3.16) : le monde ne voit qu'un `StepQuota`, d'où qu'il vienne.

Tests (L6) : `family_gate_plans_zero`, `family_on_exclusive_refused`,
`family_cursor_rolls_back_with_world` (sous l'option `rollback`, à L10),
`family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`,
`substep_structural_changes_apply_in_pass_order`.

**Ce que donne l'accès `Structural`** (contestation B8). Il **s'ajoute** aux autres accès du
système, il ne les remplace pas : un système qui crée ou détruit lit et écrit, pendant son
exécution, les composants et ressources qu'il déclare, comme tout système. Ce qu'il donne en
plus : le droit d'écrire dans ses voies de changements différés (§3.8). Ce qu'il ne donne
pas : changer la structure pendant l'exécution, ni voir ses propres changements avant le point
d'application (une entité en attente n'a pas de composants lisibles). Deux systèmes
`Structural` ne sont pas en conflit entre eux (chacun a ses voies) ; tous passent avant le
nœud de plan qui les suit.

**Le nœud généré.** La macro génère un nœud concret pour l'ordonnanceur (`FrameTask`) : son
étape « plan » compare les versions de ses types lus (§3.6) et rend le nombre de blocs à traiter,
ou zéro ; son étape « run » emprunte ses magasins, les convertit de `dyn ErasedStore` vers le
type concret (une comparaison d'identifiant de type par magasin et par tâche, pas par ligne),
et exécute le corps sur sa plage de blocs. Le nœud **tient sa part du stockage**
(`Option<StorageShare>`), vide à la compilation et remplie **à la liaison** du graphe, dans le lot
de service, hors d'un pas (ci-dessous) : aucune tâche ne la copie, la boucle des workers ne
connaît pas le monde (`ordonnanceur.md` §3.7, §3.8).

**Qui découpe : l'ordonnanceur seul.** Le plan rend `k` blocs ; l'ordonnanceur en fait une
plage qu'il coupe à la demande (§3.5). Ce design n'a **aucun** réglage de taille ou de nombre de
lots (le réglage `ecs.parallel.*` de la première passe a disparu) et ne connaît pas de taille
minimale de lot : un bloc est déjà taillé pour le cache (§3.5), et rien dans le monde ne dit
combien de blocs valent la peine d'être volés. Ce qu'il sait et peut donner, sans l'exiger :
le **nombre de lignes occupées** du plan (les derniers blocs d'un archétype sont partiels), qui
estime le coût d'un bloc mieux que leur nombre seul ; l'ordonnanceur s'en sert ou non pour son
`task.min_blocks_per_batch` : `WorkPlan { blocks, rows: Option<u32> }`, accepté par
`ordonnanceur.md` (`13a337d`).

**Réduire en parallèle : ce que l'auteur peut utiliser, et ce que le socle utilise.** Le contrat
de `ordonnanceur.md` §3.18 entre dans la documentation de `Query` et de `ReduceInOrder` :
`WorkerLocal<T>` ne porte qu'une réduction **exacte** — somme, minimum, maximum d'entiers ;
et, ou, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) — ; tout le
reste (somme de flottants, liste ordonnée, premier trouvé, tampon de sortie) passe par la
**sortie rangée par bloc** (`BlockOutput<T>`), lue dans l'ordre des blocs ; et une somme de
flottants qui entre dans le monde passe par `ReduceInOrder` (§3.8), qui s'appuie sur elle. Les
nœuds du socle :

| Nœud | Ce qu'il produit en parallèle | Par quoi |
|------|-------------------------------|----------|
| systèmes `Structural` | leurs enregistrements différés et arguments de commandes | voies par participant (rangement) + `BlockOutput` (où sont les enregistrements de chaque bloc) : l'ordre vient des cases (§3.8) |
| propagation du placement (§3.12) | le placement global, écrit en place dans les blocs ; la liste des arbres sales à reprendre au niveau suivant ; le nombre de lignes recalculées | la liste : `BlockOutput` (une case par bloc de la table de hiérarchie, lue dans l'ordre) ; le nombre : `WorkerLocal<u64>` (somme d'entiers) |
| extraction vers le rendu (`frame.md` §3.9, nœud 9 ; nœud de `frame.md`, pas de ce design) | les enregistrements des lignes marquées de chaque bloc | le `BlockOutput` du nœud de publication, une case par bloc ; le bilan échange chaque case contre une voie de l'emplacement de frame, dans l'ordre des blocs : rien à compter d'avance, rien à additionner (la somme préfixe de la passe précédente disparaît) |
| bilan du pas | « le pas a-t-il écrit ? », la plus proche échéance (`WakeAt`) | **ni l'un ni l'autre** : le bilan est un nœud exclusif qui appelle `World::written_in` (§3.6) et lit la file des échéances, ressource du monde ; s'il faut un jour un minimum calculé en parallèle, c'est un minimum d'entiers (numéro de pas) par `WorkerLocal` |
| statistiques de nœud (lignes vues, blocs sautés) | compteurs | `WorkerLocal<u64>` |

**Écrire un système, vu par l'auteur d'un jeu** (contestation B9). Parce que les paramètres sont
de vrais types et que les accès passent par un trait, et non par la lecture du texte :

| Situation | Ce qui arrive |
|-----------|---------------|
| un alias de type (`type Movers<'w> = Query<'w, (&'w mut Placement, &'w Velocity)>;`) | accepté : le compilateur résout l'alias, le trait donne les accès (essai C, §10) |
| une fonction auxiliaire qui reçoit une requête | elle prend `&mut Query<'_, (&mut Placement, &Velocity)>`, un type nommable (essai C) |
| un regroupement de paramètres réutilisé par plusieurs systèmes | `#[derive(SystemNeeds)] struct Steering<'w> { … }`, utilisable comme un paramètre |
| un paramètre qui n'en est pas un, ou un type qui n'est pas un composant | erreur de compilation lisible, écrite par `#[diagnostic::on_unimplemented]` (stable depuis Rust 1.78) sur `Component`, `RowAccess` et `SystemNeed` : « `u32` is not a system parameter », avec la liste de ce qui l'est (essai C) |
| deux accès contradictoires dans un même système (`&mut A` et `&A`) | refusé à la construction du système, avec les deux paramètres nommés |
| l'aide de l'éditeur de code | complétion et types normaux : les paramètres sont des types, la macro n'en invente aucun ; le corps du système est une fonction ordinaire |
| tester un système seul, sans ordonnanceur | `World::run_system_alone(&decl)` exécute « plan » puis « run » sur toutes les plages, l'une après l'autre, sur le thread du test, puis `World::write_queued_now()` applique les trois nœuds d'application en série ; le résultat est le même que dans le graphe (invariance, §3.8). `TestWorld` crée un monde avec les seuls types déclarés par le test |

Ce que cela coûte à la compilation : des implémentations de `RowAccess` pour les n-uplets
**jusqu'à 8 éléments**, et rien d'autre de générique sur des n-uplets (un trait, une macro
déclarative de quatre lignes) ; `SystemNeed` n'a pas d'implémentation sur des n-uplets.
`bevy_ecs` 0.20.1 en génère jusqu'à 16 éléments, sur 18 sites (§6.6). Le coût se lit sur le
banc annoncé `bench/macros-expansion`.

**Qui fait quoi** — direction R1 de l'agent qui conduit le chantier, acceptée par
`ordonnanceur.md` (§3.7, §3.8) ; la suite des barrières d'un pas est celle de `frame.md` §3.7
(tour d'accord, point 1 ; §5 ici) :

| Rôle | Qui |
|------|-----|
| déclarer les accès d'un système, et dire si deux déclarations se contredisent (`conflicts`) | ce design (`t3dd_ecs`) |
| fixer les étapes d'un pas et leur ordre (frontière ▪ → lectures de la frontière → systèmes de `simulate` → plan ▪ → nœuds de magasins → entités et journal ▪ → phase `react` → son point d'application : plan ▪, magasins, entités et journal ▪ → publication → bilan ▪ ; `frame.md` §3.7) et les phases | `frame.md` |
| construire le graphe à partir des conflits et des contraintes d'ordre (à défaut : l'ordre de déclaration), découper chaque nœud en lots, exécuter, offrir le **nœud exclusif** | `ordonnanceur.md` |
| fournir les nœuds : systèmes, plan, magasins, entités et journal ; l'accès au monde depuis les tâches | ce design |

**Atteindre le monde depuis une tâche, en Rust sûr : deux formes, un même stockage.**
`ordonnanceur.md` fixe une règle : ses tâches sont `'static` et il n'offre **pas de portée** de
tâches qui empruntent, parce qu'une portée sur des workers persistants ne s'écrit qu'avec
`unsafe`, ou avec une bibliothèque qu'il écarte (`rayon-core`). Ce design a été essayé dans les
deux formes (§10, essais A et B) ; le stockage, la détection de changement, l'ordre et
l'application des changements différés sont **les mêmes** dans les deux :

| | **Forme B — emprunts vérifiés à l'exécution, sans attente (retenue)** | Forme A — partage du monde par étape, vérifié par le compilateur |
|---|---|---|
| ce que la tâche reçoit | un rang de plage ; elle atteint le monde par la part de stockage (`StorageShare`, ci-dessous) que **son nœud** a prise une fois, à la liaison du graphe — de l'infrastructure, une par monde, pas une donnée de jeu : aucune entité, aucun composant, aucune ressource ne tient un `Arc` (D1) | une vue `&mut` ou `&` de ses magasins, découpée au début de l'étape, dans une portée |
| ce qui est vérifié, et quand | à la **construction du graphe** : deux systèmes en conflit ne tournent jamais ensemble ; à l'**exécution**, chaque emprunt est contrôlé (un compteur atomique par magasin, un par bloc) et **n'attend jamais** : un emprunt en conflit — qui ne peut venir que d'un défaut de déclaration — rend `task.access_conflict` avec les deux noms. C'est aussi la vérification des accès non déclarés que demande `core-boucle-de-frame.md` (EX-13), dans tous les builds | à la **compilation** (E0499, E0597) |
| granularité | magasin en lecture partagée pendant les systèmes ; **bloc** en écriture exclusive ou en lecture partagée ; les nœuds de magasin prennent leur magasin en exclusif, puis ses blocs par `get_mut`, sans opération atomique | magasin |
| coût | deux opérations atomiques par magasin et par tâche, deux par bloc et par colonne touchés ; la ligne du compteur d'un magasin est partagée par les tâches qui touchent ce type : un échange de ligne de cache par tâche, pas par ligne. Visé : aucun coût lisible (DEC-130 retire le seuil de 1 % de la demande : la prise du magasin passe au nœud dès que la forme B coûte quelque chose au-delà du bruit) ; mesuré par le banc préparatoire (Q-ECS10, §12), **dans le bruit partout**, sur une machine dont le bruit (10 à 50 % du temps de la boucle) dépasse de loin ce qu'on cherche à lire : à la taille de bloc retenue (64 Kio), la forme B coûte 1,025 fois le témoin sans cellules sur un thread ; sur 4 000 000 d'entités, les emprunts seuls pèsent au plus 0,6 % de la boucle, de 1 à 8 threads ; sur 1 000 000, de −2,3 à +2,1 %, dans le bruit ; à 16 Kio, 5 à 10 % (médianes). La forme B reste, option en place (question 7, DEC-130), remesurée au second tour puis sur le banc « emprunts » de `ordonnanceur.md` `[à mesurer : second tour de prep-ecs, Q-ECS10 ; bench/ordonnanceur, emprunts]` | aucune opération atomique |
| ce qu'il faut à l'ordonnanceur | des tâches `'static` (son modèle) et un nœud exclusif : **fournis** (`ordonnanceur.md` §3.7, §3.8) | une portée qui laisse emprunter, sans allocation par tâche : **non offerte en P1** |
| bibliothèque | `atomic_refcell` 0.1.14 (Apache-2.0 OR MIT, aucune dépendance, dépôt de Mozilla), dont la clé de `[workspace.dependencies]` est écrite par la passe `core-L0b`, une seule fois (`core.md` §14, `P1-lots.md`) | aucune |

**À trancher par la mesure (TM-E5, §13) : la forme B et la prise du magasin.** *Défaut pris en
attendant* : la forme B, l'emprunt du magasin pris une fois par nœud (`ecs.borrow.per_task` = faux),
la forme par tâche écrite en repli. *Bancs* : le second tour de `prep-ecs` (Q-ECS10, série de nuit),
`prep-ecs-contention` (fiche écrite, banc pas écrit), puis le banc « emprunts » de
`bench/ordonnanceur` (`ordonnanceur-L6`). *Règle* : DEC-103, DEC-130 : une autre forme n'est prise que
si elle gagne au-delà du bruit ; dans le bruit, la forme B par nœud reste. Changer de forme est un
changement de valeur du réglage de build `ecs.borrow.per_task` ; la forme A attend une portée de
l'ordonnanceur, que P1 n'offre pas.

**La part de stockage, et ce qui la tient en laisse** (D1, `07-conventions-rust.md`). Sous la
forme B, le stockage d'un monde (`WorldCells`) est tenu en possession partagée (`Arc`) : par le
monde, et par chaque nœud qui en a besoin. C'est de l'infrastructure, pas une donnée de jeu ; et
l'`Arc` n'est pas là pour faire taire le vérificateur d'emprunts : il est là parce que les tâches
de l'ordonnanceur sont `'static` et qu'en Rust sûr on ne peut pas leur **prêter** le monde (le
prêt demanderait une portée, que l'ordonnanceur n'offre pas sans `unsafe`, §3.9 ci-dessus). Les
emprunts eux-mêmes restent vérifiés, à chaque prise. Ce qui le borne :

- **une seule `WorldCells` par monde**, créée avec lui, rendue avec lui ;
- elle ne sort de `t3dd_ecs` que sous la forme d'une **`StorageShare`** : un type opaque, **sans
  `Clone`**, qui n'expose que les emprunts contrôlés (magasins, blocs, ressources) et jamais
  l'`Arc` ; `World::cells` de la passe précédente n'est plus public ;
- Une part se prend au temps 2 de la suite des graphes de `ordonnanceur.md` §3.7 — compilé,
  **lié**, installé : dans le lot de service, hors d'un pas, le nœud qui lie (S6 pour une piste
  qui tourne, S2 pour une piste qui naît) obtient une `StorageBinding` par
  `World::storage_binding()` et la passe à `CompiledGraph::bind` ; chaque nœud qui atteint le
  stockage la retrouve dans son `FrameTask::bind` et y prend sa part par
  `StorageBinding::share()`. C'est là, et seulement là, que les parts se prennent.
- **Les trois temps, vus du monde.** *Compilé* : hors de la frame, par un travail de fond, sans
  le monde ; chaque nœud de ce design tient sa part dans une `Option<StorageShare>`, **vide**
  jusqu'à la liaison. *Lié* : `World::storage_binding(&self) -> Result<StorageBinding,
  EcsError>` rend `EcsError::ShareInStep` dans un pas (le monde sait s'il est dans un pas : le
  nœud 1 l'ouvre en posant la base de versions à son étape (f), le bilan le ferme en appelant
  `written_in` ; une exécution qui finit avant son bilan ne le laisse jamais ouvert : une pause se
  décide au nœud 1 avant l'étape (f), et une faute (`RunOutcome::Failed`) fait appeler
  `World::abandon_step()` par le port de fin de `frame.md` (§3.7), sur le worker qui finit
  l'exécution, avant que le monde revienne au conducteur ; amendement du 2026-11-19) ;
  `ordonnanceur.md` passe la `StorageBinding` à chaque `bind` sous la forme `&mut dyn Any`, que
  le nœud reconvertit par `downcast_mut::<StorageBinding>()`, puis il appelle
  `StorageBinding::share(&mut self) -> StorageShare` et range la part dans sa place. *Installé* :
  un graphe non lié ne s'installe pas (`BoundGraph` de `t3dd_tasks`), donc un nœud qui tourne
  trouve **toujours** sa part : la lecture de l'`Option` est une comparaison toujours vraie, sur
  une donnée déjà dans la ligne du nœud ; si elle était fausse, la tâche ne fait rien et rend le
  défaut nommé `task.node_unbound` de `ordonnanceur.md`, jamais une attente ni un accès.
- **L'identité d'un monde se réserve avant lui.** Un graphe est compilé pour un monde précis,
  et une piste qui naît voit ses deux premiers graphes compilés **avant** que le nœud S2 crée son
  monde (`ordonnanceur.md` §3.7, `frame.md` §3.8). Donc :
  - `WorldId::reserve() -> ReservedWorldId` réserve une identité, **hors de tout monde, sans
    attente** : une seule opération atomique sur un compteur de 64 bits du processus
    (`fetch_add`, ordre relâché), qui commence à 1 sans code avant `main`. Le compteur n'est pas
    une donnée de jeu et n'est lu sur aucun chemin chaud ; étant celui du processus, deux moteurs
    d'un même processus ont aussi des identités distinctes, donc un graphe ne se lie jamais au
    monde d'un autre moteur ;
  - `ReservedWorldId` n'est ni `Clone` ni `Copy` ; `ReservedWorldId::id(&self) -> WorldId`
    donne l'identité (`Copy`, 8 octets) que la compilation passe à chaque nœud
    (`SystemSetup::world`, `apply_nodes(world: WorldId, point)`) ;
  - `World::with_reserved_id(id: ReservedWorldId, types, rules) -> Result<World, EcsError>`
    crée le monde avec cette identité en **consommant** la réservation : une identité ne sert
    qu'à un monde, et c'est le compilateur qui le garantit. `World::new(types, rules)` est
    `with_reserved_id(WorldId::reserve(), …)` ;
  - une identité réservée qui ne sert jamais (piste abandonnée avant S2) **n'a rien à rendre** :
    elle n'occupe rien, et le compteur de 64 bits ne revient jamais sur une valeur (2⁶⁴
    réservations) ; elle est simplement sautée ;
  - la suite pour une piste qui naît : le travail de fond qui la prépare réserve l'identité,
    compile ses deux graphes pour `id()`, puis remet la réservation au lot de service, où S2 crée
    le monde par `with_reserved_id` et lie les graphes ; la comparaison ci-dessous tient alors
    telle quelle, pour une piste qui naît comme pour une piste qui tourne.
- **Si la conversion échoue** (la valeur passée n'est pas une `StorageBinding`, ou une liaison
  d'un autre monde que celui du graphe — la `StorageBinding` porte le `WorldId` de son monde, que
  le nœud compare au `WorldId` qu'il a reçu à la compilation) : le nœud rend `BindError` avec le code
  `ecs.bind_wrong_value` ; `ordonnanceur.md` refuse le graphe entier (`BindRefused`, journal
  `task.bind_failed` avec le nom du nœud) et le rend pour un nouvel essai au service suivant ;
  aucun nœud du graphe ne garde de part (elles sont rendues avec le graphe refusé).
- **`StorageBinding`** est `'static`, **sans `Clone`**, et ne vit que le temps de la liaison :
  S6 ou S2 la crée, lie, puis la rend. Elle tient la possession privée du stockage sans
  l'exposer. Pour que les parts ne se prennent jamais dans un pas, le monde **refuse d'ouvrir un
  pas** tant qu'une `StorageBinding` vit encore : le nœud 1 rend alors une faute nommée
  (`ecs.binding_open`), le pas n'est pas joué ni ouvert (rien n'est à refermer), et le monde revient au conducteur avec la faute
  (une liaison oubliée est un défaut de construction, jamais une course).
- **`World::share_storage` disparaît de l'API publique** : la seule voie vers une part est
  `StorageBinding::share`, qui se sert d'une fonction interne à la crate.
- `world.status` compte les parts vivantes (`storage_shares`) et dit si une `StorageBinding` est
  ouverte (`storage_binding_open`, 0 ou 1) ; les parts retombent à zéro quand le graphe d'une
  piste est retiré.
- Tests nommés : `storage_binding_refused_in_step` (une `StorageBinding` demandée dans un nœud
  exclusif d'un pas rend `ShareInStep` ; lot L4, avec `written_in`, qui ouvre et ferme le pas) ;
  `step_refused_while_binding_open` (lot L4) ; `one_share_per_bound_node` (lier un graphe de
  nœuds qui atteignent le stockage et d'autres qui n'y touchent pas : exactement une part par
  nœud du premier genre, `storage_shares` le montre ; lot L6) ;
  `bind_wrong_value_refuses_graph` (lot L6) ; `storage_shares_released_with_graph` (retirer le
  graphe rend toutes les parts ; lot L6) ; `storage_share_is_not_clone` et
  `storage_binding_is_not_clone` (tests de compilation refusée ; lot L3).

Ce cas — un comptage de références d'infrastructure, imposé par des tâches `'static` — est
admis par la règle depuis DEC-115 (`07-conventions-rust.md`, « Données et mémoire ») : la
règle reste entière pour les données de jeu, et l'exception vaut pour l'infrastructure d'un
monde à trois conditions, que ce qui précède tient — **une par monde** (`WorldCells`),
**prise hors d'une image** (à la liaison, dans le lot de service ; refusée dans un pas),
**visible par commande** (`world.status` : `storage_shares`, `storage_binding_open`).

**Retenue : la forme B**, parce qu'elle tient avec un ordonnanceur qui possède ses boucles,
ses bandes de priorité et ses classes de qualité de service, sans `unsafe` et sans
bibliothèque de portée ; son coût est borné et mesuré. **La forme A reste ouverte** : si une
portée sûre et sans allocation devient possible, le passage ne touche que le code généré par
`#[system]` et l'intérieur de `stage` ; rien dans les systèmes écrits par l'auteur.

**L'emprunt du magasin, une fois par nœud** (seconde passe, T-ECS-1, `etude-p1-ecs.md` R1). Dans
la forme B telle qu'écrite, chaque tâche d'un nœud prend puis rend l'emprunt partagé de chaque
magasin qu'elle touche : deux écritures atomiques par tâche sur la ligne du compteur du magasin,
que toutes les tâches du nœud se disputent. Sur 12 fils, le banc préparatoire ne l'a pas lu
(Q-ECS10, dans le bruit) ; sur 96 ou 192 fils, c'est une ligne qui voyage sans cesse, et la machine
de mesure ne peut pas le montrer (DEC-148). D'où, **par défaut** : le nœud prend l'emprunt partagé
de ses magasins **une fois**, à son plan (étape « plan », exclusive pour lui), le tient pour toutes
ses tâches, et le rend à sa fin (`FrameTask::finish`, `ordonnanceur.md`) ; les tâches n'empruntent
plus que leurs **blocs**, sur des lignes qui sont à elles. Ce qui ne change pas : un accès non
déclaré reste refusé sans attente, la part reste unique et prise hors d'un pas. La forme par tâche
reste écrite, en repli, choisie par le réglage de build `ecs.borrow.per_task` (faux par défaut) ;
`prep-ecs-contention` (B1 de l'étude : de 1 au nombre de fils de la machine, tâches d'un bloc et de
64 blocs, trois formes) dit si la forme par nœud est battue quelque part au-delà du bruit, et le
rapport publie le nombre de fils atteint (12 ici : rien sur 96). Test `node_borrow_released_at_finish`
(L6).

**La direction R1 tient-elle avec ce stockage ?** Oui, à une condition, écrite plus haut : les
voies de changements différés et les listes du plan vivent **dans le monde**, une cellule par
voie et par type, et non dans l'état des nœuds ; sinon un nœud de magasin ne pourrait pas
atteindre les valeurs que les nœuds de systèmes ont écrites (un nœud ne voit pas l'état d'un
autre). Avec elles dans `WorldCells`, chaque nœud n'emprunte que ce qui est à lui : sa voie,
son magasin, ou, exclusif, le reste. Rien d'autre dans le stockage ne s'y oppose. L'essai B
(§10) a fait tourner des tâches `'static` sur des workers persistants avec une prise exclusive
à la frontière ; l'essai `r1-essai` de `ordonnanceur.md` (§3.8) a fait tourner la forme
entière — monde déplacé par `run_graph_owned`, nœuds exclusifs en `&mut World`, nœuds
parallèles par une possession partagée prise avant l'exécution, réarmement de n pas, retour
du monde même en cas de faute — sans défaut, à 1 et à 8 participants. L'essai ne prouve pas
l'absence d'allocation : c'est C-2 qui la prouve (`ordonnanceur.md` §3.8 et §12 ; corrigé le
2026-11-19). Le monde ne garde donc **aucune** autre voie d'accès : l'entrée d'une tâche
(`TaskContext::input()` de la première passe) n'existe plus.

Dans les deux formes, le magasin par type garde ses raisons : un type n'est emprunté que par
les systèmes qui le déclarent, et l'application se fait en parallèle par magasin (§3.8).

### 3.10 Les ressources et les événements

**Ressources.** Une donnée unique par type dans un monde (l'horloge du pas, la configuration
d'un module, une table de valeurs partagées), déclarée par `#[derive(Resource)]`, rangée
comme un magasin à une ligne : mêmes emprunts, même version de type. Une ressource
appartient à un module : elle est créée par son `start` et rendue par son `stop`. Une ressource
peut être déclarée `changes_every_step` (l'horloge du pas de `frame.md`) : la lire rend le
système « à chaque pas » (§3.6).

**Les réglages, vus du monde** (`reglages.md` §3.9, §4 ; tour d'accord, point 8). `t3dd_settings`
ne dépend pas de `t3dd_ecs` : il déclare le trait `SettingsPublisher` (`apply_delta(&mut self,
delta: &mut TrackDelta)`), que **le monde implémente**. Chaque ensemble de réglages qu'un
système du monde lit est une ressource du monde (sa **copie publiée**), insérée à
l'installation de son module (lot de service). Une version de réglages prête est appliquée à
l'**étape 1c** du pas, dans le nœud de frontière (exclusif) : `apply_delta` écrit les champs
changés de chaque copie par `field_mut` (réflexion), pose la version de type de la ressource à la
version du nœud de frontière — ce qui réveille, et seulement eux, les systèmes réactifs qui la
lisent —, et rend les anciens textes dans le delta pour qu'ils repartent hors de la frame. Aucune
résolution, aucune recherche par nom à cet endroit : le delta est déjà rangé par ressource et par
rang de champ. Un système qui veut écrire un réglage ne le peut pas par son `DeferredWriter` :
`setting.*` y est refusé, avec le nom de la commande (tour d'accord, point 5).

**Événements (EX-11, Q-7).** Un type d'événement (`#[derive(Event)]`, décrit par la réflexion,
taille fixe conseillée) a, par monde, un **anneau de files par pas** : une file par pas gardé,
`ecs.events.retention_steps` pas (défaut 2 : le pas de l'émission et le suivant), chaque file
un `FrameBuffer` à capacité gardée. Un système qui émet (`EventOutbox<E>`) écrit dans sa voie
(même clé d'ordre que les changements différés, §3.8) ; au nœud de plan, les voies sont
recopiées dans la file du pas, dans l'ordre de la clé (cases rangées dans l'ordre des blocs). Un
lecteur (`EventInbox<E>`) garde son curseur : il voit chaque événement une fois, à partir du
nœud qui suit le point d'application où il a été rangé, tant que sa file est gardée ; au-delà,
il est perdu et le lecteur le sait : un **compteur de pertes par lecteur** (système), lisible
par `world.event.list` (§9). Coût par émission : une écriture dans un tampon de la tâche ; par
diffusion : rien de plus, chaque lecteur lit la même file. Aucune allocation en régime établi,
aucun rappel synchrone. Les sujets d'événements externes (`commandes.md`) sont autre chose : un
type d'événement peut être relié à un sujet par déclaration, et la copie se fait alors hors de
la frame.

**Les événements se pilotent** (règle n°3). `world.event.list` énumère les types d'un module
(nom stable, module, taille, files gardées, longueur de chaque file, lecteurs et leurs pertes) ;
`world.event.read` lit une file par curseur, valeurs par la réflexion, sans rien consommer pour
les systèmes (le curseur de la commande est à elle) ; `world.event.add` ajoute un événement à la
file du pas, au nœud 1 (frontière) : il est rangé avant ceux des systèmes de ce pas, dans
l'ordre d'arrivée des commandes, donc vu par les lecteurs de ce pas, et le rejeu le reproduit
(la commande est datée par son pas). `dry_run` vérifie le type, les bornes et la valeur sans
rien ajouter.

### 3.11 Ce que coûte chaque opération chaude

| Opération | Coût, en régime établi | Mémoire touchée | Allocations |
|-----------|------------------------|-----------------|:---:|
| parcourir N lignes d'une requête, par tranches suivies | O(N) en séquence + une comparaison et une sélection sans branche par ligne écrite + une comparaison par bloc + un test par archétype créé depuis le dernier parcours | les colonnes demandées et, pour un type suivi par ligne, la colonne de marques des colonnes écrites | 0 |
| même chose sous `Enabled<T>` | + la lecture des bits du bloc, 64 lignes à la fois ; les blocs éteints ne sont pas lus | + un mot de bits par 64 lignes | 0 |
| ligne par ligne | une écriture de 4 octets par ligne **réellement** écrite (type suivi par ligne), sinon la seule marque du bloc ; une branche par ligne (mesuré, Q-ECS3 : 1,3 à 2,3 ns par ligne, scalaire) | + la colonne de marques des lignes écrites | 0 |
| ne parcourir que ce qui a changé | une comparaison par type lu, puis par colonne d'un type qui a bougé, puis par bloc changé, puis par ligne dans les blocs changés | rien dans les blocs inchangés | 0 |
| décider qu'un système ne tourne pas | **une lecture atomique par type lu**, indépendante du nombre d'archétypes | la ligne de version de chaque type | 0 |
| lire un composant par handle | table des entités (génération, archétype, ligne) → table archétype → colonne du magasin → bloc → ligne : quatre accès dépendants, dont deux dans des tables petites et chaudes. Mesuré sur le témoin (A3, §12, ordre mélangé, 64 archétypes, machine pas au repos) : 3,0 ns à 100 000 entités, 10,3 à 1 000 000, 29,8 à 4 000 000, **1,85 à 2,37 fois `hecs`**, au-delà du bruit ; à reprendre au second tour de Q-ECS1 `[à mesurer : second tour de prep-ecs, A3 ; question 6]` | 12 + 4 octets d'en-têtes, puis la donnée | 0 |
| basculer un commutateur | un bit, le compteur du bloc et, pour un type suivi par ligne, la marque de ligne (4 octets), sinon la seule marque du bloc ; seulement si l'état change | le bloc | 0 |
| ajouter ou retirer un composant `keyed` | O(1) : une entrée du tableau dense, une entrée de page | la page et la fin du tableau | 0 dans la capacité |
| enregistrer un changement de structure | un enregistrement de taille fixe (et la valeur dans sa file typée) dans la voie de la tâche | la voie | 0 sous le plus haut niveau |
| créer une entité | un numéro d'entité en attente, local à la voie + l'enregistrement ; à l'application : un handle pris dans l'ordre, une ligne poussée par colonne de l'archétype | une ligne par colonne | 0 tant qu'un bloc a de la place ou qu'un bloc de réserve existe |
| détruire, ajouter ou retirer un composant `dense` | à l'application : par magasin de l'archétype source, un déplacement ou un retrait par échange (k magasins, en parallèle) ; O(taille de la ligne) par magasin | deux lignes par colonne | 0 (blocs de réserve) |
| émettre un événement | une écriture dans la voie de la tâche | la voie | 0 sous le plus haut niveau |
| emprunts d'une tâche (forme B) | deux opérations atomiques par magasin emprunté, deux par bloc et par colonne touchés | le compteur du magasin (ligne partagée par les tâches de ce type), celui du bloc (à la tâche) | 0 |

