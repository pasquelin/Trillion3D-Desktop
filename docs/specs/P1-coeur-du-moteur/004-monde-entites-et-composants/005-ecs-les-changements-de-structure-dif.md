# ecs — 3.8 Les changements de structure différés (T-CPU-8, EX-19) … 3.11 Ce que coûte chaque opération chaude (partie 1/2)
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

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

