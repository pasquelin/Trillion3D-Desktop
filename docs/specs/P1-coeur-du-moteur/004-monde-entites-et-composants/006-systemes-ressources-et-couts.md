# 3.8 Les changements de structure différés (T-CPU-8, EX-19) … 3.11 Ce que coûte chaque opération chaude (partie 2/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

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
| bibliothèque | `atomic_refcell` 0.1.14 (Apache-2.0 OR MIT, aucune dépendance, dépôt de Mozilla), dont la clé de `[workspace.dependencies]` est écrite par la passe `core-L0b`, une seule fois (`core.md` §14, `005-table-des-lots.md`) | aucune |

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
  l'exécution, avant que le monde revienne au conducteur ; précision du 2026-11-19) ;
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

### Précisions de cette partie

Ces précisions complètent le texte de cette partie. Quand l'une contredit un passage plus haut, la précision l'emporte ; entre deux précisions, celle au numéro le plus haut l'emporte.

#### Précision 21 : Requêtes : décisions de la relecture complète d'ecs-L4

- **21.1** la frontière entre deux pas a sa propre version : hors d'un pas, `version()` vaut la fin `E` du dernier pas, les changements immédiats (commandes de la frontière, chargements) portent `E` et vont dans un segment du journal à cette version, à eux ; `open_step` refuse une plage qui ne commence pas après `E` (`ecs.version_out_of_step`) ; le conducteur laisse donc une version entre deux pas (`frame-L3`) ; un lecteur hors du jeu lit après les commandes de la frontière (le nœud de lecture du §3.16) et garde `version()` comme curseur : il ne rate ni ne relit rien. Aucun changement ne disparaît du journal sans trou compté *(§3.6, §3.9)*
- **21.2** `written_in` compte le pas comme écrit quand un enregistrement du journal n'a pas pu s'écrire pendant le pas (`log_unwritten_until` au-delà du début du pas) : jamais de « rien d'écrit » sur un vrai changement ; il s'arrête au premier enregistrement plus ancien que le pas (coût constant, DEC-080) *(§3.9)*
- **21.3** la fenêtre de lecture compte les pas finis (`require_window(r, k)` garde k pas finis) ; elle est bornée comme `ecs.log.retained_ticks` (65 536 pas au plus) ; la table des segments compte dans `ecs.log.max_bytes` ; un pas seul qui dépasse `ecs.log.max_bytes` est gardé jusqu'à sa fin et compté (`log_oversized_steps`) *(§3.6, §9)*
- **21.4** `reserve_rows` réserve aussi la place du journal de structure des lignes réservées : un chargeur appelle une seule réserve *(§3.10, §4)*
- **21.5** `enter_node` hors d'un pas, et `StorageShare::query` (ou `QueryRun`) avec une version hors du pas ouvert ou un `since` après `version`, rendent `ecs.version_out_of_step` : la plage du pas ouvert est tenue dans `WorldCells`, lue par une part *(§3.9, §4)*
- **21.6** les accès d'une requête déclarent ce qu'elle emprunte : `With<T>` et `Without<T>` ne lisent pas le magasin de `T` et ne déclarent pas de lecture (`AccessMode::Present`, qui n'entre en conflit avec rien, si `ecs-L6` en a besoin pour l'activation) ; un type déclaré deux fois l'est une fois *(§3.7, §3.9)*
- **21.7** le nombre de blocs utilisés d'un archétype est tenu à jour (compteur et sommes partielles par groupe), jamais recompté à chaque appel ; `Query::get` emprunte la table des entités et les dispositions une fois, à l'ouverture de la requête, pas à chaque appel (DEC-080) *(§3.7, §6)*
- **21.8** un bloc vidé puis repris remet ses marques à zéro ; une version n'est montée qu'après la dernière opération qui peut échouer (`Busy` ne marque rien) ; ce que `trim` rend du journal est compté dans `ecs.log` *(§3.6, §3.10)*
- **21.9** les tests portent les noms du §12 (`rebase_loses_nothing`, `tracked_write_marks_only_changes`) ; le mot « bilan » ne reste ni dans le code ni dans un message : `written_in` dit « the step's write summary » *(§12)*
- **21.10** ce que les corrections d'`ecs-L4` ont précisé : hors d'un pas, une exécution (`QueryRun`, `block_mut`) ne marque qu'à la version de la frontière (plage `[E, E+1)`) ; un pas vide est refusé par `open_step` ; `World::query` refuse un `since` après la version courante ; les faits et règles de la machine de test sont communs aux tests de L3 et de L4 (`tests/common/machine.rs`, exception aux fichiers de L3) *(§3.9, §4, §14)*
- **21.11** ce que le tour 2 de la relecture d'`ecs-L4` a tranché : une requête monte la version des types qu'elle a écrits à la fin de chaque parcours (pas à sa destruction), pour qu'un second parcours ou une autre requête du même nœud voie l'écriture ; un pas qui dépasse seul `ecs.log.max_bytes` est compté à sa fermeture (`close_step`), et son segment n'est pas jeté d'un bloc par le premier changement de la frontière qui suit ; la réserve du journal est plafonnée à `ecs.log.max_bytes` et rend `Full` si la mémoire manque (jamais d'arrêt du programme) ; le compteur d'emprunt de la table des entités est seul sur sa ligne de cache ; une requête n'emprunte la table des entités qu'au premier `get` *(§3.6, §3.7, §6)*

#### Précision 24 : Emprunt du magasin par tâche ; graphe de systèmes ; arrêt d'ecs-L6



#### Précision 24, suite 3 : Emprunt du magasin par tâche ; graphe de systèmes ; arrêt d'ecs-L6

- **24.34** (premier tour de relecture d'`ecs-L6b`, zone du monde ; **corrige le §3.17.1**, « ses requêtes y reçoivent le filtre ») **le filtre des entités prédites ne s'ajoute qu'aux requêtes qui écrivent.** Dans le graphe de resimulation d'une piste en portée `marked` et dans le graphe du pas d'un monde `remote`, une requête d'un système prédit reçoit `Enabled<Predicted>` seulement si elle déclare une écriture de composant (`&mut T`) ; **une requête qui ne fait que lire voit tout le monde** : les entités prédites dans leur état rejoué, les autres dans le dernier état reçu (le décor, les autres joueurs). Raison : avec le filtre partout, un personnage prédit ne voyait plus les murs non prédits chez un client, les traversait, et chaque rejeu s'écartait du serveur. Ce qui reste vrai : un système prédit n'écrit que des entités `Predicted` (le parcours filtré ; `get_mut` refuse, point 32 (b)) ; une resimulation ne rejoue que l'ensemble prédit pour tout ce qui écrit ; ce qu'un système lit du reste du monde est le coût de son auteur, que l'index spatial d'`ecs-L7` sert. Le parcours et `get` d'une requête qui lit s'accordent. Tests : `resim_setup_filters_predicted` (les écritures sont filtrées) ; `a_predicted_system_reads_the_unpredicted_world` (une requête qui lit trouve les lignes non prédites, en resimulation `marked` et en `remote`). Lots : `ecs-L6b` ; `frame-L3` et `ecs-L7` s'appuient dessus *(§3.17.1, §3.17.2)*
- **24.35** (même tour) **les règles de classe, sans trou.** (a) Un système `cosmetic` qui prend le rédacteur des changements différés déclare `touches(…)`, et chaque type nommé est `cosmetic` (`ecs.cosmetic_write_refused`) ; un système `derived` de même, avec des types `derived` (`ecs.derived_write_refused`) ; le refus sort à la construction du système (ce qu'il touche est posé avant le contrôle des classes). (b) **Un système qui déclare `touches(…)` n'émet aucun événement par son rédacteur** : il émet par `EventOutbox<E>`, qui déclare ce qu'il émet, si bien que `GraphSystems::check` voit toute émission d'un système `cosmetic` ; le contrôle des enregistrements le vérifie là où il est branché (point 36). (c) **La forme d'une requête compte comme une lecture** : un système prédit dont une requête filtre par `With<T>` ou `Without<T>` sur un type `cosmetic` est refusé (`ecs.cosmetic_read_by_predicted`), les lignes qu'il parcourt dépendant sinon d'un type propre à chaque machine ; `QueryState` rend ses types exigés et exclus à la construction seulement (aucun conflit d'accès créé, rien sur le chemin d'un parcours). (d) Le filtre que le moteur ajoute a sa place à lui : il ne compte pas parmi les huit magasins de filtre de l'auteur (`FILTER_STORES_MAX`), dont la raison se récrit (la taille d'un tableau fixe d'emprunts sur la pile) ; une requête admise sur le serveur l'est aussi en resimulation et chez un client. (e) Chaque refus de classe dit quoi faire, pas seulement la règle. Lot : `ecs-L6b` *(§3.7, §3.20, §12)*
- **24.36** (même tour ; **corrige le §3.8**, « seule la portée `all` d'un monde qui prédit s'en sert ») **ce que déclarent `touches` et `destroys_with` est vérifié là où l'autorité s'y fie** : `ecs-L10` branche le contrôle des enregistrements (`RecordCheck`, §3.8) en portée `all` **et dans tout monde `remote`** : un enregistrement hors de ce que son système a déclaré (un type créé, ajouté ou retiré hors de `touches` ; un événement émis par le rédacteur d'un système qui déclare `touches` ; une destruction hors de `destroys_with`) est refusé, compté (`authority_refused`) et signalé. Raison : le point 26 (b) laisse tourner chez un client un système qui déclare ne rien toucher de répliqué ; sans vérification, une déclaration fausse y fabriquait des doubles. Jusqu'à `ecs-L10`, un monde `remote` se fie à la déclaration ; il n'existe que dans les tests. Lot : `ecs-L10` *(§3.8, §3.17.1)*
- **24.37** (même tour, précisions) (a) le mode d'autorité d'un monde ne se lit pas qu'une fois : `GraphSystems` garde le mode pour lequel ses systèmes ont été construits, et `World::prepare_systems` refuse un désaccord avec le monde (`ecs.bind_wrong_value`) ; `TestWorld` reconstruit ses systèmes quand le mode change. (b) Une porte fermée ne laisse pas en place une échéance déjà passée (`WakeAt`) : le plan l'efface, ou `next_deadline` l'ignore, si bien que la fin du pas ne réveille pas le graphe à chaque pas pour un système hors cadence ; la cadence d'une famille qui lit des événements face à `ecs.events.retention_steps` se règle avec le quota de `frame-L3`. (c) `get_mut` d'une requête qui écrit lit le commutateur `Predicted` dans le magasin que la requête tient déjà, sans second emprunt (DEC-080) *(§3.9, §3.17.1)*
- **24.38** (même tour, zones des macros et des tests) (a) **ce que la dérivation tient, elle le refuse à la compilation, sur la clé en cause** : `exclusive` avec `family` ; `predicted` avec `relation(…)` (un lien n'est pas prédit avant `ecs-L10`, point 32 (c)) ; `tracking` sur un lien ; `toggle` avec `storage = "keyed"` ; un type de `touches(…)` qui n'est pas `cosmetic` dans un système `cosmetic`, ou pas `derived` dans un système `derived` (une assertion constante sur la déclaration du type, placée sur son nom) ; le refus du moteur reste pour une déclaration écrite à la main. **Une règle, une source** : les règles que la dérivation et le gel tiennent toutes deux se lisent d'une même fonction constante du moteur quand la forme le permet ; sinon un test passe chaque combinaison refusée par les deux chemins et compare les verdicts. (b) `<f64>::sin(x)`, l'appel par le chemin du type flottant écrit entre chevrons, est refusé comme `f64::sin(x)` (ce n'est pas un appel par un trait) ; les conseils de remplacement ne disent rien de faux (`cbrt` d'un nombre négatif, `hypot` de grandes valeurs). (c) Une valeur du mauvais genre dans un attribut sort avec un message qui dit la clé et la forme attendue, pas le message brut de l'analyseur. (d) `SystemBody` ne porte plus que `decl()` : le nom, le module et `always` se lisent de la déclaration (une seule source). (e) **Exception de fichiers d'`ecs-L6b`** : `crates/t3dd_ecs/tests/common/**` et `crates/t3dd_ecs/tests/l6a_world/**`, pour que le banc d'essai du pas (300 lignes recopiées de `l6a_world`) n'existe qu'une fois ; ce banc pose les arêtes d'un passage au suivant comme le gabarit du pas (`frame.md` amendement 10 point 36), au lieu de tenir l'ordre par les seuls conflits d'accès *(§3.7, §3.9, §3.21, §12)*
- **24.39** (second tour de relecture d'`ecs-L6b`, zone du moteur et des macros, 2026-11-27 ; complète le point 35) (a) **Un système `cosmetic` ou `derived` ne détruit que du sien** : celui qui prend le rédacteur déclare aussi `destroys_with(…)`, de types de sa classe (`destroys_with()` vide s'il ne détruit rien), refusé sinon à la construction et, dans la dérivation, par la même assertion que `touches` ; sans cela il pouvait détruire une entité répliquée (un système qui nettoie des particules et reçoit le mauvais handle), sur chaque machine, client compris. Ce que la déclaration promet (l'entité détruite ne porte que des types de la classe du système, hors ceux que le moteur pose lui-même) est vérifié par le contrôle des enregistrements qu'`ecs-L10` branche (point 36), par un drapeau de l'archétype calculé une fois, jamais par entité. (b) **Une règle, une source pour `touches`** (point 38 (a)) : la classe des types de `touches(…)` est jugée par une même fonction constante du moteur dès que `touches` est déclaré, que le système prenne le rédacteur ou non ; la dérivation et la construction rendent le même verdict. (c) `get_mut` n'écarte de son jugement que le filtre que le moteur a ajouté, jamais un `With<Predicted>` écrit par l'auteur : une entité que la requête de l'auteur ne garde pas rend `NoComponent`. (d) **Un conseil ne propose que ce qui se peut** (point 35 (e)) : une ressource `predicted` n'a pas d'attribut `cosmetic` à poser ; pour un événement, la cause est son émetteur. (e) Seul un appel par le chemin du type flottant lui-même est refusé (`f64::sin`, `<f64>::sin`) : un type générique dont le paramètre est un flottant (`Angle::<f64>::sin(x)`) passe. (f) `relation = "…"` sort avec le message de la clé (point 38 (c)), et un refus qui tient à deux clés les souligne toutes deux. (g) Le test d'un bit de commutateur se lit de `ChunkMeta::switch`, pas d'une copie : exception de fichier d'`ecs-L6b` pour la seule visibilité de cette fonction dans son fichier. (h) **Changer le mode d'autorité d'un monde impose de préparer à nouveau ses graphes** : un graphe déjà préparé tournerait dans l'ancien mode ; `frame-L3`, qui change le mode, prépare à nouveau, et `prepare_systems` refuse déjà un désaccord (point 37 (a)). Lot : `ecs-L6b` ; (a), pour la vérification, `ecs-L10` ; (h) `frame-L3` *(§3.8, §3.9, §3.21)*
- **24.40** (même tour, zone des tests et du manuel ; complète les points 37 (a) et 39 (h)) (a) **Le mode d'autorité se compare à la liaison** : un graphe préparé dans un mode est refusé quand il est lié à un monde passé dans un autre mode (`ecs.bind_wrong_value`, le refus dit le mode du graphe, celui du monde, et de préparer à nouveau), là où la liaison compare déjà ses valeurs : une comparaison d'entiers par liaison, rien de plus. Sans cela un graphe déjà lié continuait de tourner dans l'ancien mode après le changement, un système d'autorité compris : la règle ne tient pas à la discipline de l'appelant. (b) **Le banc d'essai du pas laisse de côté un système d'autorité** dans un monde `Remote` comme `TestWorld` le fait (la même règle, lue de la même fonction), au lieu de le refuser : le pas d'un client s'écrit avec le banc ; `install` ne remplace plus en silence le mode demandé, il lit celui du monde. (c) Le manuel dit ce que fait le code : `get` rend la ligne d'une entité au commutateur `Predicted` éteint que le parcours saute ; le refus d'un graphe d'un autre mode a lieu à sa préparation et à sa liaison. (d) Tests : une requête de huit filtres **parcourue** avec le filtre du moteur ; le `get` d'une requête qui écrit, sur une entité éteinte et sur une entité reçue ; `touches(…)` qui mêle un type admis et un type refusé, et `touches()` vide avec le rédacteur ; le mode changé après la liaison ; les versions vues d'un passage au suivant sur deux pas ; les lignes d'une famille comparées entité par entité. (e) La copie du banc qui reste dans `tests/l5_world/graph.rs` rejoint le banc commun avec `ecs-L6c`. Lot : `ecs-L6b` ; (e) `ecs-L6c` *(§3.9, §3.21, §12)*
- **24.41** (corrections du second tour d'`ecs-L6b` ; précise le point 40) (a) **Le mode d'autorité arrive à la liaison par `StorageBinding`** : un champ `authority`, rempli par `World::storage_binding()` du mode du monde, et son accesseur (exception de fichier : `src/entity/world.rs`, pour ce champ, son remplissage et son accesseur seulement) ; `SystemNode` garde le mode pour lequel il a été construit et le compare à la liaison ; un système exclusif fait de même par sa propre liaison, puisqu'un exclusif de l'autorité construit sans contrôle tournerait sinon chez un client ; le refus est une variante de code `ecs.bind_wrong_value` qui porte les deux modes, et son texte dit de préparer à nouveau ; le planificateur ne transmet que le code, le texte se lit au refus de la préparation. Coût : une comparaison d'entiers par nœud à chaque liaison, rien sur le chemin d'un pas. (b) **`GraphSystems` liste par leur nom les systèmes laissés de côté** : un système laissé de côté ne prend pas de place, le suivant est construit au même rang, et une liste par rang perdait sa trace ; `remove(rank)` ne retire que l'entrée placée. Tout compilateur de graphe (le banc aujourd'hui, `frame-L3` demain) laisse ainsi un système de côté sans le perdre. Lot : `ecs-L6b` *(§3.9, §3.21)*
- **24.42** (troisième tour de relecture d'`ecs-L6b` ; précise les points 38, 39 (e) et (h), 40 (a) et 41) (a) **Seule la forme `Type::<f64>::nom` est celle d'un type générique** (deux deux-points, le paramètre entre chevrons, deux deux-points) : `<f64>::sin(x)` reste refusé où qu'il soit écrit, après les deux-points d'un champ, après un mot-clé (`return`, `match`, `mut`, `break`) comme en tête d'expression ; la forme entre chevrons est refusée aussi quand elle nomme le flottant par un chemin (`<core::primitive::f64>`). Le correctif du point 39 (e) prenait pour un générique tout ce qui précédait les chevrons, et une fonction de la plateforme pouvait tourner dans un système rejoué. (b) **Un graphe garde le mode pour lequel il a été préparé et le compare lui-même à la liaison** : un graphe dont tous les systèmes sont laissés de côté n'a aucun nœud qui compare, et se liait à un monde d'un autre mode ; la liaison d'un système exclusif refuse d'abord un autre monde que le sien, comme les autres nœuds. (c) **Un monde refuse de changer de mode d'autorité tant qu'un graphe lui est lié** : qui change le mode délie d'abord, puis prépare à nouveau (point 39 (h)) ; la règle ne tient plus à la discipline de l'appelant, un graphe déjà lié ne pouvant plus tourner dans l'ancien mode. Ce refus vit avec le réglage `ecs.authority.check`. (d) Le manuel ne promet pas la vérification des entités détruites avant qu'elle existe ; la documentation des codes de refus d'une classe dit `destroys_with`. (e) Deux systèmes différents de même nom stable dans un graphe sont refusés, avec la vérification des enregistrements, qui les lit par leur nom. Lot : `ecs-L6b` pour (a), (b) et (d) ; (c) `levee-ecs-b` ; (e) `ecs-L10` *(§3.9, §3.17, §3.21)*
- **24.43** (corrections du troisième tour d'`ecs-L6b` ; précise le point 42 (b)) **le point où un graphe se lie au monde** vit dans `src/deferred/nodes.rs` (`apply_nodes`), hors des fichiers d'`ecs-L6b` : c'est là que le graphe compare le mode pour lequel il a été préparé, d'une comparaison d'entiers par graphe et par liaison. Il se fait avec le point 42 (c), dans `levee-ecs-b`, qui tient ces fichiers et le réglage du mode : les deux ferment ensemble le cas d'un mode changé entre la préparation et la liaison. `ecs-L6b` garde de 42 (b) la liaison d'un système exclusif, qui refuse un autre monde que le sien. Lot : `levee-ecs-b` *(§3.9)*

#### Précision 28 : Demandes de la relecture de frame-L3

- **28.1** (`frame.md` amendement 13 point 73) **une fenêtre de rangs pour la première requête d'un nœud** : un paramètre peut, à son plan, restreindre la première requête du nœud à `len` lignes à partir du rang `start` dans l'ordre de la requête (archétypes, puis groupes, puis lignes ; le même pour toute taille de bloc), `start` réduit modulo les lignes de la requête, un seul tour. Le nœud l'applique après les plans de tous ses paramètres : il ne planifie que les blocs touchés, et chaque tâche reçoit sa plage de blocs avec les lignes coupées du premier et du dernier. Coût par nœud et par pas : une recherche proportionnelle aux archétypes de la requête et aux blocs de l'archétype de départ ; rien par entité, et les lignes hors de la fenêtre ne sont plus visitées. Les signatures se fixent par précision au départ du lot. Test `narrowed_rows_same_any_chunk_size_and_cut` (deux tailles de bloc, 1 et 4 participants, mêmes lignes). Lot : `ecs-L12` (neuf) *(§3.7, §3.9)*
- **28.2** (`frame.md` amendement 13 point 80) **lire et écrire une ressource par sa clé** : `World::resource_at::<T>(key)`, `World::resource_mut_at::<T>(key)` et `StorageShare::resource_read_at::<T>(key)` prennent la `ResourceKey` trouvée une fois (`FrozenResources::key_of`) ; elles vérifient la place, le type, la graine et le drapeau « à chaque pas » sans aucune recherche par hachage ; une clé d'un autre type est refusée comme une ressource d'un autre type l'est aujourd'hui. Elles rendent les mêmes gardes, notent les mêmes versions et font les mêmes refus que les fonctions par type, qui restent et passent par elles (le corps écrit une fois). Test `resource_by_key_matches_by_type` (mêmes valeurs, mêmes refus, mêmes versions notées). **Précision (second tour de relecture d'`ecs-L8a`, 2026-11-27)** : s'y ajoute `StorageShare::resource_write_at::<T>(key, version)`, par laquelle `resource_write` passe ; **les paramètres de ressource d'un système lisent et écrivent par la clé trouvée à leur plan** (`ResourceRead<T>`, `ResourceWrite<T>` : la clé était trouvée une fois, puis ignorée, et chaque tâche de chaque nœud refaisait une recherche par hachage à chaque pas) ; l'ordre des refus par clé est dit dans la doc (occupé avant un autre type ; une clé hors de la table est refusée comme un type inconnu, sans panique) ; `resources_written_in` lit `settings_changed_at()` (point 3), la lecture écrite une fois. Tests `resource_by_key_matches_by_type` (avec une clé hors de la table), `system_resource_parameters_read_by_key` (aucune allocation, mêmes valeurs et mêmes versions notées qu'avant). Lot : `ecs-L8a`, exceptions `src/resource/mod.rs` (ces fonctions) et `src/stage/need.rs` (les deux seules lectures des paramètres de ressource) *(§3.10, §4)*
- **28.3** (`frame.md` amendement 13 point 76) **la version des réglages du monde se lit** : `World::settings_changed_at() -> WorldVersion` rend la plus haute version à laquelle une copie de réglages du monde a changé (une version appliquée, ou des copies posées) : la valeur que `written_in` lit déjà, une seule lecture atomique. Le nœud 1 d'un pas la compare une fois par pas pour savoir s'il doit relire les copies qu'il suit. Test `settings_changed_at_follows_applied_and_installed_copies`. Lot : `ecs-L8a`, exception `src/resource/settings.rs` (cette fonction) *(§3.10, §4)*

#### Précision 53 : Fichiers et précisions d'ecs-L7d

Les fichiers du lot, fixés à son départ comme le dit sa ligne du plan, et ce que l'écriture a précisé de la précision 46 points 1, 2 et 4. 

- **53.1** **Les fichiers du lot.** Sous `crates/t3dd_ecs/` : `src/stage/decl.rs` (`SystemSetup::passes`, 1 par défaut, `with_passes`), `src/stage/need.rs` (`NeedBuild::passes`), `src/spatial/propagate.rs` (l'attribut `passes = "ecs.spatial.depth_passes"` ; `PropagationState` garde `need.passes()` ; `PASSES_WITHOUT_THE_ATTRIBUTE` et `say_the_passes_wait` retirés), `src/spatial/mod.rs` et `src/resource/settings.rs` (l'appel de la ligne `spatial.depth_passes_waiting` retiré), `src/spatial/keeper.rs` (la sortie en un déplacement), `src/spatial/tests.rs` (l'essai d'allocation en passes), `src/spatial/table.rs` (`HierarchyStatus` devient le résultat d'une commande), `src/entity/world.rs` (`World::remove_all_now`, `remove_all_in_application`, `insert_all_in_application`, `STACK_RECORDS`, `removal_record`, `Inserting::record`, `make_columns`), `src/registry/archetype.rs` (`ArchetypeGraph::step_removing`, l'arête d'un ensemble retiré), `src/commands/declared.rs` et `src/commands/observe.rs` (la commande `world.hierarchy.status`), `src/settings/mod.rs` (`inscribed_sets`, la liste unique des ensembles `ecs.*` qu'un hôte inscrit : ceux du monde, `EcsSettings::SETS`, puis `EcsSpatialSettings::DECL`, DEC-265), `tests/l7d_spatial.rs` (neuf), `tests/l8_commands/world.rs` (l'essai de la commande, qui y prend le banc des commandes du monde), `tests/l7_spatial/propagation.rs` (un commentaire), `tests/common/runner.rs` (`with_passes` posé à côté de `with_pass`) ; `crates/t3dd_frame/src/step/template.rs` (le repli d'une passe, `SystemSetup::with_passes` posé par le gabarit, la lecture des comptes écrite une fois, ses essais), `crates/t3dd_frame/tests/l3b_cases/propagation_passes.rs` (neuf) et `l3b_cases/mod.rs` ; `crates/t3dd_engine/src/settings/mod.rs` (les ensembles de `inscribed_sets` inscrits), `crates/t3dd_engine/src/run/start.rs` (`pass_counts` lit aussi les systèmes du socle ; son essai) ; `crates/t3dd_editor/src/engine_settings.rs` (lit `inscribed_sets`, la garde `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` passe) ; **hors de la ligne** : `crates/t3dd_module/src/host/serve.rs` (point 3), `crates/t3dd_module/tests/cases/passes.rs` (neuf) et `tests/cases/mod.rs` ; `docs/help/en/world/placement.md`, `docs/help/en/world/world-commands.md` (une ligne de la table des lectures), `docs/help/en/world/queries.md` (`World::remove_all_now`), `docs/help/en/world/systems.md` (`NeedBuild::passes`). **Fichiers partagés avec `ecs-L8b`** : `src/commands/declared.rs`, `src/commands/observe.rs`, `src/entity/world.rs`, `src/stage/decl.rs` et `tests/l8_commands/` ; **`ecs-L7d` fusionne d'abord**, `ecs-L8b` reprend `develop` après lui *(§14)*
- **53.2** (**précise** la précision 46 point 2) **Le repli d'une passe** vaut pour un système du socle (`foundation_systems()`, rangé en tête des systèmes du gabarit) déclaré en passes quand les réglages de la cible ne tiennent pas son réglage : aucun réglage donné (`StepTarget::of`), ou un index où le réglage est inconnu (`DeclIndex::lookup` ne le trouve pas : les essais à index vide de `t3dd_module`, un registre d'essai sans `ecs.spatial.*`). Il est dit au journal une fois à chaque compilation du graphe (chaque assemblage) (`info`, canal `frame`, `frame.passes_without_settings`, le système et le réglage nommés), et compilé en `FOUNDATION_PASSES_WITHOUT_SETTINGS` (1) nœud. Un système de module garde ses refus, mot pour mot ; un réglage connu dont le compte n'est pas lu reste refusé pour tout système (`PASSES_UNREAD`). La ligne `spatial.depth_passes_waiting` disparaît avec l'attente qu'elle disait *(§3.9 ; `frame.md` §3.16)*
- **53.3** (**complète** la précision 46 point 2, « faire lire à `pass_counts` les systèmes du socle ») **le nœud S3 relit les comptes à chaque recette** (`ModuleHost::fill`, `crates/t3dd_module/src/host/serve.rs`) : il vidait les comptes de la recette et ne relisait que ceux des systèmes des modules, si bien que la deuxième recette aurait perdu celui de la propagation et fait refuser sa compilation (`PASSES_UNREAD`). La lecture s'écrit **une fois**, dans `t3dd_frame` : `OwnedStepSettings::read_counts(&mut dyn Iterator<Item = &'static SystemDecl>, &dyn Fn(SettingKey) -> Option<u32>)` (les systèmes du socle d'abord, puis ceux donnés) et `OwnedStepSettings::passes_room` (la place à réserver, systèmes du socle compris) ; `pass_counts` et `fill` l'appellent, la réserve de `launch_recipe` la prend. Elle trouve le réglage par `SystemDecl::passes_key` (`crates/t3dd_ecs/src/stage/decl.rs` : `DeclIndex::lookup`, son nom ou un ancien, sans allocation ; le gabarit l'emploie aussi pour décider du repli du point 2), **et non plus par `SystemDecl::passes_setting`**, qui fabrique la valeur de départ de l'ensemble pour juger le réglage : une allocation dans le nœud S3 à chaque recette dès que la propagation déclare ses passes (DEC-080) ; le jugement reste à la compilation du graphe, qui dit pourquoi elle refuse. Essais : `the_counts_read_hold_the_propagation` (`template.rs`), `the_counts_of_the_launch_hold_the_passes_of_the_propagation` (`start.rs`, un projet qui écrit `ecs.spatial.depth_passes = 5`, l'hôte démarré avec son graphe), `a_second_recipe_keeps_the_passes_of_the_propagation` (`crates/t3dd_module/tests/cases/passes.rs` : une deuxième recette d'un hôte qui tient `ecs.spatial.*` se compile, la propagation en ses passes ; refusée par `ecs.passes_refused`, compte non lu, avec l'ancien `fill`, vérifié) ; `building_a_recipe_allocates_nothing` (`t3dd_module`) passe. **Écart ouvert, non tenu par ce lot** (précision 27 point 2, « le changer recompile le graphe ») : une valeur neuve de `ecs.spatial.depth_passes`, qui prend effet à un rechargement de `step_graph`, ne change aucune valeur en cours de l'ensemble commun ; le service des réglages ne la donne donc ni à `take_changed_sets` (où le nœud S3 appelle `check_passes`) ni à `pending_reloads` (qui ne suit que les valeurs d'une piste) : **rien, aujourd'hui, ne fait recompiler le graphe** (essai écrit puis retiré, car il échoue aussi avec le code de ce lot ; l'écart vaut aussi pour `ecs.authority.*` qui prend effet au même rechargement). Proposé : le service des réglages donne les attentes communes d'une cible de rechargement (`reglages.md`), que le nœud S3 lit pour `STEP_GRAPH` et qu'il acquitte (`Reloaded`) une fois les graphes en vigueur ; porteur à nommer par l'agent qui conduit *(§3.9 ; `core.md` am. 38 ; `reglages.md`)*
- **53.4** (**précise** la précision 46 point 1) `SystemSetup::passes` est posé par le gabarit pour chaque nœud : le compte de la déclaration en passes, ou celui de la famille de sous-pas d'un membre, 1 sinon ; `World::run_system_alone` et le monde d'essai bâtissent toujours en une passe. Les états de passes des essais (`PropagationState::for_pass`) se bâtissent par le même chemin que le graphe (`SystemSetup::with_pass`, `with_passes`, `NeedBuild`), si bien que `propagation_same_on_any_count_of_workers` lit le compte que le paramètre tient de son nœud. **Aucune allocation en régime établi, passes allumées** : `propagation_in_passes_allocates_nothing` (neuf, `src/spatial/tests.rs` : huit passes, le défaut du réglage, plans et tâches passe après passe, dans les deux formes ; `measured_step` prend désormais une liste de passes) ; et, pour le processus entier dont l'hôte compile désormais la propagation en huit passes, `an_image_in_steady_state_allocates_nothing` et `no_task_of_an_image_allocates` (`examples/p1-simulation`) passent *(§3.9, §4, §12)*
- **53.5** (**précise** la précision 46 point 4) `World::remove_all_now(entity, &[ComponentKey])` : un déplacement de la ligne vers l'archétype sans ces types, une application, un enregistrement `Remove` par type dans l'ordre donné ; aucune clé : rien. Tout est jugé avant que rien ne bouge : `WrongType` pour un lien, l'identité stable **et un type rangé par entité** (ni l'un ni l'autre ne déplace une ligne ; `remove_now` tient l'index et le magasin), `DuplicateComponent`, `NoComponent`. **L'archétype d'arrivée se trouve d'un coup** (relecture complète, tour 1) : `ArchetypeGraph::step_removing(from, removed, …)` (`crates/t3dd_ecs/src/registry/archetype.rs`) cherche d'abord l'arête gardée de cet ensemble de types retirés (`Archetype::removals`, une liste courte lue sans allocation, l'ensemble comparé dans n'importe quel ordre, réécrite aux clés neuves par `rekeyed`), sinon l'archétype par son ensemble de types (`by_keys`), qu'il crée au besoin, puis garde l'arête : **aucun archétype intermédiaire vide** (ils comptaient dans la borne des archétypes) ; **`removals` n'a d'autre borne que le nombre d'ensembles distincts retirés d'un archétype en un coup** (le gardien n'en retire qu'un, liens et profondeur ; un appelant de `remove_all_now` qui varie ses ensembles fait grandir la liste d'autant, et la marche qui la lit avec elle) ; un seul type passe par `step`. La création des colonnes d'un archétype neuf est écrite une fois (`make_columns`, `world.rs`). **L'ajout de plusieurs types** (`insert_all_now`, et la création d'une entité de plusieurs types, `AddValues`, les lots de création et les applications différées) avance encore type par type et fait les archétypes intermédiaires : même forme, code non partagé avec le retrait, **non corrigé ici** : **porté par le lot neuf `ecs-archetypes-directs`**, que l'agent qui conduit inscrit au plan à la fusion. **Le gardien ne prend pas la liste des enregistrements du monde** (relecture complète, tours 1 et 2 : pendant une application, `destroy_now`, `insert_all_now` ou `remove_all_now` l'ont prise, et le gardien qui y retirait ou y donnait des types la recevait vide et la faisait grandir) : **à la sortie** il appelle `World::remove_all_in_application(entity, keys)`, **à l'entrée** `World::insert_all_in_application(entity, values)` (`pub(crate)` toutes deux) ; chacune fait elle-même ses enregistrements, à partir de l'entité et des clés (`removal_record`, que `remove_now` emploie aussi) ou de ce qu'elle a inséré (`Inserting::record`), dans un tableau sur la pile de `STACK_RECORDS` (4 : liens, profondeur et placement global, et une place de plus), `Full` au-delà, avant que rien ne bouge pour le retrait ; l'appelant ne peut donc pas donner des enregistrements qui ne répondent pas aux clés. `insert_all` ne fait plus d'enregistrements : `insert_all_now`, public, les fait de la liste du monde, hors d'une application. `keeper_rows_written` compte toujours deux lignes. La borne `STACK_RECORDS` est liée aux lignes que le gardien donne par l'essai `the_rows_of_a_node_fit_the_records_of_the_stack` (`src/spatial/keeper.rs`), qui échoue si `NodeRows` gagne un type ou un compagnon ; chaque tour mesuré des essais d'allocation exige que `keeper_rows_written` monte pendant l'application mesurée. Essais : `types_taken_off_together_move_the_row_once`, `a_refused_removal_changes_nothing`, `a_tree_left_in_one_move` (une racine dont le dernier enfant part se déplace une fois ; deux fois avec l'ancien code, vérifié), `types_taken_off_together_make_no_archetype_between`, `a_tree_left_at_a_destruction_allocates_nothing` (256 allocations avec l'appel d'avant, vérifié ; 0 après) et `a_tree_left_by_the_deferred_writer_allocates_nothing` (le lien retiré par l'écrivain différé ; ce chemin n'allouait pas avant, l'essai le garde) ; à l'entrée : `a_tree_entered_by_an_insertion_of_several_allocates_nothing` (un `ParentLink` donné par `insert_all_now` avec un autre type : 256 allocations avec l'appel d'avant, vérifié ; 0 après), `a_tree_entered_at_a_birth_allocates_nothing` (un `create_now` d'un enfant) et `a_tree_entered_by_the_deferred_writer_allocates_nothing` (un `ParentLink` posé par l'écrivain différé), ces deux chemins ne prenant pas la liste, gardés par l'essai ; l'arête d'un ensemble retiré : `the_edge_of_a_set_removed_is_kept` (`src/registry/archetype.rs` : reprise, dans tout ordre, sans recherche ni création, et gardée aux clés neuves par `rekeyed`) ; leurs mondes ont le journal à son plancher (`ecs.log.max_bytes`, `EcsLogSettings::MAX_BYTES_RANGE`, 1 Mio) et 32 768 tours d'échauffement, pour que ses deux anneaux atteignent leur borne (précision 47) avant la mesure : sans cela, l'application différée seule alloue à chaque doublement d'un anneau, hors de ce lot *(§3.12, §4)*
- **53.6** **La commande qui lit l'état de la hiérarchie** : `world.hierarchy.status` (domaine `world`, sous-domaine `hierarchy`, verbe `status` de la liste fermée), `observe`, idempotente, sans argument, servie au nœud 2 sur le monde comme sur une part de son stockage ; son résultat est `HierarchyStatus` lui-même, réfléchi (`world.hierarchy_status_result`) : une seule forme, celle que rend `World::hierarchy_status`. Erreur : `ecs.busy`. Essai : `the_hierarchy_status_reads_the_table`. Ajouté au §9 *(§9)*
- **53.7** **Le gabarit** : l'essai `the_propagation_is_compiled_in_the_passes_of_its_setting` (`template.rs`) : sans réglages, une passe ; avec un registre sans `ecs.spatial.*`, une passe ; avec `ecs.spatial.depth_passes = 5`, cinq nœuds, rangs qui se suivent, chacun après le précédent. **Les passes allumées dans un vrai graphe d'un pas** : `propagation_in_passes_same_on_any_count_of_workers` (`crates/t3dd_frame/tests/l3b_cases/propagation_passes.rs`) : le gabarit compile la propagation en huit nœuds (le défaut du réglage, lu dans un registre qui tient `ecs.spatial.*`), un conducteur joue six pas sur 1 puis 8 workers de l'image, une part de vingt-quatre chaînes de treize nœuds déplacée entre deux pas, la forme par profondeurs forcée ; chaque passe de travail compte (`depth_passes` monte de plus d'une par exécution), et chaque placement global a les bits du calcul récursif, les mêmes sur 1 et 8 workers *(`frame.md` §3.16)*
- **53.8** **Le coût des passes, à mesurer** (voulu par la précision 27 : huit nœuds de propagation par pas au défaut, chacun lit ses versions au plan, une passe sans travail a un plan nul). Il se mesure **au calme**, un seul banc à la fois, avant (`develop` `adb9d0152`, la propagation en un nœud) et après (tête de `lot/ecs-L7d`), tirages alternés : (a) **`bench/ecs-hierarchie`**, annoncé par ce design et écrit par `ecs-L9`, le coût par pas de la propagation dans un monde au repos, puis avec une part d'arbres déplacés, en un nœud contre `ecs.spatial.depth_passes` = 2, 8 et 64 ; (b) **d'ici là**, la cadence de l'exemple : `cargo run --release -p p1-simulation --features t3dd-development -- --project examples/p1-simulation`, `frame.status` lu par le module `link` à intervalles fixes (durée des pas et des images), les deux builds en alternance. **Porteur : l'agent qui conduit, au calme, avant la porte de P1**, par la commande ci-dessus. Un écart au-delà du bruit publié se corrige (DEC-080) : par exemple ne pas planifier une passe k > 0 quand la décision de la passe 0 n'a pas de travail par profondeurs, avant même la lecture de ses versions *(§12)*

#### Précision 57 : Graphe de pas de chaque monde : un seul circuit



- **57.1** **Le défaut, constaté.** L'hôte ne bâtit que les graphes du monde principal (précision 55 point 3) : (a) une attente `step_graph` d'un monde non principal (`ecs.authority.check@<piste>`) reste sans effet, la valeur attend pour toujours ; (b) une valeur commune (`ecs.spatial.depth_passes`) est dite en vigueur par le `Reloaded` du monde principal (`Reloaded { track: Some(<principal>) }` termine aussi les attentes communes, `reglages.md` amendement 39 point 4), alors qu'un monde non principal déjà compilé garde l'ancien nombre de passes : une valeur sans effet en silence (REG-14) *(§3.9, §3.10)*
- **57.2** **Les mondes tenus, le principal parmi eux.** L'hôte tient une liste de mondes dont il bâtit le graphe de pas : le monde principal, tenu dès la recette du lancement, et chaque monde non principal tenu depuis sa naissance (`ModuleHost::hold_world_graph(track, target)`, `core.md` amendement 54 point 1). Pour chacun, **la même donnée** : sa piste (aucune pour le principal, dont la piste est celle du lot), la cible de ses graphes (identité, types gelés, index des réglages, comptes de passes de sa dernière recette, mode de ses graphes en vigueur), sa recette due ou non, l'état de ses attentes (point 5) et le mode de chacune de ses dernières recettes (point 4). Le graphe de pas d'un monde non principal ne porte aucun système d'un module (`core.md` amendement 25 point 74, inchangé) : sa recette n'inclut aucun module. **Un monde se lâche** (`ModuleHost::release_world_graph(track)`), sa piste finie : il ne retient plus aucun `Reloaded`, et ses graphes sont jetés par la façade. **Qui tient et lâche** : celui qui fait naître et finir la piste ; aujourd'hui aucun chemin du moteur ne fait naître un monde non principal ; l'appelant sera le lot **`mondes-naissances`** (à créer par l'agent qui conduit : la façade fait naître un monde non principal et appelle `hold_world_graph` et `release_world_graph`) ; les essais l'appellent d'ici là. Un hôte sans recette du lancement ne bâtit aucun graphe : il ne tient aucun monde (`module.world_not_held`) et ne dit aucun `Reloaded`. Une attente d'un monde que l'hôte ne tient pas reste ce qu'elle est, **dite au journal** à chaque attente lue qui bouge (`module.world_graph_not_held`, avertissement), jamais en silence *(§3.9 ; `core.md` §3.6)*
- **57.3** **Ce qui rend un monde dû, pour tous les mondes de la même façon.** Au passage du nœud S3 prêté au service (précision 55 point 2, même lecture) : une attente `step_graph` **de sa piste** qui commence, change ou finit le rend dû et marque qu'il tient des attentes à lui (pour le monde principal, le mode d'autorité nommé est demandé comme avant, `ModuleBoard::authority_waits`) ; une attente **commune** qui bouge rend dû chaque monde dont un compte de passes lu (`common_count`, valeur effective) n'est plus celui de sa dernière recette — rien n'est recompilé quand rien ne change ; une valeur commune qu'aucun graphe ne lit, ou que tous tiennent déjà, est due à l'instant par le monde principal, sans recette. **Un lot sans l'hôte** qui a dit une attente `step_graph` de n'importe quelle piste ou commune (`graph_waits_missed`, un seul drapeau) fait comparer **chaque** monde tenu, le principal compris, à sa dernière recette : ses comptes et son mode effectif ; un monde qui a bougé est dû (défaut grave 1 du tour 1 : une valeur commune dite pendant un lot sans l'hôte rebâtissait le seul monde principal). **Les fins d'attente que fait un `Reloaded` de l'hôte** ne bougent rien : celles des pistes pour lesquelles il a été dit, et celles des valeurs communes ; la fin d'une attente d'une autre piste dans le même lot bouge son monde (défaut grave 4 : un seul drapeau filtrait les fins de toutes les pistes) *(§3.9 ; `core.md` §3.6)*
- **57.4** **Une seule recette, un seul circuit.** La recette (`GraphRecipe`) est celle de n'importe quel monde : son identité (`RecipeId`) nomme son monde, si bien que son sort revient toujours au monde pour lequel elle a été bâtie. Le nœud S3 la remplit par une seule fonction : pour le monde principal, la génération et les modules de l'ensemble voulu ; pour un autre, aucun ; les comptes de passes lus dans les valeurs effectives ; la cible du monde ; le mode : celui qu'attend le monde principal (le tableau), ou la valeur effective du réglage d'un autre monde, porté par les graphes (`CompiledTrackGraphs::authority`) quand il n'est pas celui de ses graphes en vigueur, que le nœud S6 de la piste pose sur le monde avant de lier. Seul le graphe de pas d'un monde non principal se compile : son graphe de service ne dépend ni des comptes de passes ni du mode. **Le mode suit l'identité de la recette installée** (défaut grave 3 : une recette ancienne porteuse d'un mode, installée après qu'une autre fut bâtie, laissait la cible à l'ancien mode, la recette suivante portait de nouveau le mode, et le monde attendait) : le monde garde le mode de ses dernières recettes bâties ; à la mise en vigueur des graphes d'une recette, le monde prend son mode, et, pour le monde principal, un mode attendu égal est atteint, quelle que soit la recette qui l'a porté. **Le monde garde le mode de chaque recette tant qu'elle est sortie** (compilée, deux dont la façade tient les graphes, dans la place, et la neuve notée avant que la place ne rende l'ancienne), jamais au-delà de cinq à la fois ; une recette est oubliée dès que son sort est connu — en vigueur, refusée, jetée, ou remplacée dans la place par une plus neuve du même monde —, jamais tant qu'elle est sortie (tour 2, défaut grave 3 : les recettes remplacées chassaient de la mémoire celle qui se compilait) *(§3.9 ; `core.md` §3.6, §3.7)*
- **57.5** **`Reloaded`, une fois tous les graphes en vigueur.** Chaque monde suit l'état que la précision 55 point 3 donne au monde principal (attente portée, recette en vol, graphes en vigueur), et note si ses attentes comptent une valeur commune. Tout `Reloaded`, quelle que soit sa piste, termine aussi les attentes communes ; **ce point précise `reglages.md` amendement 39 point 4** : l'hôte dit un `Reloaded` par monde tenu dont les graphes tiennent des attentes à lui (le monde principal en dit un dès qu'il a des attentes, siennes ou communes), et non plus un seul pour le monde principal ; **aucun `Reloaded` n'est dit tant qu'un monde tenu a une valeur commune que ne tient aucun de ses graphes en vigueur**. Puis, au même passage : `Reloaded { track: Some(<principal>) }` quand les graphes du monde principal sont venus en vigueur pour des attentes, `Reloaded { track: Some(<piste>) }` pour chaque autre monde venu en vigueur pour des attentes à lui, et pour un monde rebâti pour les seules valeurs communes quand aucun `Reloaded` ne les a encore dites à ce passage. Une valeur commune n'est jamais dite en vigueur tant qu'un monde garde l'ancien nombre de passes ; une valeur d'un seul monde n'attend pas qu'un autre monde, rebâti pour une valeur à lui, ait ses graphes ; un monde lâché ne retient rien. File du service pleine : le reste demeure dû. **Graphes refusés**, pour tout monde (compilation, refus définitif de l'ordonnanceur, liaison refusée deux fois, installation) : ses attentes restent, la valeur commune aussi ; le refus est dit (pour le monde principal comme avant, `module.graphs_failed_without_module` ou l'échec des allumages ; pour un autre, `module.world_graphs_refused`, erreur) ; aucune recette n'est rendue due pour lui à son refus (une compilation refusée le serait encore). **La règle du monde refusé** (tour 3, décision de l'agent qui conduit) : il redevient dû au prochain mouvement d'une de ses attentes à lui ou d'une valeur commune dont il lit le compte (le monde bouge, point 3) ; tant qu'il reste refusé, la valeur commune n'est pas dite en vigueur (REG-14), ce qui retient aussi le `Reloaded` du monde principal, et chaque refus est dit au journal (`module.world_graphs_refused`). **Un lot sans l'hôte** qui ne fait bouger aucun monde, rien n'étant ouvert, fait dire à l'instant les valeurs communes (la branche « dû tout de suite » du point 3) *(§3.9, §3.10)*
- **57.6** **Un défaut du monde principal, trouvé en écrivant ce lot et corrigé** : le mode d'autorité de la cible du monde principal restait celui du lancement ; une fois un mode neuf atteint, la recette suivante était bâtie pour l'ancien mode, et sa liaison refusée (`AuthorityMismatch`). Il suit désormais le mode de la recette installée (point 4) *(§3.9 ; `core.md` §3.6)*
- **57.7** **Coût réel** : au repos, au nœud S3 : l'écriture de la piste principale, les deux lectures de listes d'attentes vides de la précision 55 point 6, et, pour dire `Reloaded`, deux booléens lus par monde tenu ; une attente qui bouge : la recherche de son monde dans la liste des mondes tenus, puis une comparaison des comptes par monde tenu pour une valeur commune, sans allocation ; une recette de monde : les copies d'`Arc`, la liste de comptes dans la place des deux recettes faites au lancement et une case de la mémoire des modes (cinq par monde), sans allocation (`building_a_world_recipe_allocates_nothing`) ; une recette à la fois dans la place du tableau, les autres mondes dus attendant qu'elle soit prise ; sa compilation hors de l'image, comme celle du monde principal ; la façade, `core.md` amendement 54 point 6. Le compte rendu du nœud S3 dit les recettes des autres mondes bâties (`ServeReport::world_recipes_built`, public, neuf). Rien sur le chemin d'une image *(§4)*
- **57.8** **Les fichiers du lot** : `crates/t3dd_module/src/host/worlds.rs` (neuf : les mondes tenus, le principal compris ; tenir, lâcher ; le remplissage d'une recette pour tout monde ; la mise en vigueur et le refus par l'identité), `src/host/graph_reload.rs` (l'état de chaque monde, la lecture des attentes, la barrière des valeurs communes, les `Reloaded` par piste), `src/host/recipe.rs` (la recette de tout monde ; `RecipeId` nomme son monde, `RecipeId::track`), `src/host/serve.rs` (la recette du lancement tient le monde principal ; la recette du monde principal et celles des autres par le même remplissage et la même place), `src/host/mod.rs` (les champs), `src/host/board.rs` (la place de la recette pour tout monde ; un seul drapeau des attentes manquées), `src/service.rs`, `src/codes.rs` (`module.world_not_held`), `src/test_support.rs` (`lot_without_host`), `tests/cases/passes.rs` (les essais) ; `crates/t3dd_engine/src/run/source.rs` (`core.md` amendement 54 point 3, ses essais) ; `docs/help/en/world/placement.md`, `docs/help/en/world/systems.md` *(§14)*
- **57.8b** **Ce que le tour 2 de la relecture complète a corrigé, du côté des mondes** : la piste du monde principal, ou la cible du monde principal, refusées par `hold_world_graph` (`module.world_not_held`) — **pour `mondes-naissances`** : la piste du monde principal n'est connue de l'hôte qu'à la première passe du nœud S3 ; avant elle, seule la cible du monde principal est refusée ; une piste rendue à un autre monde ne reçoit jamais les recettes ni les graphes de l'ancien (`ModuleHost::holds_world_of`, la recette comparée au monde tenu, pas seulement à sa piste) ; `check_passes` regarde chaque monde tenu ; un monde dû sans registre prêté réveille le nœud S3 ; `module.world_graphs_refused` et `module.world_graph_not_held` sont des codes déclarés (`crates/t3dd_module/src/codes.rs`, dans `ALL`) *(§3.9)*
- **57.9** **Essais** (`crates/t3dd_module/tests/cases/passes.rs`) : `a_wait_of_another_world_compiles_its_graph_again` (la recette de cet autre monde seul, mode porté, pas celle du monde principal ; un seul `Reloaded`) ; `a_common_value_is_in_force_once_every_world_is_compiled_again` (la recette du monde principal, puis, la place libre, celle de l'autre ; la valeur attend trois lots après le monde principal ; un seul `Reloaded` après l'autre) ; `a_common_value_said_without_the_host_waits_for_every_world` (défaut grave 1) ; `the_mode_of_a_world_follows_the_recipe_installed` (défaut grave 3) ; `an_end_of_another_world_beside_a_reloaded_moves_it` (défaut grave 4) ; `a_world_let_go_holds_back_no_reloaded` (défaut grave 5) ; `a_host_without_the_launch_holds_no_world` ; `the_main_world_is_never_held_as_another` (point 8b : la piste ou la cible du monde principal refusées) ; `building_a_world_recipe_allocates_nothing` (**0 allocation**) ; `a_value_of_the_main_world_is_not_held_back_by_another_world` ; `a_common_value_rebuilds_no_world_whose_counts_hold` ; `a_recipe_after_a_mode_reached_is_built_for_it` (point 6) ; `a_missed_wait_of_any_world_is_noted` (`src/host/board.rs`, essai de l'ancienne règle mis à jour : un seul drapeau) ; au tour 2 : `replaced_recipes_never_hide_the_recipe_out` (quatre recettes remplacées dans la place pendant qu'une recette est sortie ; **vu rouge sur `c0ef058c1`** : la recette suivante ne portait pas `off`, le monde était resté à l'ancien mode) et `a_take_empties_only_the_place_of_its_recipe` (`src/host/board.rs`, vu rouge sur une faute posée : la place dite vide quoi qu'elle tienne). **Vus rouges** : les défauts graves 1, 3 et 4 sur le code de `c7aadb7a4` (l'autre monde jamais rebâti après un lot sans l'hôte ; la recette suivante portait encore `remote` ; l'autre monde non rebâti après la fin de son attente) ; le défaut grave 5 n'a pas d'appel sur `c7aadb7a4` (aucun moyen de lâcher un monde), vu rouge sur une faute posée (le lâcher sans effet) ; les autres, chacun sur une faute posée au premier tour. Façade : `core.md` amendement 54 point 7 *(§12)*
