# ecs — 3. Architecture … 3.7 Les requêtes (partie 1/2)
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Les crates et leur graphe

```text
couche 0  t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_math   (core.md)
couche 1  t3dd_tasks                                                         (ordonnanceur.md)
          t3dd_reflect         description, lecteur à événements, écrivain ← base, collections, math ; serde (option, sans dérivation)
          t3dd_reflect_macros  #[derive(Reflect)]                         ← syn 3, quote, proc-macro2 ; base (amendement 25 point 28)
          t3dd_command         (commandes.md)                             ← reflect, …
          t3dd_settings        (reglages.md)                              ← reflect, command
          t3dd_ecs             le monde                                   ← base, alloc, collections, journal, math,
                                                                             reflect, tasks, command, settings, profiling ;
                                                                             ecs_macros (réexportée) ; atomic_refcell (amendement 24)
          t3dd_ecs_macros      #[derive(Component)], #[system], …         ← syn 3, quote, proc-macro2 ; base (la règle des noms)
          t3dd_frame, t3dd_scene, t3dd_module                             ← ecs
```

Sans cycle : `t3dd_reflect` ne connaît ni le monde ni les commandes ; `t3dd_command` lit la
réflexion pour ses schémas et définit le trait `WorldAccess` que le monde implémente
(§3.16) ; `t3dd_ecs` dépend de `t3dd_command` pour déclarer ses commandes, de
`t3dd_settings` pour ses réglages, de `t3dd_tasks` pour ses nœuds de graphe et le contexte
de tâche par lequel une tâche atteint le monde (§3.9). `t3dd_settings` ne dépend pas de
`t3dd_ecs` (accepté par `reglages.md` §13) : il déclare le trait `SettingsPublisher`, que le
monde implémente (§3.10). Aucune de ces quatre crates n'a de script de build (DEC-094) ; les deux crates
de macros sont des crates `proc-macro` légères (`07-conventions-rust.md`).

**Le choix structurant : notre ECS, en Rust sûr, rangé par type de composant.** Il est pesé
sur les trois critères de DEC-102 au §10 (table des besoins, mesure demandée, réversibilité).
En bref : `bevy_ecs` ne laisse pas tourner deux systèmes sur le même monde en même temps
sur notre ordonnanceur sans `unsafe` de notre côté ; `hecs` le permet (emprunts vérifiés à
l'exécution, comme notre forme retenue, §3.9), mais n'a ni blocs, ni détection de
changement, ni ordre fixé des changements différés ; et aucune ne porte la réplication, les
versions de type et la description unique dont les commandes, les réglages, la scène et le
réseau ont besoin.
La vitesse du Rust sûr se mesure par `prep-ecs` (Q-ECS1), avec une règle écrite ; depuis DEC-223, ce
design est validé avant le second tour, et **notre stockage est le défaut** que le code prend en
attendant, derrière une porte interne qui borne une bascule éventuelle à l'intérieur du rangement
(§10, « La porte interne du stockage » ; point TM-E1 du §13).
Si notre stockage reste plus lent qu'une bibliothèque éprouvée **au-delà du bruit** sur une
opération courante, quelle que soit la taille de l'écart (DEC-130, qui lit ainsi DEC-114 et
DEC-128), le **seul rangement des données** est pris à cette bibliothèque, enfermée derrière nos
types, sauf si une combinaison garde les gains des deux ; tout le reste de `t3dd_ecs` reste le
nôtre (§10). **Mesuré** (§12) : notre témoin est plus lent que `hecs` au-delà du bruit sur 10 des
22 lignes courantes, et plus rapide sur aucune ; la bibliothèque serait `hecs`, si le témoin reste
derrière après un tour d'optimisation et une seconde mesure, comme le mainteneur l'a décidé
(question 6, DEC-128). Les crates et leur graphe ne changent pas : `hecs` n'entrerait
que dans `t3dd_ecs`.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Ce qu'elle coûte quand rien ne l'utilise |
|--------|-----------------|-------------------------------------------|
| `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | **socle**, toujours présent (`core.md` §3.2) : sans monde, aucun module n'a où ranger ses données ; sans réflexion, ni commande, ni réglage, ni scène | un monde vide : la table des entités réservée par blocs (aucun bloc tant qu'aucune entité n'existe), les magasins des types déclarés vides (aucune allocation avant la première ligne), les descripteurs statiques dans le binaire |
| hiérarchie et placement (`spatial`, dans `t3dd_ecs`) | **socle** : la scène, le rendu, la physique, l'audio et le réseau lisent tous le placement ; un module à part obligerait chacun à dépendre de lui | aucune entité qui a un parent : la propagation ne trouve aucune ligne marquée et ne fait rien (une comparaison de version de colonne) |
| préparation de la réplication (`Authority`, drapeaux de la réflexion) | **socle**, en données seulement : ce n'est pas un module, c'est la forme des données | aucun coût : des descripteurs statiques ; `NetIdentity` et l'envoi appartiennent au module réseau de P9. Les marques de ligne qu'un drapeau `replicated` impose ne sont posées que si `t3dd_ecs` est construit avec l'option `replication`, que le module réseau active (§3.17) : dans un jeu solo sans ce module, le drapeau ne coûte rien |
| forme du multijoueur (DEC-136) : drapeau `predicted`, commutateur `Predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource` | **socle**, toujours là : un jeu s'écrit une fois contre elle (§3.17) | des descripteurs statiques ; une ressource de 16 octets (`WorldSeed`) et la table des joueurs par monde ; un drapeau `predicted` ne coûte rien sans l'option `rollback` |
| photo du monde et retour en arrière (§3.17) | **option `rollback`** de `t3dd_ecs`, que le module réseau active (P9) ; absente d'un jeu solo qui ne prend pas ce module | sans l'option : rien, pas même le code ; avec l'option, dans un monde qui ne prédit pas (le monde qui fait foi, `ecs.rollback.window_ticks = 0`) : aucune copie d'ombre, aucun segment, aucun nœud de photo ; le test `rollback_costs_nothing_when_off` le prouve |

**Ce que le monde fait d'un module éteint, et d'un module absent** (DEC-101, `core.md` §3.7).
Les types de composants, de ressources et d'événements d'un module sont déclarés à son étape
`declare`, qu'il soit allumé ou non : ils existent au registre (§3.4), leurs magasins sont
vides et ne prennent aucune mémoire. Chaque type de composant déclare son **rôle** (§3.5) :

| Rôle | Exemple | Module éteint (`stop`) | Module rallumé (`start`) |
|------|---------|------------------------|--------------------------|
| `authored` : donnée de l'auteur, enregistrée dans la scène | un corps rigide et sa masse | **gardée** : c'est la donnée du jeu, pas la mémoire de travail du module ; elle est comptée sous l'étiquette du monde, pas sous celle du module | relue telle quelle |
| `runtime` : état de travail du module, reconstruit au démarrage | la poignée du corps dans le moteur de physique | **retirée** de toutes les entités par des changements différés que le module pose dans son `StopContext` (`core.md` §4) ; ses lignes partent, ses blocs sont rendus à l'étape `trim` | recréée par le module |
| `derived` : calculé à partir d'autres composants | le placement global | retirée comme `runtime` si le module la possède | recalculée |

Ses systèmes sont retirés de l'ordonnanceur et ses ressources rendues par `stop` (`core.md`
§3.7) : après `stop`, l'étiquette mémoire du module vaut zéro et aucun de ses systèmes n'est
ordonnancé, ce que le test de `core.md` §12 vérifie. Rallumer sans redémarrer est toujours
possible pour le monde ; un module dont l'état ne se reconstruit pas le dit dans son design.

Un **module absent** n'a aucun type au registre : une scène qui nomme un de ses composants
reçoit `component.module_absent` avec le nom du module qui le fournit (l'annuaire de
`core.md` §3.6 et sa clé `provides`) ; la donnée elle-même reste dans le document
(`scene.md`, §3.15) : le monde ne la stocke pas.

### 3.3 Les entités et leurs identités

**Le handle.** `EntityHandle` est déclaré par `define_handle!` de `t3dd_base` : `{ index: u32,
generation: NonZeroU32 }`, 8 octets, `Option<EntityHandle>` aussi. Sa forme textuelle est celle de
`core.md` (`17v3`).

**La table des entités.** Une entrée par index, rangée par blocs (`ecs.entity.block_entries`,
défaut 16 384 entrées ; la table des blocs est réservée à la création pour
`ecs.entity.max`, elle ne se réalloue jamais, comme le pool de `core.md` §6.2) :

| Champ | Taille | Sens |
|-------|-------:|------|
| `generation` | 4 octets | génération courante ; `u32::MAX` atteinte : l'index est retiré, jamais réutilisé (règle de `core.md`) |
| `archetype` | 4 octets | archétype de l'entité vivante (ou marque « réservée », « libre ») |
| `row` | 4 octets | ligne dans l'archétype |

12 octets par entité. Une lecture par handle : un décalage pour le bloc, un masque pour
l'entrée, une comparaison de génération.

**Créer sans verrou, en deux temps, et toujours dans le même ordre.** Une tâche qui crée une
entité reçoit une **entité en attente** (`PendingEntity`) : un numéro local à son tampon
différé, sans aucune opération partagée. Elle peut s'en servir tout de suite dans ses autres
changements différés — y mettre des composants, la rattacher à un parent, ranger sa référence
dans le composant d'une autre entité par un changement différé — mais pas l'écrire directement
dans un composant : ce n'est pas un `EntityHandle`, le type le refuse. Au point d'application, les
entités en attente reçoivent leur vrai handle **dans l'ordre d'application** (§3.8) — index pris
dans la liste libre, puis au bout de la table — et toutes les références en attente sont
remplacées par la réflexion (genre `entity_ref`, §3.14). Le handle d'une entité créée ne dépend
donc ni des threads, ni du nombre de workers, ni du découpage : la même suite de changements
donne les mêmes handles (§3.8, invariance). Lire une entité en attente n'a pas de sens (le type
ne le permet pas). Unity Entities fait de même : ses entités créées par un tampon différé sont
des entités provisoires remplacées à l'application (§8). La première passe de ce design
réservait les index par une opération atomique ; elle est retirée : l'ordre des réservations
suivait celui des threads.

**Réserver d'un coup, dans un nœud exclusif** (`scene.md` §3.11). Ce que la seconde passe a
retiré, c'est la réservation **depuis des tâches parallèles**, dont l'ordre suivait les threads.
Dans un nœud exclusif — la frontière, un nœud du lot de service —, un seul thread touche la table :
`World::reserve_entities(out)` y prend autant d'index que la tranche `out` a de places (liste libre, puis bout de la table) et les y écrit, dans un
ordre qui ne dépend que de l'état de la table, donc le même d'une partie à l'autre. Les handles
rendus sont de vrais `EntityHandle`, utilisables tout de suite **comme valeurs** : la scène peut
remplir avec eux les champs `entity_ref` et `ParentLink` de n'importe quel objet, avant ou après
lui, puis remplir les colonnes d'un `CreationBatch` hors de la frame. Tant que l'entité n'est pas
créée, une lecture par ce handle rend `EcsError::Reserved` (ni `Stale`, ni une entité vide) ; une
requête ne la voit pas. Un lot de chargement annulé rend ses réservations restantes à la liste
libre, avec une génération avancée : un handle gardé par erreur devient périmé. Réserver coûte
une écriture de 12 octets par entité ; aucune allocation tant que la table a de la place
(`ecs.entity.max`). Deux formes, donc, chacune à sa place : `PendingEntity` pour un système
(parallèle, rangée à l'application), handles réservés pour un chargeur (exclusif, connus d'avance).

**La référence pendante** (`scene.md` §3.8, attente 3). `EntityHandle::DANGLING` est une constante :
index `u32::MAX`, que la table ne donne jamais (`ecs.entity.max` vaut au plus 2³² − 1 entités, donc le plus grand index donné est `u32::MAX − 1`),
génération 1. Toute lecture par lui rend `Stale`, comme un handle périmé, sans cas particulier
dans le chemin de lecture (l'index est hors de la table) ; l'empreinte de contenu l'écrit
« pendante » ; un champ `Option<EntityHandle>` garde, lui, `None`.

**Détruire.** Au point d'application, la génération de l'index passe à la suivante : toute
lecture par un handle gardé rend `Stale` (EX-12, EX-13). Avant le point d'application,
l'entité vit et se lit (Q-8). Il n'y a pas d'état « détruite mais encore là ».

**Les autres identités, payées seulement par qui les porte.**

| Identité | Forme | Qui la porte | Où |
|----------|-------|--------------|-----|
| `EntityHandle` | handle de session, 8 octets | toute entité | table des entités |
| `StableId` | 128 bits (`core.md` §3.3) | les objets d'un document (`scene.md`) | composant `StableIdentity` ; **index** `StableId → EntityHandle` (table à adressage ouvert, `FastMap`) tenu par le monde, mis à jour au point d'application, pour les seules entités qui portent le composant |
| `NetIdentity` | 64 bits, jamais réutilisé dans une session (P9) | les entités répliquées | composant posé par le module réseau ; index tenu de la même façon |
| `Name` | nom interné (`NameId` de `core.md`) | les entités qui ont un nom lisible | composant ; aucune unicité imposée (le chemin et l'unicité dans un parent sont à `scene.md`) |
| `ObjectLink` | `{ document: StableId, object: StableId }`, 32 octets | un champ de composant de jeu qui désigne un objet d'**un autre document** (une porte vers le point d'arrivée d'une autre scène) | type du socle, dans `t3dd_ecs` (module `identity`), décrit par la réflexion (genre `object_link`) : un jeu s'en sert sans dépendre du module `scene` ; il se résout par `World::find_stable(object)` quand le document visé est chargé ; « non chargé » est un état que `scene.md` nomme |
| `AssetId` et `AssetRef` (seconde passe, DEC-145, T-IO-3) | `AssetId(u128)` : 128 bits **aléatoires**, sans date ni rang, forme textuelle de 32 chiffres hexadécimaux minuscules ; **défini dans `t3dd_base`** (`core.md` §3.3, lot `core-L1`), parce que l'outil, la scène et les assets de P4 le nomment sans dépendre de l'ECS, et **réexporté** par `t3dd_ecs::identity` ; `AssetRef(AssetId)`, 16 octets, `Copy`, défini ici | un champ de composant `authored` qui désigne un asset (un maillage, une matière, un clip) | `AssetRef` et `AssetHandle` vivent dans le module `identity`, genre de réflexion `asset_ref` : la scène l'écrit tel quel, **jamais un chemin** (`scene.md` §3.9) ; l'identité vient du fichier d'accompagnement de l'asset, que P4 conçoit (`assets.md`) ; aucun index par le monde (P4 tient le sien) |
| `AssetHandle` (seconde passe) | poignée générationnelle de session, 8 octets (`define_handle!`), `Copy` | un champ de composant `runtime` qui tient un asset chargé (la poignée du maillage dans le rendu) | déclarée dans le module `identity` pour que tous les chantiers parlent de la même poignée ; donnée par le registre d'assets de P4, jamais écrite dans un document ni envoyée sur le réseau (l'`AssetId` l'est) ; une poignée périmée se voit à la lecture, comme un `EntityHandle` |

**L'index des identités stables ne remplace jamais** (`scene.md` §3.8, attente 6). Une identité
déjà présente dans le monde est refusée, jamais écrasée :

- dans un nœud exclusif (`insert_now`, `create_now`, `apply_creation_batch`, `insert_reflected`) :
  `EcsError::IdentityTaken { existing }`, rien n'est créé ni posé — la scène donne alors à la
  seconde entité son identité dérivée, comme son §3.8 le prévoit ;
- par un changement différé, qui ne peut pas rendre d'erreur à son auteur : le nœud de plan, qui
  tient l'index, retire l'ajout de `StableIdentity` (l'entité est créée, ou garde ses composants,
  sans cette identité), dans l'ordre de la clé, donc de la même façon à chaque partie ; il émet
  `world.identity_refused { entity, existing, system }` et le compte.

### 3.4 Le registre des types

Chaque module déclare ses types à son étape `declare` (`core.md` §3.7), par un ensemble
statique produit par les macros :

```rust
// produced by #[derive(Component)], #[derive(Resource)], #[derive(Event)] and gathered by a macro
pub static COMPONENTS: ComponentSet = component_set!(physics: RigidBody, BodyHandle, Velocity);
```

| Champ d'une déclaration de composant | Sens |
|--------------------------------------|------|
| `desc: &'static TypeDesc` | la réflexion du type (§3.14) : nom stable `module.type` (`physics.rigid_body`), version, alias, champs |
| `storage` | `dense` (défaut : colonne de l'archétype) ou `keyed` (magasin par clé, hors archétype) |
| `tracking` | `rows` (marque par ligne) ou `chunks` (marque par bloc seulement) ; défaut du réglage `ecs.change.default_tracking` (`chunks`, mesuré : Q-ECS3, §3.6) ; `rows` d'office pour un type `authored`, pour les types spatiaux du monde (§3.12), et, dans un build qui a leur option, pour un type `replicated` (`replication`) ou `predicted` (`rollback`) ; `tracking = "chunks"` est refusé par la dérivation sur un type `authored`, spatial, `replicated` ou `predicted`, dans tout build : ajouter le module réseau ne fait jamais échouer la compilation d'un jeu (§3.17) |
| `toggle` | vrai si le composant a un commutateur (un bit par ligne, §3.5) |
| `role` | `authored`, `runtime` ou `derived` (§3.2) |
| `replicated` | voir §3.13 |

Au **gel** (avant la première frame, `commandes.md` le gèle au même moment), le monde donne
à chaque type une **clé** `ComponentKey(u16)` : rang dans l'ordre (ordre de démarrage du
module, puis nom stable). **Une clé est locale à une construction** : elle dépend de
l'ensemble des modules présents (DEC-101), et un serveur sans fenêtre et un client n'ont pas les
mêmes modules, donc pas les mêmes clés. Elle ne sort donc jamais du processus : ni dans une
empreinte (§3.16 range par nom stable), ni dans un document (`scene.md` écrit le nom stable),
ni sur le réseau (P9 négociera une table de correspondance par noms stables et empreintes de
forme, §3.13). Un doublon de nom
stable fait échouer le démarrage en nommant les deux modules. **Le nom stable commence par le
nom du module qui le déclare** (`physics.rigid_body` appartient au module `physics`) : le gel
le vérifie contre le champ `module` de l'ensemble (`ComponentSet::module`) et refuse un type
dont le préfixe ne correspond pas, en nommant le type et le module. `scene.md` §3.6 s'en sert
pour nommer un module absent sans autre table (confirmation de son attente 8). Un type n'entre plus après le
gel ; le rechargement à chaud de P7 regèle à une frontière de frame (nouvelles clés, ancien
monde converti par la réflexion) — c'est à `code-de-jeu.md` de le concevoir, ce design rend
le gel recommençable.

### 3.5 Le stockage

**Archétype.** L'ensemble exact des types `dense` d'une entité, gardé comme un ensemble de
bits (`BitSet` de `core.md`) sur les clés, plus la liste triée des clés. Les archétypes sont
créés à la demande, au point d'application, et ne sont jamais détruits pendant une session
(un archétype vide ne garde ni bloc ni colonne remplie : quelques dizaines d'octets). Les
passages d'un archétype à un autre (« ajouter `T` », « retirer `T` ») sont gardés en
arêtes dans l'archétype source : le second passage identique ne cherche plus rien.

**Un magasin par type de composant.** C'est le point qui distingue ce design des tables par
archétype (`bevy_ecs`, `hecs`, Mass, Flecs) :

```text
World
 ├─ entities : table par blocs (generation, archetype, row)
 ├─ archetypes : [Archetype { keys, bits, rows_per_chunk, len, entity_column, edges }]
 └─ stores : [Box<dyn ErasedStore>], un par ComponentKey
      └─ ComponentStore<T>
           ├─ column_of_archetype : archétype → colonne (table dense, 4 octets par paire)
           └─ columns : [Column<T>]            une par archétype qui contient T
                └─ chunks : [Chunk<T>]         blocs de rows_per_chunk lignes
                     ├─ rows : Vec<T>          capacité fixe : jamais réallouée
                     ├─ row_versions : Vec<u32> (si tracking = rows) décalage depuis l'époque du bloc
                     ├─ toggles : BitSet       (si toggle) un bit par ligne + nombre de bits allumés
                     └─ epoch, changed, bulk_changed : versions du bloc
```

La ligne `i` d'un archétype est la ligne `i` de chacune de ses colonnes, dans chaque magasin :
toutes les colonnes d'un archétype ont le même nombre de lignes par bloc
(`rows_per_chunk`), choisi à la création de l'archétype.

Pourquoi un magasin par type plutôt qu'une table par archétype :

1. **L'emprunt suit l'accès déclaré.** Un système déclare des types ; il emprunte des
   magasins de ces types, et rien d'autre. Dans la forme retenue (B, §3.9), le magasin est
   pris en partagé et chaque bloc en exclusif ou en partagé, sans attente ; les tâches qui
   touchent des types différents ne partagent aucun compteur d'emprunt. Dans la forme A (si
   l'ordonnanceur offre un jour une portée), le monde se découpe par magasin en `&mut` et `&`
   vérifiés par le compilateur — ce que des tables par archétype ne permettent pas sans
   cellule à emprunt dynamique par colonne (`hecs` : emprunts atomiques ; `bevy_ecs` :
   `UnsafeWorldCell`, des fonctions `unsafe`). Le magasin par type garde donc les deux voies
   ouvertes.
2. **L'application parallèle des changements de structure** : chaque magasin rejoue les
   déplacements de lignes qui le concernent, indépendamment des autres, avec un seul emprunt
   exclusif par magasin (§3.8).
3. Un système ne touche que la mémoire des types qu'il déclare, comme avec des tables.

Ce qu'il coûte : une lecture par handle fait un accès de plus (la table archétype → colonne
du magasin) ; un déplacement d'entité appelle une méthode par magasin concerné (au lieu
d'une copie par colonne dans une même table), regroupée par lot au point d'application.
Mesuré (`prep-ecs`, A3 à A5, §12, machine pas au repos) : la lecture par handle du témoin coûte
**2,37 fois** celle de `hecs` à 1 000 000 d'entités (10,26 contre 4,33 ns), au-delà du bruit ; ses
créations et destructions une par une, 1,7 à 3,3 fois les meilleures des bibliothèques. C'est ce qui
fait jouer DEC-114 (§10, question 6 : un second tour d'abord, DEC-128).

**Les blocs.** `rows_per_chunk` est la plus grande puissance de deux telle que la somme des
tailles des composants `dense` de l'archétype, fois le nombre de lignes, ne dépasse pas la
taille visée d'un bloc, bornée par `ecs.chunk.min_rows` et `ecs.chunk.max_rows`. **La taille
visée n'est pas un nombre : c'est une règle** (DEC-105). Réglage `ecs.chunk.target_bytes`,
défaut `auto` :

> taille visée = la plus grande puissance de deux qui ne dépasse pas
> `ecs.chunk.l1_fraction` × (cache de données de premier niveau le plus petit parmi les niveaux
> de cœurs qui portent des workers de frame), bornée entre une page et 1 Mio.

Le cache de chaque niveau vient des faits de la topologie (`CpuTopology` de `ordonnanceur.md`,
`CoreLevel::l1d_bytes` ; fait `cpu.levels` de `reglages.md`), lus au démarrage ; si le fait
manque (un système qui ne le dit pas), la règle prend la constante nommée `L1D_UNKNOWN_BYTES`
(32 Kio, table des constantes du §9), le dit au journal et le montre dans `world.status`. Ce
repli ne change aucun résultat, seulement la vitesse : un cache réel plus petit donne des blocs
qui débordent un peu du cache, un cache réel plus grand des blocs plus petits que possible. Ce que la
mesure tranche, c'est la **fraction**, pas un nombre d'octets. Défaut : **un demi, par repli**. Le
banc préparatoire (Q-ECS2, §12) a mesuré les fractions 1/8 à 2 du cache lu (128 Kio, donc 16 à
256 Kio) sur 1 000 000 d'entités : **aucun écart n'y sort du bruit**, sur une machine qui n'était pas
au repos ; lue sur les médianes, la règle aurait pris 2 (256 Kio), et le parcours sur 64 archétypes
(A2) baisse à chaque fraction plus grande (0,935 ns par entité à 1/8, 0,696 à ½, 0,555 à 2). Le
défaut écrit reste donc, et la fraction se remesure avec le second tour de Q-ECS1
`[à mesurer : second tour de prep-ecs, B1 ; question 7, DEC-128]`. **À trancher par la mesure
(TM-E2, §13)** : *défaut* `ecs.chunk.l1_fraction` = 0,5 ; *banc* : le second tour de `prep-ecs`, B1
(série de nuit) ; *règle* : DEC-103, DEC-130, la fraction qu'aucune autre ne bat au-delà du bruit ;
dans le bruit, 0,5. Changer de fraction est un changement de valeur du réglage. Ce que la règle donne :

| Machine | Cache L1 de données (niveau des workers de frame) | Taille visée (fraction ½) |
|---------|--------------------------------------------------:|--------------------------:|
| très petite (un ou deux cœurs, un seul niveau, 32 Kio) | 32 Kio | 16 Kio |
| courante sur x86-64 (48 Kio) | 48 Kio | 16 Kio |
| M2 Max, cœurs performance (exemple de la machine de mesure) | 128 Kio | 64 Kio |
| très grosse (64 cœurs ou plus, 64 Kio par cœur) | 64 Kio | 32 Kio |

Quand le matériel disponible change en marche (cœurs retirés, mode basse consommation) et
que le niveau des workers de frame change, la règle se recalcule ; les **nouveaux** archétypes
la suivent, les anciens gardent leur taille (une taille de bloc n'est pas une donnée du monde :
le monde reste le même, §3.8, invariance). Un bloc de colonne est un `Vec<T>` de capacité
fixe, alloué une fois : une colonne grandit d'**un bloc**, jamais par réallocation de toute la
colonne (`bevy_ecs` et `hecs` déplacent toute la colonne quand elle grandit, lu dans leur
source : un pic au milieu d'une frame, D15). Le dernier bloc est le seul partiel. Un bloc vidé
est gardé en réserve par colonne (`ecs.chunk.spare_per_column`, défaut 1) pour qu'une
population qui oscille autour d'une frontière de bloc n'alloue rien ; le reste est rendu à
l'étape `trim` (`core.md` §6.4). Les types sans taille (étiquettes) n'ont aucune colonne : ils
ne sont que dans l'archétype.

**Retirer une ligne : par échange.** La dernière ligne de l'archétype prend la place de la
ligne retirée, dans chaque colonne. Chaque archétype reste dense : seul son dernier bloc est
partiel. **Il n'y a donc rien à compacter**, jamais (Mass a besoin d'un compactage budgété à
chaque frame parce qu'il groupe ses blocs par valeur partagée : CL-19 ; ce design ne groupe
pas, Q-10). L'ordre des lignes n'est pas stable (CL-18), mais il est **déterministe** : il ne
dépend que de la suite des changements appliqués, qui l'est (§3.8), et pas de la taille des
blocs : un retrait par échange porte sur la ligne de l'archétype, le bloc n'en est que le
rangement.

**Commutateurs (EX-16).** Un composant déclaré `toggle` a, par bloc, un bit par ligne et le
nombre de bits allumés. L'éteindre ou l'allumer coûte un bit, sans déplacement ni changement
d'archétype ; une requête qui demande le composant **allumé** ignore les lignes éteintes et
saute en une comparaison les blocs où aucune ne l'est. C'est la forme d'un état qui change
souvent (« au repos », « visible », « actif »). Basculer un commutateur depuis un système est
une écriture déclarée sur ce composant (le bit appartient à son magasin) : elle se fait
pendant le parcours, sans changement différé. **Basculer marque la ligne** pour un type suivi par
ligne, sinon le bloc (confirmé à `frame.md` §3.9, §3.12, pour la ligne) : la marque de ligne du
composant commutateur (ou, pour un type suivi par bloc, la marque du bloc) passe à la version du
nœud, avec les versions de son bloc, de sa colonne et de son type, comme toute écriture ; un
basculement qui ne change rien (allumer une ligne allumée) ne marque rien. Par commande
(`component.enable`, `component.disable`), c'est la version du nœud de frontière. Un lecteur qui
veut publier une entité quand son placement **ou** son appartenance à un ensemble change filtre
sur l'un **ou** l'autre : `AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>`
(un filtre « une de ces marques a bougé », §3.7) ; c'est ce que fait l'extraction de
`frame.md` pour ses deux ensembles.

**Magasin par clé (Q-11).** Un composant déclaré `keyed` ne fait pas partie de l'archétype :
son magasin est un ensemble épars — un tableau dense de `(EntityHandle, T)` et une table de
pages d'index indexée par l'index d'entité (une page d'index occupe une page mémoire de la
machine, lue au démarrage : `page / 4` entrées de 4 octets, soit 4 096 entrées sur des pages
de 16 Kio comme celles de la machine de mesure, 1 024 sur des pages de 4 Kio ; allouée à la
première entité de la page). Ajouter ou retirer coûte O(1) sans déplacer l'entité ;
parcourir est linéaire sur le tableau dense ; lire depuis une autre requête coûte une
lecture de page. C'est la forme de ce qui s'ajoute et se retire souvent (une marque de
dégât reçu, une cible courante) ou n'existe que sur peu d'entités. Les emprunts et la
détection de changement sont les mêmes que pour un magasin dense.

**Disposition.**

- Les composants sont rangés **un tableau par type** (SoA au grain du composant, T-CPU-1) ;
  dans un composant, les champs restent ensemble (`Position { x, y, z }`). La boucle chaude
  sur les tranches d'un bloc se compile **sans contrôle de bornes et en instructions
  vectorielles NEON** (`fmul.4s`, `fadd.4s`, chargements par paires de registres de 128
  bits : constaté dans le code machine de l'essai, §10, toolchain 1.99.1, niveau `apple-m1` ; et
  dans celui du banc préparatoire, tranche brute et tranche suivie, relevé sur `c07be57` en Rust
  1.99.1 à `apple-m2`, pas refait sur le commit mesuré, `bench/prep-ecs/README.md`).
  **Les positions `f64` restent en une colonne** (`[f64; 3]` par ligne), décidé par la mesure
  (Q-ECS7, §12) : à 1 048 576 positions, trois colonnes séparées ne gagnent que 1,10 fois sur
  l'intégration, 1,16 fois sur la distance à un point et rien sur la copie (0,98), **tout dans le
  bruit**. Lue avec DEC-130 (le seuil de 1,3 fois de la demande disparaît : tout gain lisible
  compte), la règle garde l'option en place, la colonne unique, et la remesure au second tour
  `[à mesurer : second tour de prep-ecs, C ; DEC-130]`. À 65 536 positions, qui tiennent dans les
  caches, trois colonnes vont 1,47 fois plus vite sur l'intégration (dans le bruit) et **1,31 fois
  sur la distance, au-delà du bruit**. Si le second tour confirme un gain lisible des trois
  colonnes sur une boucle et de la colonne unique sur une autre, DEC-130 demande de combiner avant
  de choisir : la dérivation offrirait alors les deux dispositions, au choix du composant, avec
  un défaut écrit par la mesure ; d'ici là, aucune disposition « champs séparés ». **À trancher par
  la mesure (TM-E6, §13)** : *défaut* une colonne `[f64; 3]` ; *banc* : le second tour de `prep-ecs`,
  partie C ; *règle* : DEC-130, et la combinaison si chaque disposition gagne sur une boucle.
- Le parcours parallèle donne aux workers des **plages contiguës de blocs** : le nœud d'un
  système rend `k` blocs, l'ordonnanceur en fait une seule plage qu'il coupe en deux à la
  demande (`ordonnanceur.md` §3.7). **C'est lui seul qui découpe** ; ce design ne fixe ni
  taille de lot ni nombre de lots. Ce design ne promet **pas** qu'une plage revienne au même
  worker d'une frame à l'autre, ni que des plages voisines aillent à des cœurs qui partagent
  un cache : sous macOS, un worker n'est attaché à aucun cœur, donc à aucun cache
  (`ordonnanceur.md` §3.7, refus de l'attente 4). Ce qui est stable, ce sont les **blocs** ;
  sous Linux et Windows, où l'on peut épingler, l'ordonnanceur propose le réglage mesuré
  `task.range_affinity` (défaut `off`), conçu sans être mesuré ici.
- Aucun compteur partagé n'est écrit par ligne pendant un parcours : chaque tâche écrit ses
  propres blocs et son propre tampon (§3.8). Ce qui est écrit par un thread et lu par un autre
  pendant une étape (compteurs d'emprunt des magasins, versions de type et de colonne) est
  aligné par `CacheAligned` de `core.md` : une **constante de compilation** de 128 octets sur
  `aarch64` et `x86_64` (un alignement de type ne peut pas varier à l'exécution) ; si la ligne lue
  au démarrage la dépasse, `core.md` le signale (`memory.cache_line_larger`).

