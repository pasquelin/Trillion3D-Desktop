# ecs — 3. Architecture … 3.7 Les requêtes
Index : [ecs.md](../ecs.md)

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

### 3.6 La détection de changement

**Les versions.** Une `WorldVersion(u64)` est donnée à chaque **nœud** du graphe d'un pas
(système, barrière, nœud d'application) : rang du nœud dans l'ordre du graphe, à partir de la
base du pas. Elle ne vient ni d'une horloge ni d'un compteur atomique : la même suite de pas
donne les mêmes versions, à 1 comme à 64 workers. Deux nœuds dont les accès se contredisent
sont ordonnés par le graphe : celui qui passe après a une version plus grande. Sur 64 bits,
les versions ne rebouclent pas (2⁶⁴ à un million par seconde : plus de 500 000 ans).
Le rang est le `NodeRank` que donne `TaskContext` (`ordonnanceur.md` §3.7, accepté) ; il change
avec la version du graphe, quand le graphe est recompilé ; comme la base de chaque pas avance
du nombre de nœuds du graphe qui vient de tourner, les versions restent croissantes même quand
le graphe change. La base par pas appartient à la piste, dans l'entrée du lot (`frame.md` §13, accepté).

**Quatre niveaux, un seul mécanisme.** Le premier niveau répond à la contestation B3 : une
décision ne doit pas coûter en proportion du nombre d'archétypes quand rien n'a changé.

| Niveau | Ce qui est gardé | Qui l'écrit | Qui le lit |
|--------|------------------|-------------|-----------|
| **type** | version du dernier changement d'un type de composant ou d'une ressource, dans tout le monde (une valeur atomique de 64 bits par magasin, **sur la ligne de cache de son compteur d'emprunt**, que toute tâche qui touche ce type prend déjà) | toute écriture d'une colonne de ce type **qui a vraiment changé au moins une ligne**, au rendu de l'emprunt du magasin (une écriture par tâche et par type, pas par ligne ; une tranche suivie qui n'a rien changé n'écrit rien) ; **seconde passe (T-ECS-1)** : la tâche **lit d'abord** la version et ne l'écrit que si elle diffère de celle du nœud — toutes les tâches d'un nœud écrivent la même valeur, si bien que la ligne de cache n'est invalidée qu'une fois par nœud et par type, et non une fois par tâche (192 fils sur une même ligne la feraient voyager 192 fois) | l'étape « plan » d'un système, **en premier** : si aucun type lu n'a bougé depuis sa dernière exécution, il ne tourne pas, sans lire une seule colonne |
| colonne | version du dernier changement d'une colonne (un archétype, un type) | idem | la même étape, **seulement** pour les types qui ont bougé ; une requête, pour sauter la colonne |
| bloc | `changed` (dernier changement d'une ligne du bloc), `bulk_changed` (toutes les lignes écrites d'un coup) | la première écriture d'une ligne dans le bloc ; l'écriture d'une tranche entière | une requête filtrée par changement, pour sauter le bloc ; l'extraction, pour sauter un bloc où rien n'a bougé |
| ligne (types suivis par ligne : répliqués, spatiaux, `authored`, déclarés `rows`, ci-dessous) | décalage de 32 bits depuis l'**époque** du bloc (`u64`) | l'écriture d'une ligne, **quand elle la change vraiment** (ci-dessous) | une requête filtrée par changement ; la réplication ; la scène ; l'extraction |

Une ligne a changé depuis `v` si `bulk_changed > v` ou si `époque + décalage > v`. Une **ligne
ajoutée** reçoit une marque d'ajout dans une seconde colonne de décalages, seulement pour les
types qui déclarent qu'on peut filtrer leurs ajouts ; sinon l'ajout se lit au journal de
structure.

**Ce que coûte un pas immobile, maintenant.** Un système réactif compare, à chaque pas, une
version par **type** qu'il lit — pas par colonne. Un pas où rien ne change coûte donc, pour le
monde, `Σ (types lus par chaque système)` lectures atomiques, plus l'appel de « plan » que
l'ordonnanceur fait de toute façon (budget **proposé** par `ordonnanceur.md` §3.8 : de l'ordre de
10 ns par nœud, non mesuré) :
200 systèmes qui lisent chacun trois types font 600 lectures, **indépendamment du nombre
d'archétypes, de blocs et d'entités** (D16). On ne descend aux colonnes que pour un type qui a
bougé, et aux blocs que pour une colonne qui a bougé.

**Écrire, sans rendre tout « changé » à ceux qui suivent** (contestation B2). La boucle par
tranches est la forme des systèmes les plus chauds ; si elle marquait tout le bloc, un bloc où
une ligne sur cent bouge paraîtrait entièrement changé à la propagation, à l'extraction, à la
réplication et à la scène. Trois formes d'écriture, et la règle qui choisit :

| Forme | Ce qu'elle marque | Coût à l'écriture | Quand |
|-------|-------------------|-------------------|-------|
| **tranche suivie** (`write_tracked`, la forme par défaut des tranches) | pour un type suivi ligne par ligne, chaque ligne **dont la valeur a changé** : la boucle compare l'ancienne et la nouvelle valeur et pose la marque par une sélection sans branche (`marque = si différent { version } sinon { marque }`), qui se vectorise (constaté dans le code machine du banc préparatoire pour `Position` et pour une pose `f64` avec quaternion, à condition de comparer les champs sans court-circuit et les motifs de bits) ; pour un type suivi par bloc, le bloc, et seulement si une ligne a changé | une comparaison et une sélection par ligne, 4 octets de marques lus et écrits (type suivi par ligne) ; une écriture du compteur du bloc. Mesuré (Q-ECS3, 1 000 000 de lignes, blocs de 64 Kio) : 0,89 à 0,93 ns par ligne, 1,16 à 1,27 fois la tranche brute, dans le bruit | toute boucle par tranches, sauf déclaration contraire |
| **suites allumées** (sous un filtre de commutateur, `Enabled<T>`) | seulement les lignes des suites allumées, chacune en tranche suivie | idem, sur les seules suites ; le parcours des bits saute les mots à zéro. Mesuré (Q-ECS3, dans son meilleur cas : bits allumés exactement sur les lignes mobiles) : à 1 % de lignes mobiles, 0,157 ns par ligne du monde, 0,17 fois la tranche suivie, au-delà du bruit | une population où mobiles et immobiles partagent un bloc (le cas ordinaire) |
| tranche brute (`write_all`, déclarée) | tout le bloc, en une écriture (`bulk_changed`) | une écriture par bloc | quand l'auteur sait que toutes les lignes changent (un compteur qui s'incrémente partout) ; jamais par défaut |

**Ce que rend `slices_mut` sous `Enabled<T>`.** Une tranche est contiguë ; des lignes éteintes ne
le sont pas. Sous un filtre de commutateur, la requête ne rend donc **pas** une tranche par
bloc, mais une tranche **par suite de lignes allumées consécutives** (`for_each_run`) : le mot
de bits du bloc est lu 64 lignes à la fois, une suite commence au premier bit allumé et finit
au premier bit éteint (deux instructions de comptage de zéros par suite). Un bloc entièrement
allumé est une seule suite ; un bloc éteint n'est pas lu. Ligne par ligne (`for_each`), les
lignes éteintes sont sautées.

**Ce que gagne celui qui lit ensuite.** Avec 1 % de lignes mobiles réparties dans tous les blocs,
la tranche suivie marque 1 % des lignes ; la propagation, l'extraction et la réplication ne
voient que celles-là (leur coût est en `O(blocs changés + lignes marquées)`). Un corps au repos
dont la boucle récrit la même valeur n'est pas marqué. Ce que coûte la comparaison à l'écriture
et ce qu'elle fait gagner en aval, à 1 %, 10 % et 100 % de lignes modifiées, est **mesuré**
(Q-ECS3, §12, machine pas au repos). La règle d'origine de la demande (écrite avant DEC-130, qui la
remplace : voir la fin de ce paragraphe) disait : la tranche suivie est la forme
par défaut si son écrivain coûte au plus 10 % de plus que la tranche brute, ou si écrivain et
lecteur aval coûtent moins ensemble à 1 % et à 10 % ; **« sinon, la tranche brute reste la forme
par défaut »**. Mesuré : son écrivain coûte 1,16 et 1,21 fois la tranche brute, la somme 1,21 et
1,66 fois ; les médianes manquent les deux conditions, mais **tout est dans le bruit**. Lue à la
lettre, sur les médianes, la règle donnerait donc la tranche brute par défaut. **Ce design la
renverse** et garde la tranche suivie par défaut, lecture de l'architecte soumise au mainteneur
(question 7 ; DEC-128 l'a retenu, et DEC-130 donne la même lecture : un écart dans le bruit garde
l'option en place et se remesure ; au second tour, la forme dont écrivain plus lecteur aval coûte
le moins au-delà du bruit sera le défaut, sans le seuil de 10 % : **c'est la règle qui décide** ;
**à trancher par la mesure, TM-E3 du §13** : défaut la tranche suivie, second tour de `prep-ecs`, B2) : DEC-103 interdit de trancher sur un écart dans le bruit, et la tranche brute par
défaut marquerait tout bloc touché comme changé, ce qui ferait payer les objets immobiles à tous
les lecteurs en aval (§11, alternative rejetée) ; or le lecteur aval du banc copiait les lignes
dans un tampon, ce qui coûte moins que de lire les marques (à 1 %, 0,38 ns par ligne pour la
tranche brute qui copie tout, 0,48 pour la tranche suivie) : le banc ne mesurait pas ce que la
tranche suivie fait gagner ; la propagation, l'extraction et la
réplication font bien plus par ligne qu'une copie, et c'est leur coût que la tranche suivie évite :
`bench/ecs-changement` le mesurera. À 100 % de lignes changées, la tranche suivie coûte 0,195 ns
de plus par ligne à l'écriture (1,27 fois, dans le bruit), et écrivain plus lecteur 2,69 fois la
tranche brute, au-delà du bruit : c'est le cas où l'auteur déclare `write_all`.

**Ce qui est suivi ligne par ligne, et ce qui l'est par bloc** (Q-ECS3, partie 2, et question 3
du mainteneur, DEC-108). La marque par ligne n'est le défaut que si elle coûte au plus 10 % de plus
que l'écriture sans marques (lue avec DEC-130 : que si l'écriture sans marques ne la bat pas
au-delà du bruit ; même conclusion ici). Mesuré : l'écriture ligne par ligne coûte 1,74, **3,11** et 2,04 fois
l'écriture sans marques à 1 %, 10 % et 100 % de lignes changées (au-delà du bruit à 10 % : une
branche par ligne, imprévisible quand une ligne sur dix change), et la tranche suivie, qui pose
aussi les marques de ligne, 1,20 à 1,25 fois (dans le bruit). La condition du mainteneur n'est pas
tenue : **`ecs.change.default_tracking` vaut `chunks`** (réponse (b) de sa question 3). Sont suivis
**ligne par ligne d'office** :

- tout type déclaré `replicated` (§3.13 : la réplication compare chaque ligne à la version
  acquittée), **dans un build qui a l'option `replication`** (que le module réseau active,
  §3.17) ; sans elle, un jeu solo ne paie pas ces marques, et le drapeau reste une donnée
  statique ;
- tout type déclaré `predicted`, dans un build qui a l'option `rollback` (§3.17 : la photo du
  pas ne copie que les lignes marquées) ;
- les types spatiaux du monde (`Placement`, `GlobalPlacement`, `ParentLink`, §3.12), que la
  propagation et l'extraction suivent ligne par ligne ;
- tout type de rôle `authored` (§3.2) : ce que la scène écrit dans ses documents (§3.15). Ainsi
  la sauvegarde et la mise à jour du document en jeu dans l'éditeur ne s'occupent toujours que de
  l'objet qui a changé, comme la question 3 l'a promis au mainteneur. Ce que cela coûte : 4 octets
  par ligne et par composant `authored` (pour 1 000 000 d'objets à quatre composants `authored`,
  16 Mo) ; à l'écriture, rien de plus pour une commande ou l'éditeur, qui écrivent ligne par ligne
  et peu ; pour un système qui écrit un type `authored` par tranche, le prix de la tranche suivie,
  1,20 à 1,25 fois l'écriture sans marques (Q-ECS3, dans le bruit). Les données que les systèmes
  récrivent à chaque pas sont d'ordinaire `runtime` ou `derived`, suivies par bloc ;
- tout type déclaré `tracking = rows` par son auteur ; c'est ce que `frame.md` doit déclarer pour
  les types qu'il filtre par `AnyRowsChanged` (§13, « Demandes nées de `prep-ecs` »).

La dérivation **refuse** `tracking = "chunks"` sur un type `replicated`, `predicted`, spatial ou `authored`,
avec un message qui dit pourquoi (test de compilation refusée, L6). Les autres types n'ont que des
marques de bloc : 4 octets de moins par ligne, et une écriture qui ne paie aucune marque de ligne ;
un lecteur filtré voit le bloc changé en entier, ce qui ne coûte qu'à un lecteur qui aurait voulu la
ligne, et celui-là la déclare.

**Ligne par ligne** (`TrackedMut<T>`), la marque n'est posée que si l'accès en écriture est
réellement pris (déréférencement mutable) ; `set_if_changed(value)` compare avant d'écrire. Un
type déclaré `tracking = chunks` (le défaut) n'a pas de colonne de marques (4 octets de moins par
ligne) : l'accès ligne par ligne ne pose que la marque du bloc, ses lecteurs filtrés voient tout
le bloc comme changé, ce qui ne convient qu'à des données que personne ne suit ligne par ligne en
aval.

**Pas de passe périodique (D15, D16).** Quand une écriture tombe à plus de 2³² versions de
l'époque de son bloc, le bloc **se rebase**, une fois, au moment de cette écriture : la nouvelle
époque est `version − 2³¹` ; les décalages des lignes changées dans les 2³¹ dernières versions
sont recalculés exactement, les plus anciens sont ramenés à zéro. Coût : une passe sur les
lignes **de ce bloc**, au plus une fois par 2³¹ versions et par bloc écrit ; un bloc jamais
écrit n'est jamais touché. Aucun changement n'est perdu (pas de faux négatif) ; un lecteur qui
n'a pas tourné depuis plus de 2³¹ versions voit le bloc comme changé (faux positif admis).
`bevy_ecs` 0.20.1 garde des marques de 32 bits et repasse sur **toutes** à intervalle
(`check_change_ticks`, `CHECK_TICK_THRESHOLD` = 518 400 000, lu dans son source) : ce coût
proportionnel au monde n'existe pas ici. Essai à l'appui (§10).

**L'activation des systèmes** (accord avec `frame.md` §3.10). Chaque système a une activation,
déduite de ce qu'il déclare :

| Activation | Comment elle est obtenue | Ce que fait « plan » |
|------------|--------------------------|----------------------|
| **sur changement** (défaut) | le système ne lit que des données dont le monde suit les versions | zéro plage si aucun type lu n'a bougé depuis sa dernière exécution |
| **à chaque pas** | le système lit une ressource déclarée `changes_every_step` — l'horloge du pas de `frame.md` (`SimClock`) l'est ; le monde ne connaît que la propriété, pas la crate qui la définit | ses plages, à chaque pas |
| **à une échéance** | le système reçoit le paramètre `WakeAt`, où il pose le pas où il veut être rappelé ; la plus proche échéance de tous les systèmes est réduite en fin de pas pour `frame.md` | zéro plage avant l'échéance, sauf si un type lu a bougé |
| `always` (déclaré) | un système sans entrée qui doit tourner à chaque passage | ses plages, toujours ; il garde la piste éveillée |

**« Le pas a-t-il écrit ? » sans compteur partagé** (`frame.md` §3.10). La première passe
proposait une version « dernière écriture » par monde, posée par toute tâche qui écrit : une
ligne de cache que toutes les tâches de tous les systèmes se seraient disputée. Elle est retirée.
À la place, `World::written_in(pas, nœuds exécutés) -> bool`, appelée par le nœud de bilan
(exclusif) :

- `pas` est la plage de versions du pas (de sa base à la base plus le nombre de nœuds du graphe) ;
  `nœuds exécutés` est l'ensemble de bits que rend le bilan de l'ordonnanceur (`RunReport`) ;
- pour chaque nœud exécuté, la liste de ses **types écrits** (tirée de ses accès à la compilation
  du graphe, rangée dans un tableau plat) ; pour chacun, une lecture de la version de type :
  est-elle dans la plage du pas ? Le premier « oui » arrête la recherche ;
- plus la tête du journal de structure (un point d'application a-t-il appliqué quelque chose ?)
  et les versions des ressources écrites par les nœuds exclusifs (horloge exclue : `SimClock`
  change à chaque pas et ne compte pas comme une écriture du jeu).

Coût : O(types écrits par les nœuds exécutés), au pire quelques centaines de lectures, à une
barrière ; **aucune écriture partagée de plus pendant les tâches** : la version de type est
écrite par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur
d'emprunt de ce magasin qu'elle vient de prendre. Un système qui récrit les mêmes valeurs par
une tranche suivie n'écrit pas la version : le pas reste « sans écriture », et la piste peut
s'endormir. `World::change_counter` de la première passe disparaît.

**Le journal de structure.** Chaque point d'application ajoute, pour chaque changement de
structure, un enregistrement de 16 octets `{ entity: EntityHandle (8), key: u16 (type ajouté ou
retiré ; aucun pour une création ou une destruction), kind: u8, réserve: u8, node: u32 (rang du
nœud qui l'a appliqué) }` ; sa version est la base du pas plus `node`, sans la stocker.

**Un segment par pas, jamais coupé à l'intérieur d'un pas** (correction de la relecture de
conformité : un anneau fixe de 65 536 enregistrements débordait dans un seul pas du banc
`bench/ecs-structure`, qui en produit au moins 200 000). Le journal est une suite de segments,
un par pas, chacun un `FrameBuffer` à capacité gardée :

- **dans un pas**, le segment grandit autant qu'il faut ; il ne perd jamais rien. Les lecteurs
  du même pas — les réactions de la phase `react`, `RowsAdded`/`Created`, le nœud de bilan — lisent
  donc toujours tout, quel que soit le débit ; en régime établi, la capacité gardée suffit et
  rien n'est alloué (C-2 compte la croissance au-delà du plus haut niveau) ;
- **d'un pas à l'autre**, on garde les `ecs.log.retained_ticks` derniers segments, et au plus
  `ecs.log.max_bytes` octets en tout : au-delà, les segments **les plus anciens** sont rendus
  (le segment du pas en cours, jamais). Un lecteur hors du pas (la scène au lot de service, la
  réplication, `world.change.list`) qui demande une version plus ancienne que le plus vieux
  segment reçoit un **trou** (première et dernière version perdues), jamais un silence, refait
  un parcours complet, et le trou est compté (`log_gaps` dans `world.status`) ;
- un pas qui, à lui seul, dépasse `ecs.log.max_bytes` est gardé quand même jusqu'à la fin de
  ses lecteurs du pas, et compté ; il est rendu dès le pas suivant.

Test : `log_overflow_keeps_step_readers_exact` (100 000 créations et destructions par pas avec
une borne de mémoire minuscule : les réactions du pas voient chaque enregistrement ; un lecteur
d'un pas plus ancien reçoit un trou compté). Lecteurs : la scène, la réplication, les
réactions, l'extraction, les commandes `world.change.list`.

**Les réactions** (ce qui remplace les observateurs de Mass et les rappels de création de
l'objet géré) sont des systèmes ordinaires qui lisent le journal de structure filtré par
type (`RowsAdded<K>`, `RowsRemoved<K>`, `Created`, `Destroyed`). Elles tournent après le point
d'application, dans l'ordre du graphe, en parallèle si leurs accès le permettent. Aucun rappel
n'est appelé au milieu de l'application : rien ne peut y voir un état partiel (CL-9, CL-17).

**Les observateurs de débogage ne changent jamais la simulation** (seconde passe, DEC-144,
`etude-debug.md` §4, point 5). Un inspecteur, un abonnement `component.changed`, une vue de
débogage lisent les changements **sans devenir des lecteurs du jeu** : un observateur garde son
propre curseur (une version), lit les marques de ligne et le journal de structure au nœud de
lecture de la frontière (par la part du stockage, §3.16 et amendement 26 point 1), en partagé, et n'écrit **rien** — ni marque, ni
version de type, ni curseur d'un système. Il ne réveille aucun système, n'en endort aucun, et ne
change ni l'ordre ni le découpage ; il ne force pas non plus le suivi par ligne d'un type suivi par
bloc (il voit alors les blocs changés, ce que `component.describe` dit). Test
`observer_changes_nothing` (L4) : la même partie de 200 pas, avec et sans trois observateurs sur
tous les types, donne la même empreinte `layout` à chaque pas et les mêmes comptes d'exécution par
système ; ce qu'un outil de débogage **écrit** passe par une commande, donc par le relevé, et se
rejoue.

### 3.7 Les requêtes

Une requête déclare ce qu'elle lit (`&T`), écrit (`&mut T`), demande en option
(`Option<&T>`), exige (`With<T>`) ou exclut (`Without<T>`), filtre par changement
(`RowsChanged<T>`, `RowsAdded<T>`, et `AnyRowsChanged<(A, B, …)>` quand une seule des marques
suffit) ou par commutateur (`Enabled<T>`). C'est un vrai type,
`Query<'w, D, F>` (§3.9) : ses accès se lisent par un trait, au moment où le système est
construit.

- **Correspondance.** La requête garde la liste des archétypes qui correspondent, mise à jour
  par le **numéro d'archétype** : à chaque parcours, seuls les archétypes créés depuis le
  dernier sont testés (une opération sur les ensembles de bits). Aucune recherche par nom.
- **Parcours séquentiel**, par bloc : `for_each_chunk` rend, pour chaque bloc, les tranches des
  colonnes demandées, de même longueur, et une écriture **suivie** (§3.6) ; sous `Enabled<T>`,
  `for_each_run` rend une tranche par suite de lignes allumées ; `for_each` va ligne par ligne
  (`TrackedMut<T>`) ; `for_each_changed` ne voit que les lignes marquées depuis la dernière exécution,
  en sautant types, colonnes et blocs.
- **Parcours parallèle : c'est l'ordonnanceur qui découpe** (point A5). L'étape « plan » du
  système rend le nombre de **blocs** de la requête, dans l'ordre de la requête (archétype,
  puis bloc). L'ordonnanceur en fait une plage qu'il coupe à la demande selon ses propres
  réglages (`task.min_blocks_per_batch`, `task.batches_per_participant`, `ordonnanceur.md`
  §3.7), et l'étape « run » reçoit une plage de blocs. Le monde n'a plus de réglage de
  découpage : `ecs.parallel.min_rows_per_task` et `ecs.parallel.max_tasks_per_worker` de la
  première passe sont retirés. Un bloc de petit archétype compte comme un bloc même s'il est
  partiel ; le plan peut dire, en plus, le nombre de lignes occupées (§3.9). La partie E de
  `prep-ecs` (transmise à `ordonnanceur.md`, §12) n'a lu aucun écart hors du bruit entre lots
  de 1 à 16 blocs ni entre plages contiguës et blocs entrelacés : rien ne change ici.
- **Lecture par handle** (`get(entity)`, `get_mut(entity)`) : la table des entités, la table
  archétype → colonne du magasin, le bloc, la ligne (§3.11). Une écriture par handle exige
  un accès en écriture déclaré au type ; elle emprunte le bloc de la ligne, sans attente.
- **Ordre de parcours** : archétypes dans leur ordre de création, blocs dans l'ordre, lignes
  dans l'ordre. Il ne dépend que de la suite des changements appliqués (§3.8, invariance).

