# 3. Architecture … 3.7 Les requêtes (partie 1/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Les crates et leur graphe

```text
couche 0  t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_math   (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md)
couche 1  t3dd_tasks                                                         (005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md)
          t3dd_reflect         description, lecteur à événements, écrivain ← base, collections, math ; serde (option, sans dérivation)
          t3dd_reflect_macros  #[derive(Reflect)]                         ← syn 3, quote, proc-macro2 ; base (précision 25 point 28)
          t3dd_command         (007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md)                             ← reflect, …
          t3dd_settings        (001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md)                              ← reflect, command
          t3dd_ecs             le monde                                   ← base, alloc, collections, journal, math,
                                                                             reflect, tasks, command, settings, profiling ;
                                                                             ecs_macros (réexportée) ; atomic_refcell (précision 24)
          t3dd_ecs_macros      #[derive(Component)], #[system], …         ← syn 3, quote, proc-macro2 ; base (la règle des noms)
          t3dd_frame, t3dd_scene, t3dd_module                             ← ecs
```

Sans cycle : `t3dd_reflect` ne connaît ni le monde ni les commandes ; `t3dd_command` lit la
réflexion pour ses schémas et définit le trait `WorldAccess` que le monde implémente
(§3.16) ; `t3dd_ecs` dépend de `t3dd_command` pour déclarer ses commandes, de
`t3dd_settings` pour ses réglages, de `t3dd_tasks` pour ses nœuds de graphe et le contexte
de tâche par lequel une tâche atteint le monde (§3.9). `t3dd_settings` ne dépend pas de
`t3dd_ecs` (accepté par `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §13) : il déclare le trait `SettingsPublisher`, que le
monde implémente (§3.10). Aucune de ces quatre crates n'a de script de build (DEC-094) ; les deux crates
de macros sont des crates `proc-macro` légères (`07-conventions-rust.md`).

**Le choix structurant : notre ECS, en Rust sûr, rangé par type de composant.** Il est pesé
sur les trois critères de DEC-102 au §10 (table des besoins, mesure demandée, réversibilité).
En bref : `hecs` permet à deux systèmes de tourner sur le même monde en même temps
sur notre ordonnanceur, sans `unsafe` de notre côté (emprunts vérifiés à
l'exécution, comme notre forme retenue, §3.9), mais n'a ni blocs, ni détection de
changement, ni ordre fixé des changements différés ; et elle ne porte pas la réplication, les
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
| `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | **socle**, toujours présent (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2) : sans monde, aucun module n'a où ranger ses données ; sans réflexion, ni commande, ni réglage, ni scène | un monde vide : la table des entités réservée par blocs (aucun bloc tant qu'aucune entité n'existe), les magasins des types déclarés vides (aucune allocation avant la première ligne), les descripteurs statiques dans le binaire |
| hiérarchie et placement (`spatial`, dans `t3dd_ecs`) | **socle** : la scène, le rendu, la physique, l'audio et le réseau lisent tous le placement ; un module à part obligerait chacun à dépendre de lui | aucune entité qui a un parent : la propagation ne trouve aucune ligne marquée et ne fait rien (une comparaison de version de colonne) |
| préparation de la réplication (`Authority`, drapeaux de la réflexion) | **socle**, en données seulement : ce n'est pas un module, c'est la forme des données | aucun coût : des descripteurs statiques ; `NetIdentity` et l'envoi appartiennent au module réseau de P9. Les marques de ligne qu'un drapeau `replicated` impose ne sont posées que si `t3dd_ecs` est construit avec l'option `replication`, que le module réseau active (§3.17) : dans un jeu solo sans ce module, le drapeau ne coûte rien |
| forme du multijoueur (DEC-136) : drapeau `predicted`, commutateur `Predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource` | **socle**, toujours là : un jeu s'écrit une fois contre elle (§3.17) | des descripteurs statiques ; une ressource de 16 octets (`WorldSeed`) et la table des joueurs par monde ; un drapeau `predicted` ne coûte rien sans l'option `rollback` |
| photo du monde et retour en arrière (§3.17) | **option `rollback`** de `t3dd_ecs`, que le module réseau active (P9) ; absente d'un jeu solo qui ne prend pas ce module | sans l'option : rien, pas même le code ; avec l'option, dans un monde qui ne prédit pas (le monde qui fait foi, `ecs.rollback.window_ticks = 0`) : aucune copie d'ombre, aucun segment, aucun nœud de photo ; le test `rollback_costs_nothing_when_off` le prouve |

**Ce que le monde fait d'un module éteint, et d'un module absent** (DEC-101, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7).
Les types de composants, de ressources et d'événements d'un module sont déclarés à son étape
`declare`, qu'il soit allumé ou non : ils existent au registre (§3.4), leurs magasins sont
vides et ne prennent aucune mémoire. Chaque type de composant déclare son **rôle** (§3.5) :

| Rôle | Exemple | Module éteint (`stop`) | Module rallumé (`start`) |
|------|---------|------------------------|--------------------------|
| `authored` : donnée de l'auteur, enregistrée dans la scène | un corps rigide et sa masse | **gardée** : c'est la donnée du jeu, pas la mémoire de travail du module ; elle est comptée sous l'étiquette du monde, pas sous celle du module | relue telle quelle |
| `runtime` : état de travail du module, reconstruit au démarrage | la poignée du corps dans le moteur de physique | **retirée** de toutes les entités par des changements différés que le module pose dans son `StopContext` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4) ; ses lignes partent, ses blocs sont rendus à l'étape `trim` | recréée par le module |
| `derived` : calculé à partir d'autres composants | le placement global | retirée comme `runtime` si le module la possède | recalculée |

Ses systèmes sont retirés de l'ordonnanceur et ses ressources rendues par `stop` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.7) : après `stop`, l'étiquette mémoire du module vaut zéro et aucun de ses systèmes n'est
ordonnancé, ce que le test de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12 vérifie. Rallumer sans redémarrer est toujours
possible pour le monde ; un module dont l'état ne se reconstruit pas le dit dans son design.

Un **module absent** n'a aucun type au registre : une scène qui nomme un de ses composants
reçoit `component.module_absent` avec le nom du module qui le fournit (l'annuaire de
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 et sa clé `provides`) ; la donnée elle-même reste dans le document
(`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, §3.15) : le monde ne la stocke pas.

### 3.3 Les entités et leurs identités

**Le handle.** `EntityHandle` est déclaré par `define_handle!` de `t3dd_base` : `{ index: u32,
generation: NonZeroU32 }`, 8 octets, `Option<EntityHandle>` aussi. Sa forme textuelle est celle de
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`17v3`).

**La table des entités.** Une entrée par index, rangée par blocs (`ecs.entity.block_entries`,
défaut 16 384 entrées ; la table des blocs est réservée à la création pour
`ecs.entity.max`, elle ne se réalloue jamais, comme le pool de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.2) :

| Champ | Taille | Sens |
|-------|-------:|------|
| `generation` | 4 octets | génération courante ; `u32::MAX` atteinte : l'index est retiré, jamais réutilisé (règle de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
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
ne le permet pas). Les entités créées par un tampon différé sont donc
provisoires, remplacées à l'application (§8). La première passe de ce design
réservait les index par une opération atomique ; elle est retirée : l'ordre des réservations
suivait celui des threads.

**Réserver d'un coup, dans un nœud exclusif** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.11). Ce que la seconde passe a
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

**La référence pendante** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8, attente 3). `EntityHandle::DANGLING` est une constante :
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
| `StableId` | 128 bits (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.3) | les objets d'un document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) | composant `StableIdentity` ; **index** `StableId → EntityHandle` (table à adressage ouvert, `FastMap`) tenu par le monde, mis à jour au point d'application, pour les seules entités qui portent le composant |
| `NetIdentity` | 64 bits, jamais réutilisé dans une session (P9) | les entités répliquées | composant posé par le module réseau ; index tenu de la même façon |
| `Name` | nom interné (`NameId` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | les entités qui ont un nom lisible | composant ; aucune unicité imposée (le chemin et l'unicité dans un parent sont à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| `ObjectLink` | `{ document: StableId, object: StableId }`, 32 octets | un champ de composant de jeu qui désigne un objet d'**un autre document** (une porte vers le point d'arrivée d'une autre scène) | type du socle, dans `t3dd_ecs` (module `identity`), décrit par la réflexion (genre `object_link`) : un jeu s'en sert sans dépendre du module `scene` ; il se résout par `World::find_stable(object)` quand le document visé est chargé ; « non chargé » est un état que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` nomme |
| `AssetId` et `AssetRef` (seconde passe, DEC-145, T-IO-3) | `AssetId(u128)` : 128 bits **aléatoires**, sans date ni rang, forme textuelle de 32 chiffres hexadécimaux minuscules ; **défini dans `t3dd_base`** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.3, lot `core-L1`), parce que l'outil, la scène et les assets de P4 le nomment sans dépendre de l'ECS, et **réexporté** par `t3dd_ecs::identity` ; `AssetRef(AssetId)`, 16 octets, `Copy`, défini ici | un champ de composant `authored` qui désigne un asset (un maillage, une matière, un clip) | `AssetRef` et `AssetHandle` vivent dans le module `identity`, genre de réflexion `asset_ref` : la scène l'écrit tel quel, **jamais un chemin** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9) ; l'identité vient du fichier d'accompagnement de l'asset, que P4 conçoit (`docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`) ; aucun index par le monde (P4 tient le sien) |
| `AssetHandle` (seconde passe) | poignée générationnelle de session, 8 octets (`define_handle!`), `Copy` | un champ de composant `runtime` qui tient un asset chargé (la poignée du maillage dans le rendu) | déclarée dans le module `identity` pour que tous les chantiers parlent de la même poignée ; donnée par le registre d'assets de P4, jamais écrite dans un document ni envoyée sur le réseau (l'`AssetId` l'est) ; une poignée périmée se voit à la lecture, comme un `EntityHandle` |

**L'index des identités stables ne remplace jamais** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8, attente 6). Une identité
déjà présente dans le monde est refusée, jamais écrasée :

- dans un nœud exclusif (`insert_now`, `create_now`, `apply_creation_batch`, `insert_reflected`) :
  `EcsError::IdentityTaken { existing }`, rien n'est créé ni posé — la scène donne alors à la
  seconde entité son identité dérivée, comme son §3.8 le prévoit ;
- par un changement différé, qui ne peut pas rendre d'erreur à son auteur : le nœud de plan, qui
  tient l'index, retire l'ajout de `StableIdentity` (l'entité est créée, ou garde ses composants,
  sans cette identité), dans l'ordre de la clé, donc de la même façon à chaque partie ; il émet
  `world.identity_refused { entity, existing, system }` et le compte.

### 3.4 Le registre des types

Chaque module déclare ses types à son étape `declare` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7), par un ensemble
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

Au **gel** (avant la première frame, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` le gèle au même moment), le monde donne
à chaque type une **clé** `ComponentKey(u16)` : rang dans l'ordre (ordre de démarrage du
module, puis nom stable). **Une clé est locale à une construction** : elle dépend de
l'ensemble des modules présents (DEC-101), et un serveur sans fenêtre et un client n'ont pas les
mêmes modules, donc pas les mêmes clés. Elle ne sort donc jamais du processus : ni dans une
empreinte (§3.16 range par nom stable), ni dans un document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` écrit le nom stable),
ni sur le réseau (P9 négociera une table de correspondance par noms stables et empreintes de
forme, §3.13). Un doublon de nom
stable fait échouer le démarrage en nommant les deux modules. **Le nom stable commence par le
nom du module qui le déclare** (`physics.rigid_body` appartient au module `physics`) : le gel
le vérifie contre le champ `module` de l'ensemble (`ComponentSet::module`) et refuse un type
dont le préfixe ne correspond pas, en nommant le type et le module. `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.6 s'en sert
pour nommer un module absent sans autre table (confirmation de son attente 8). Un type n'entre plus après le
gel ; le rechargement à chaud de P7 regèle à une frontière de frame (nouvelles clés, ancien
monde converti par la réflexion) — c'est à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` de le concevoir, ce design rend
le gel recommençable.

### 3.5 Le stockage

**Archétype.** L'ensemble exact des types `dense` d'une entité, gardé comme un ensemble de
bits (`BitSet` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) sur les clés, plus la liste triée des clés. Les archétypes sont
créés à la demande, au point d'application, et ne sont jamais détruits pendant une session
(un archétype vide ne garde ni bloc ni colonne remplie : quelques dizaines d'octets). Les
passages d'un archétype à un autre (« ajouter `T` », « retirer `T` ») sont gardés en
arêtes dans l'archétype source : le second passage identique ne cherche plus rien.

**Un magasin par type de composant.** C'est le point qui distingue ce design des tables par
archétype (la forme de `hecs`) :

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
   cellule à emprunt dynamique par colonne (des emprunts atomiques, comme `hecs`, ou des
   fonctions `unsafe`). Le magasin par type garde donc les deux voies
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

Le cache de chaque niveau vient des faits de la topologie (`CpuTopology` de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
`CoreLevel::l1d_bytes` ; fait `cpu.levels` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`), lus au démarrage ; si le fait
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
colonne (`hecs` déplace toute la colonne quand elle grandit, lu dans sa
source : un pic au milieu d'une frame, D15). Le dernier bloc est le seul partiel. Un bloc vidé
est gardé en réserve par colonne (`ecs.chunk.spare_per_column`, défaut 1) pour qu'une
population qui oscille autour d'une frontière de bloc n'alloue rien ; le reste est rendu à
l'étape `trim` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.4). Les types sans taille (étiquettes) n'ont aucune colonne : ils
ne sont que dans l'archétype.

**Retirer une ligne : par échange.** La dernière ligne de l'archétype prend la place de la
ligne retirée, dans chaque colonne. Chaque archétype reste dense : seul son dernier bloc est
partiel. **Il n'y a donc rien à compacter**, jamais (grouper les blocs par valeur partagée demanderait un compactage budgété à
chaque frame : CL-19 ; ce design ne groupe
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
ligne, sinon le bloc (confirmé à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9, §3.12, pour la ligne) : la marque de ligne du
composant commutateur (ou, pour un type suivi par bloc, la marque du bloc) passe à la version du
nœud, avec les versions de son bloc, de sa colonne et de son type, comme toute écriture ; un
basculement qui ne change rien (allumer une ligne allumée) ne marque rien. Par commande
(`component.enable`, `component.disable`), c'est la version du nœud de frontière. Un lecteur qui
veut publier une entité quand son placement **ou** son appartenance à un ensemble change filtre
sur l'un **ou** l'autre : `AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>`
(un filtre « une de ces marques a bougé », §3.7) ; c'est ce que fait l'extraction de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour ses deux ensembles.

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
  1.99.1 à `apple-m2`, pas refait sur le commit mesuré).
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
  demande (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.7). **C'est lui seul qui découpe** ; ce design ne fixe ni
  taille de lot ni nombre de lots. Ce design ne promet **pas** qu'une plage revienne au même
  worker d'une frame à l'autre, ni que des plages voisines aillent à des cœurs qui partagent
  un cache : sous macOS, un worker n'est attaché à aucun cœur, donc à aucun cache
  (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.7, refus de l'attente 4). Ce qui est stable, ce sont les **blocs** ;
  sous Linux et Windows, où l'on peut épingler, l'ordonnanceur propose le réglage mesuré
  `task.range_affinity` (défaut `off`), conçu sans être mesuré ici.
- Aucun compteur partagé n'est écrit par ligne pendant un parcours : chaque tâche écrit ses
  propres blocs et son propre tampon (§3.8). Ce qui est écrit par un thread et lu par un autre
  pendant une étape (compteurs d'emprunt des magasins, versions de type et de colonne) est
  aligné par `CacheAligned` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : une **constante de compilation** de 128 octets sur
  `aarch64` et `x86_64` (un alignement de type ne peut pas varier à l'exécution) ; si la ligne lue
  au démarrage la dépasse, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` le signale (`memory.cache_line_larger`).

### Précisions de cette partie

Ces précisions complètent le texte de cette partie. Quand l'une contredit un passage plus haut, la précision l'emporte ; entre deux précisions, celle au numéro le plus haut l'emporte.

#### Précision 12 : Monde : défauts du deuxième tour d'ecs-L3

- **12.1** un changement de structure du monde se signale par un drapeau « changement en cours », seul sur sa ligne de cache, par exclusion croisée : le changement pose le drapeau, barrière, puis vérifie que les magasins visés sont libres ; une part emprunte sa propre cellule, barrière, lit le drapeau et rend `Busy` s'il est posé. Côté part, une seule lecture d'une ligne que personne n'écrit pendant une frame ; les deux opérations atomiques par magasin et par tâche du §3 restent les seules écritures *(§3, T-ECS-1)*
- **12.2** `reserve_rows(archetype, rows, group: Option<u128>)` réserve les lignes et la liste de blocs du groupe nommé par la valeur de sa clé (`GroupKey::group_value()` ; le groupe sans clé si `None`) ; aucune allocation ensuite pour ce groupe. La valeur et non la clé : `GroupKey` est `Copy`, donc pas un objet dynamique, et un paramètre générique obligerait à nommer le type à chaque `None` *(§4)*

#### Précision 22 : Changements différés : ce que l'écriture d'ecs-L5 a montré

- **22.1** les ressources et les événements se déclarent par un `ResourceSet` à part (`TypeRegistry::declare_resources`), pas par deux champs neufs de `ComponentSet` : les déclarations existantes (`t3dd_scene`, lots en cours) ne changent pas *(§4)*
- **22.2** `World` implémente `WorldRead` et `WorldAccess` dès L5 (`drain_sent_commands` en a besoin) ; `StorageReadView` reste à L8 *(§14)*
- **22.3** `extract` ferme la sélection par les liens `follow` seuls jusqu'à L7 (la hiérarchie), exige un lot vide, et **déplace** les valeurs en mode `Move` (jamais une copie suivie d'une destruction : à corriger à la relecture complète, DEC-080) *(§3 (extraction))*
- **22.4** `EcsFacts.step_nanos` : la durée nominale du pas, base du budget d'horloge d'un lot `Service` *(§9)*
- **22.5** le nœud de plan applique lui-même la table des entités, les magasins par clé, les liens et les identités (et, en `remote`, l'autorité et `Predicted`), qu'il relit pour les enregistrements suivants ; le nœud 3 n'écrit que le journal et les observateurs ; `on_destroy` se consulte à la destruction *(§3 (application))*
- **22.6** `World::set_local_machine` ; `WorldSeed([0,0])` naît avec le monde et `set_world_seed` pose la vraie graine ; `PlayersResource` et `BoundaryReadsResource` sont déclarées par le socle et insérées par le conducteur (`frame-L3`) *(§3.16)*
- **22.7** `ReduceInOrder` : un arbre par groupe, puis la somme des groupes et des archétypes dans l'ordre *(§3)*
- **22.8** `RemovedRowSink`, `RecordCheck` et `StructureObserver` exigent `Sync` (`WorldRead: Sync`) *(§3.16)*
- **22.9** `apply_nodes` et `trim_nodes` prennent `&FrozenTypes` ; le monde est l'entrée possédée d'un lot (`impl RunInput for World`) : `frame-L3` s'y accorde *(§3, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`)*
- **22.10** `set_ref` prend une `ComponentKey` en plus du chemin du champ *(§4)*
- **22.11** l'API du différé reste interne (`add_writer(SystemId)`, `set_lanes`, `begin_writes`, `write_deferred`) jusqu'au paramètre de système de `ecs-L6`, qui la rend publique et traite les sous-passes *(§14)*
- **22.12** `create_n` et `insert_matching` copient côté file de valeurs ; un type qui ne se copie pas est refusé (`NotCopyable`) *(§4)*
- **22.13** la copie de retour en arrière de `PlayersResource` passe par `PlayerTable::copy_into` (`t3dd_command`), sans allocation (à corriger à la relecture complète : `clone_from` alloue) *(§3.16)*
- **22.14** les commandes envoyées par les systèmes sont drainées au nœud 1 même si leur voie est encore à l'état `WRITTEN` *(§3)*
- **22.15** fichiers hors de la liste d'`ecs-L5`, permis : les correctifs de L3 et L4 (`storage/**`, `registry/**`, `entity/**` dont `entity/pairs.rs` pour les liens ordonnés, `change/step.rs`, `lib.rs`, `Cargo.toml`, `tests/common/machine.rs`), le dossier `tests/l5_world/`, la dépendance de test `t3dd_topology`, la page `docs/help/en/world/deferred-changes.md` *(§14)*
- **22.16** `world_batch_cut_by_rows` tourne sans ordonnanceur (`apply_creation_batch` est exclusif) ; son invariance se prouve par la taille de bloc et la vitesse de la machine *(§14)*
- **22.17** (DEC-080, demande de `scene-L8`) lecture typée publique de l'identité stable d'une entité : `World::stable_id_of(&self, EntityHandle) -> Result<Option<StableId>, EcsError>` (place de l'entité, puis la colonne d'identités en lecture partagée ; ni emprunt exclusif, ni réflexion, ni allocation), dans `entity/world.rs` (permis par le point 15) ; écrite par `ecs-L5` pendant sa relecture complète, avec un test (identité posée, entité sans identité, entité détruite) *(§3, §4)*

#### Précision 23 : Changements différés : décisions de la relecture d'ecs-L5

- **23.1** **un plan d'application ne laisse jamais le monde à moitié changé** : une réserve d'entité refusée (`ecs.entity.max` atteint) rend la création refusée et comptée, le plan continue ; si le plan rend quand même une erreur, les pas déjà planifiés vont aux magasins (`finish`) avant l'erreur, et l'abandon du pas les rejoue ; tout ce qui peut échouer au rejeu d'un magasin (valeur copiable, valeur présente) se vérifie au plan, et un rejeu qui échoue au milieu reprend au premier pas non fait, les magasins suivants rejoués quand même, la fin de l'application faite *(§3 (application))*
- **23.2** en `remote`, les opérations en masse (`destroy_matching`, `insert_matching`, `remove_matching`) et la cascade `DestroySource` contrôlent l'autorité entité par entité : un changement d'une entité étrangère est retiré et compté, comme les changements d'une seule entité (§3.17.1) *(§3.17.1)*
- **23.3** `create_n` d'un type dont la file de valeurs ne copie pas est refusé au rédacteur (création multiple entière, comptée), jamais au magasin *(§4)*
- **23.4** **`CreationBatch`** : un handle local porte sa section et sa ligne (jamais un rang global qui dépend du remplissage) ; chaque section tient son nombre de lignes, fixé à la préparation et figé ensuite (une entité sans colonne compte une ligne) ; `extract` prend ses références locales au lot (une seule numérotation) ; un lot fait pour d'autres types que ceux du monde (`FrozenTypes::stamp`), ou aux colonnes inégales, est refusé avant toute ligne (`WrongType`) ; `World::cancel_creation_batch` rend les handles réservés non appliqués (chargement annulé) ; une ligne hors de tout groupe est refusée au premier appel ; un lien dont une extrémité est refusée est compté et retiré ; les liens faits sortent de la liste *(§3 (lots))*
- **23.5** `extract` en `Move` **déplace** (point 22.3, `take_detached`) et ferme d'office la sélection par les liens `DestroySource` vers une entité choisie (ces entités partiraient de toute façon), comptées dans le rapport ; les liens entrants d'une entité hors sélection, perdus, sont comptés (`incoming_links_dropped`) ; une seule application signalée aux observateurs pour toute l'extraction *(§3 (extraction))*
- **23.6** le drainage d'une voie encore `WRITTEN` (point 22.14) joue les commandes dans l'ordre de la clé (ligne, rang) : le bloc est trié une fois, à sa fermeture, pour ses deux lecteurs *(§3)*
- **23.7** **une version par copie de réglages** (§3.10 tel qu'écrit) : changer un jeu de réglages ne réveille que les systèmes qui le lisent, et `written_in` ne compte que lui. Un système lit un jeu par le paramètre `SettingsRead<'_, S>` (demande 247) : il reçoit la copie de son monde, donc la valeur propre à sa piste quand elle existe. Le nœud compare la version de cette copie à celle de son dernier tour, après une seule lecture atomique tant qu'aucun réglage du monde ne change. Le système ne garde pas sa piste éveillée. Essai : `a_system_follows_the_settings_of_its_world` *(§3.10)*
- **23.8** la clé du générateur suit `WorldSeed` à chaque écriture (insertion, retrait, restauration du retour en arrière), pas seulement `set_world_seed` ; `resources_written_in` voit aussi une ressource écrite hors des nœuds (commande au nœud 1, table des joueurs) *(§3.16)*
- **23.9** le vidage S5 d'un magasin garde au moins les morceaux promis par une réserve (`promised`) ; le compte de mémoire tenue (`held`) de l'application compte toutes ses listes, et `trim` rend `doomed`, `touched`, et rien tant qu'un plan est en attente *(§3, §9)*
- **23.10** `PlayerTable` et `BoundaryReads` sont des ressources du monde par eux-mêmes : les types d'enveloppe `PlayersResource` et `BoundaryReadsResource` et le mécanisme `Wrapped` disparaissent (un seul chemin pour une ressource) ; `RollbackCopy` s'implémente sur `PlayerTable` (copie par `copy_into`, sans allocation) ; ces noms se lisent ainsi partout où `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` citent les anciens ; écrit par `ecs-L5` avec l'exception de `t3dd_command` qu'il demande *(§3.16, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`)*
- **23.11** les copies de réglages du monde passent par `PublishedCopies`, ce qui demande à `t3dd_settings` de dire, jeu par jeu, s'il a été appliqué ou refusé, et de garder les champs changés (`into_sets` ne les jette plus) : écrit par `frame-L3`, qui dépose les copies dans le monde (`SettingsFanout::deposited`), avec l'exception dans `t3dd_settings` *(§3.10, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)*
- **23.12** ce que le tour 3 de la relecture d'`ecs-L5` a tranché : un plan arrêté au milieu d'un bloc rend les numéros d'entité réservés par ses créations non planifiées ; un `set_ref` vers un champ en lecture seule est refusé, et un champ que la valeur n'a pas à l'écriture (autre variante) est compté refusé sans monter la version de son type ; ce qu'un appel de `write_queued_now` a appliqué reste lisible après son erreur par `World::last_apply_report(&self) -> &ApplyReport` (la signature de `write_queued_now` ne change pas) ; `extract` en `Move` trouve les marqueurs de chaque section une fois *(§4, §3)*
- **23.13** ce que la conformité d'`ecs-L5` a tranché : **borne de `ecs.entity.max`** : 2³² − 1 − 2¹⁶ (4 294 901 759) au lieu de 2³² − 1, parce que les 2¹⁶ index juste sous `u32::MAX` sont les références locales d'un `CreationBatch`, une par section (`MOST_SECTIONS` = 2¹⁶, point 4) ; le §9 et le §3 se lisent ainsi ; constantes du §9 : `MOST_SECTIONS`, `REFERENCE_DEPTH`, `PENDING_GENERATION_BASE`, `LOCAL_TOP` (constantes de format, pas des réglages : elles fixent la forme des index) ; **un lien `ordered` déclaré à la main** (`RelationDecl::ordered` par `with_relation`) sans clé d'ordre est refusé au gel, avec sa raison ; **l'API du différé est publique dès `ecs-L5`** (`add_writer`, `set_lanes`, `begin_writes`, `write_deferred`) : les tests d'intégration et les outils s'en servent ; le manuel la présente comme l'API de bas niveau, et dit que le paramètre de système d'`ecs-L6` (qui traite les sous-passes) est la façon ordinaire d'écrire (le point 22.11 se lit ainsi) ; tests d'allocation demandés en plus : l'émission et la lecture des événements, et la copie des réglages au pas 1c, n'allouent rien (`*_allocates_nothing`) ; **le test d'identité entre architectures** (§13 question 4, B5 `prep-ecs-xarch`) est écrit à `ecs-L5` : 100 pas d'un monde dont les systèmes n'emploient que les maths de `t3dd_math`, empreintes par composant comparées à des empreintes de référence versionnées (un bit d'écart échoue) ; joué ici sur la machine du moment, puis par l'étape de CI `xarch-identity` (`core-LT7`) sur arm64, x86-64 et `wasm32-wasip1` ; exceptions de fichiers d'`ecs-L5` : `crates/t3dd_scene/tests/diff.rs` (suite mécanique d'un changement d'API) et la ligne du sommaire de `docs/help/en/README.md` ; demande à `ecs-L8` : `WorldSeed` est opaque aux commandes génériques de ressources, donc une commande dédiée la pose (rejouer une partie demande de poser la graine) *(§3, §4, §9, §13, §14)*
- **23.14** ce que les corrections de la conformité d'`ecs-L5` ont montré : le test d'identité entre architectures (cible `l5_architectures`, empreintes de référence dans `tests/l5_architectures/reference.txt`) se joue **avec `t3dd_math/deterministic`** (`required-features`), seule voie dont le §3.16 point 2 promet l'identité d'une architecture à l'autre ; l'étape `test-all-features` le joue, et l'étape de CI `xarch-identity` de `core-LT7` passe cette option (demande à `core-LT7`) ; le total rendu par les nœuds du vidage S5 vit dans le monde et se lit par `World::take_trimmed_by_nodes()` (plus de compteur partagé) ; demande à `ecs-L8` : déclarer `ecs.entity.max` avec `ENTITY_MAX_MAX` pour maximum (une valeur hors plage est refusée par le registre, jamais ramenée en silence) *(§3.16, §9, §14, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`)*
- **23.15** ce que le tour 6 de la relecture d'`ecs-L5` a tranché : le gel refuse une clé d'ordre dont le type n'est pas celui du composant (`order_type`, gardé par `with_ordered_relation::<T>`, comparé comme la clé de groupe), et une clé d'ordre posée sur un lien qui ne se dit pas ordonné ; le manuel dit les trois refus d'un lien ordonné ; exception de fichier à `ecs-L5` : `crates/t3dd_frame/tests/l2_common/mod.rs`, une ligne `step_nanos` (le champ d'`EcsFacts` ajouté par L5), suite mécanique de la fusion de `frame-L2` ; demande au lot qui branche le vidage S5 dans l'image : lire `World::take_trimmed_by_nodes()` après les nœuds et l'ajouter au compte du stockage *(§3, §14)*

#### Précision 25, suite 3 : Tout est réglable : valeurs en dur levées avant la fusion de `core-LT5` (DEC-236)

- **25.34** (premier tour de relecture complète de `levee-ecs-b`, 2026-11-27 ; précise les points 2, 30 (b), 31 (c), 32 (a) et 33 (a)) (a) **`apply_rules` et `apply_step_facts` se refusent dans un pas ouvert** (l'erreur `StepOpen` qui existe) : ce sont des appels de frontière ; la place du journal ne grandit jamais dans un pas, même appelée par un système exclusif. De même `require_log_window` et `reserve_log` (second tour) : refusés dans un pas ouvert. (b) **Une place du journal que la mémoire refuse est un refus rendu** (`Full`) : le monde garde alors ses règles d'avant, entières ; rien n'est avalé pour allouer plus tard dans un pas. (c) **Le mode d'autorité : le dernier appel l'emporte.** Un appel direct à `set_authority_check`, fait sans graphe lié, remplace aussi le mode reçu par les réglages qui attendait : plus rien n'attend, et l'état du monde le montre. Le mode en attente se lit de l'état du monde par un champ, pas par un texte, et directement par `World::authority_check_waiting()`, qui lit ce seul champ sans construire l'état du monde (l'état le montre par cette même fonction) : le lot de service s'en sert pour le prendre (il délie, appelle `set_authority_check` avec ce mode, prépare à nouveau ses graphes : précision 24 point 39 (h), `frame-L3`) ; aucun hôte ne refait les règles pour cela. Le registre reste la source du mode (second tour) : un mode posé par un appel direct qui contredit le registre vaut jusqu'au prochain delta `ecs.*`, qui remet celui du registre ; la documentation de `set_authority_check` le dit. (d) **Une taille de bloc laissée à la règle reste à la règle** quand un ensemble `ecs.*` change : les règles tirées des copies gardent l'origine que le registre transmet (point 30 (b)) ; `RulesApplied` ne dit changé que ce qui change. Cette origine se lit dans les copies (`PublishedCopies::sets_with_origin`, [API des réglages](../001-socle-du-moteur-et-reglages/170-reglages-api-publique.md)) ; le monde ne la devine jamais en comparant la taille à celle de la règle. Une taille écrite égale à celle de la règle est donc une taille donnée. Une origine qui change seule corrige `World::rules` sans nommer de champ dans `RulesApplied`, sans monter la version de la copie et sans recalculer la taille. Quand la règle du registre donne une autre taille, le monde la prend telle quelle et la dit toujours venue de la règle (`EcsRules::chunk_ruled_bytes`). Le monde principal lit la même origine à sa création. (e) **La taille de bloc résolue se calcule une fois**, à la création du monde et quand ses règles sont prises ; la création d'un archétype et l'état du monde la lisent : rien n'est recalculé quand rien ne change. (f) Le banc d'un système seul qui se voit refuser un changement de mode d'autorité retrouve ses systèmes préparés avant de rendre le refus : aucun système « laissé de côté » sans erreur. (g) Les textes disent vrai : « rien n'est alloué » devient « rien, sauf la place du journal quand sa fenêtre grandit, à la frontière » ; le refus d'une demande de lecteur dit la plage réellement admise ; la ligne de journal d'un refus de règles dit le réglage, la valeur et la plage. (h) Tests : chaque champ des règles a son refus hors plage ; chaque réglage `ecs.*` a son effet en marche, un archétype neuf prenant la taille neuve ; la demande d'avant d'un lecteur reste après un refus. (i) (conformité finale) **Un refus par la voie des réglages, par manque de mémoire** (`Full`, la place du journal) : les copies `ecs.*` du monde portent déjà la valeur neuve, le monde garde ses règles d'avant, entières ; l'écart est dit au journal, et le delta `ecs.*` suivant refait les règles depuis les copies ; ce cas ne naît que d'une pénurie de mémoire, et le monde lui-même n'est jamais à moitié changé (l'emprunt du graphe des archétypes se prend avant la réservation de la place). La règle des lignes d'un bloc ne garde aucun `max` qui recopie une borne. Une insertion à l'unité lit la déclaration du composant une seule fois. (j) (troisième et quatrième tours de relecture) **Le refus de la fenêtre qu'un lecteur du journal demande a sa variante**, `EcsError::WindowOutOfRange`, sous le même code `ecs.rules_out_of_range` : son texte dit que la plage est celle d'une demande, pas celle du réglage ; le texte d'un refus de règle dit « la plage admise ici », vraie aussi quand un champ est borné par un autre (`ecs.chunk.min_rows` au-dessus de `ecs.chunk.max_rows`) ; aucun texte formé hors d'un refus. Un changement de groupe et un ajout de composant prennent la fonction de groupe de la déclaration que l'appelant tient. Lot : `levee-ecs-b` ; (c) `frame-L3b` pour la prise du mode au lot de service (`002-boucle-d-image/004-point-de-service-et-publication.md` A12.69) *(§3.5, §3.7, §3.10, §4)*

#### Précision 54 : Ajout de plusieurs types droit à l'archétype d'arrivée

Les fichiers du lot, fixés à son départ comme le dit sa ligne du plan, et la règle qui remplace la marche type par type. 

- **54.1** **Les fichiers du lot.** Sous `crates/t3dd_ecs/` : `src/registry/archetype.rs` (`ArchetypeGraph::step_set`, qui remplace `step_removing` ; `Archetype::added_sets` et `removed_sets`, qui remplacent `removals` ; `found_or_created` cherche par une tranche ; `rekeyed` réécrit les deux tables ; l'essai `the_edge_of_a_set_is_kept`, qui remplace `the_edge_of_a_set_removed_is_kept`), `src/entity/world.rs` (`step_archetype_set`, `step_archetype_adding`, `arrive_adding` qui remplace `step_companions`, `StageValues::arrive`, `AddValues::arrive`, la liste `World::adding` et sa place refaite par `rekey`, `remove_all` et `remove_dense` par l'ensemble trié, `WorldCells::missing_companion` partagé par `place_dense` et l'insertion différée, `reserve_chunks`), `src/deferred/batch.rs` (la préparation d'une section, dans la liste `World::adding`), `src/deferred/plan.rs` (`ApplyState::adding`, comptée par `held` et rendue par `trim`, et son essai `held_counts_every_list_and_trim_waits_for_the_plan` ; la création différée ; l'insertion d'un type avec son compagnon), `tests/arrival_at_once.rs` (neuf) ; `docs/help/en/world/queries.md` (`insert_all_now` ne fait aucun archétype en chemin ; `reserve_rows` réserve une fois un type nommé plusieurs fois) et `docs/help/en/world/deferred-changes.md` (une création différée qui donne un type deux fois est refusée et comptée dans `refused`) ; **hors de la ligne** : `tests/l6b_world/classes.rs` (point 5). **Fichiers partagés avec `ecs-L8b`** (pas lancé) : `src/entity/world.rs`, `src/deferred/plan.rs`, `src/deferred/batch.rs` ; la ligne du plan plaçait ce lot après `ecs-L8b` s'ils se croisaient ; l'agent qui conduit l'a lancé avant : `ecs-L8b` reprend `develop` après sa fusion *(§14)*
- **54.2** (**remplace** la précision 53 point 5, « `ArchetypeGraph::step_removing` » et « L'ajout de plusieurs types […] non corrigé ici ») **Un passage de plusieurs types, ajoutés ou retirés, va droit à l'archétype d'arrivée** : `ArchetypeGraph::step_set(from, keys, add, …)`, les types triés par l'appelant (un ordre rompu est une faute de l'appelant, vérifiée par une assertion de débogage) et aucun deux fois (`DuplicateComponent` sinon), cherche d'abord l'arête gardée de cet ensemble (`added_sets` ou `removed_sets` de l'archétype de départ : une table par sens, trouvée par la tranche de l'appelant, **sans allocation**), sinon l'archétype par son ensemble de types (`by_keys`, trouvé lui aussi par une tranche), qu'il crée au besoin, puis garde l'arête. Un seul type passe par `step` et son arête d'un type ; aucun type rend l'archétype de départ. Depuis l'archétype vide, l'ensemble ajouté **est** l'archétype d'arrivée : il est trouvé par `by_keys` et aucune arête n'est gardée (sans cela, l'archétype vide aurait une arête par forme de naissance, en double de `by_keys`). **Aucun archétype intermédiaire vide** : un ajout de *n* types en fait un au plus, au lieu de *n*, et ne pèse plus sur la borne des archétypes que par l'archétype d'arrivée. Le passage repris lit une table et n'alloue rien ; le premier passage alloue l'ensemble d'arrivée et la clé de l'arête, une fois par couple (archétype de départ, ensemble). **La liste `removals` de la précision 53 devient une table** : elle n'avait d'autre borne que le nombre d'ensembles distincts retirés d'un archétype, et sa lecture grandissait avec elle ; la table se lit en un temps qui ne dépend pas du nombre d'arêtes *(§3.5, §3.12)*
- **54.3** **Le code commun est écrit une fois** (DEC-265) : `step_archetype_set` (`world.rs`) tient les colonnes de l'arrivée avant une création (`Change::hold` des types d'arrivée et des types passés) et fait les colonnes d'un archétype neuf (`make_columns`) ; `step_archetype` (un type) et `step_archetype_adding` (un type et, s'il y a lieu, son compagnon, en un pas : `World::insert_now` et l'insertion d'un type par l'écrivain différé) l'appellent ; le retrait de plusieurs types (`remove_dense`) aussi. `arrive_adding` ajoute à l'ensemble d'arrivée le compagnon de chaque type qui en demande un, quand ni l'archétype de départ ni l'ensemble ne l'a déjà, le dit à l'appelant (sa valeur de départ posée, son enregistrement), trie l'ensemble, puis fait le pas unique (`step_archetype_set`) : la naissance immédiate (`StageValues::arrive`), l'insertion de plusieurs types (`AddValues::arrive`), la naissance différée, la préparation d'une section d'un lot de création et une réserve de lignes (`reserve_rows`) l'emploient. Chaque marche range les types denses qu'elle donne dans une liste gardée (`World::adding`, place de tous les types faite à la création du monde et refaite par `rekey` ; `ApplyState::adding`, qui garde sa place d'une application à l'autre ; la préparation d'une section d'un lot de création reprend `World::adding`), puis fait **un** pas. **Les doubles.** Une naissance différée est jugée, avant que ses valeurs soient lues, par `gives_a_type_twice` (`plan.rs`) : chaque type, dense ou rangé par entité, noté d'un bit (`ApplyState::given`) jusqu'au premier revu, puis les seuls bits notés retirés : le coût suit la naissance, jamais le nombre de types du monde, et l'ensemble est vide entre deux naissances. Un type donné deux fois est refusé comme `create_now` le refuse (avant ce lot, deux valeurs d'un type rangé par entité passaient, la seconde prenant la place de la première). Une création de plusieurs copies d'un modèle (`create_n`) juge le modèle **une fois** pour toutes ses copies. La place de `given` est faite pour tous les types au début d'un plan et, à un `rekey`, à côté du monde (`ApplyRoom`, avec celle des files de compagnons, `filled.keys`, qui grandissait elle aussi à la première application après un `rekey` qui ajoute des types) ; elle est comptée par `held` et rendue par `trim`. Une identité stable déjà tenue n'est comptée (`identities_refused`, le refus de l'identité) et dite au journal (`world.identity_refused`) qu'avec la naissance, juste avant de la compter (`created`), quand plus rien ne peut échouer : une naissance refusée ou en échec n'en dit rien. `remove_all` juge ses clés une à une dans l'ordre donné, la sorte du type puis le double (un bit par type vu, `World::seen`), avant de chercher l'entité et d'ouvrir un changement : `[a, a, lien]` rend `DuplicateComponent`, `[lien, a, a]` `WrongType`, une poignée périmée `DuplicateComponent` et non `Stale` ; puis il copie les clés dans `World::adding` et les trie : les enregistrements `Remove` gardent l'ordre donné. Une réserve de lignes qui nomme un type plusieurs fois le réserve une fois, comme avant ce lot : `reserve_rows` garde chaque type la première fois qu'il le juge (un bit par type vu, `World::seen`) dans `World::adding`, puis trie l'ensemble une fois : il ne tient donc jamais plus de types que le monde n'en a ; les types qui demandent un compagnon sont pris du même ensemble sans double (`World::wanting`), et `reserve_chunks` vérifie en débogage que l'ensemble est trié, sans double. **`World::adding` ne grandit jamais** : sa place est faite pour tous les types, et ni `remove_all` ni `reserve_rows` n'y mettent un type deux fois *(§3.5, §3.12)*
- **54.4** **Ce qui ne change pas** : l'ordre des enregistrements (les valeurs dans l'ordre donné, puis les compagnons), les refus et le moment où ils tombent (avant que rien ne bouge ; dans une insertion ou une naissance immédiate et dans un retrait de plusieurs types, un double est refusé à la clé qui le répète, dans l'ordre donné), sauf trois changements dits au point 3 : deux valeurs d'un type rangé par entité dans une naissance différée sont refusées ; une identité déjà tenue n'est plus comptée pour une naissance refusée ; **dans une naissance différée, le double est jugé avant toute autre chose**, sur les seules clés, avant qu'aucune valeur soit lue. Ce troisième changement est voulu, et accepté par l'agent qui conduit le 2026-12-10 : les valeurs n'étant alors jamais lues, aucune erreur interne de leur lecture n'est cachée, elle n'a simplement pas lieu ; et une création qui donne un type deux fois aurait été refusée de toute façon. Restent : les valeurs posées, un seul déplacement de ligne par insertion de plusieurs types. Hors de ces trois changements, le seul effet visible est le compte des archétypes, et leur ordre de création : un archétype qu'une marche type par type faisait en passant n'existe plus avant qu'une entité y entre *(§3.5)*
- **54.5** **Un essai qui lisait l'ordre d'avant** : `resim_setup_filters_predicted` (`tests/l6b_world/classes.rs`) voulait que l'archétype des deux joueurs reçus (`Body`, `Reach`) soit parcouru le premier ; il ne l'était que parce que les naissances des corps prédits (`Body`, `Reach`, `Predicted`) le faisaient en passant. Les deux joueurs reçus naissent désormais d'abord ; ce que l'essai vérifie (seuls les corps prédits ici et allumés bougent, le système dérivé lit tout) et ses valeurs attendues ne changent pas *(§12)*
- **54.6** **Essais** (`tests/arrival_at_once.rs`, sauf mention) : un ajout de trois types ne fait qu'un archétype et, refait, aucun : `three_types_added_at_once_make_one_archetype` (`insert_all_now`) ; de même pour une naissance (`a_birth_of_three_types_makes_one_archetype`, les types dans un autre ordre la seconde fois), un type et son compagnon (`a_type_and_its_companion_make_one_archetype`, `insert_now`), une réserve (`a_reserve_of_three_types_makes_one_archetype`, avec un compagnon), une naissance différée (`a_deferred_birth_of_three_types_makes_one_archetype`, avec un compagnon), un type et son compagnon par l'écrivain différé (`a_deferred_type_and_its_companion_make_one_archetype`) et un lot de création (`a_batch_of_three_types_makes_one_archetype`, avec un compagnon) : **les sept échouent avec le code d'avant, vérifié** (un à trois archétypes de plus). Aucune allocation en régime établi, après 32 768 tours d'échauffement, le journal à son plancher (précision 47), 256 tours mesurés : `three_types_added_at_once_allocate_nothing`, `a_birth_of_three_types_allocates_nothing`, `a_deferred_birth_of_three_types_allocates_nothing`, `a_deferred_type_and_its_companion_allocate_nothing` (un type et son compagnon par l'écrivain différé, `step_archetype_adding`). Un lot de création alloue ses propres listes à sa première application (les lignes couvertes, la place de chaque ligne : six allocations par lot, quel que soit le nombre de ses types) : `a_batch_of_three_types_allocates_no_more_than_a_batch_of_one` montre que l'archétype d'arrivée d'une section de trois types et d'un compagnon n'y ajoute rien. Le graphe : `the_edge_of_a_set_is_kept` (`src/registry/archetype.rs` : trois types ajoutés à l'archétype vide en font un, sans arête gardée ; un ensemble retiré puis rajouté garde une arête par sens, reprise sans recherche ni création ; les arêtes suivent les clés neuves de `rekeyed`) et `a_set_with_a_type_twice_is_refused` (rien de créé ni de gardé) ; les refus : `a_deferred_birth_of_a_type_twice_is_refused_when_met` et `a_removal_of_a_type_twice_is_refused_before_the_entity_is_found` (aussi `[a, a, lien]`, et 64 clés refusées sans allocation pendant l'appel), `a_keyed_type_given_twice_is_refused` (immédiat et différé), `a_reserve_of_a_type_named_again_reserves_it_once` (`[a; 4]` et `[a; 64]` réservent `{a}`) (`tests/arrival_at_once.rs` ; les quatre échouent avec le code d'avant le second tour de relecture, vérifié) ; `a_model_of_many_copies_is_judged_once` (`src/deferred/plan.rs` : seize copies d'un modèle, une naissance et une naissance d'un type deux fois font trois jugements, l'ensemble vide ensuite) ; `a_deferred_birth_after_a_rekey_past_64_types_allocates_nothing` (`tests/arrival_at_once.rs` : un `rekey` qui ajoute 64 types, puis une naissance différée mesurée : 0 allocation ; 2 avec le code d'avant le troisième tour, vérifié) *(§12)*

#### Précision 67 : Module ecs en constante publique ; noms tenus par déclaration

- **67.1** **`t3dd_ecs::MODULE_NAME`** (neuf, public, `ModuleName("ecs")`, à la racine de la crate, de la forme de `t3dd_gpu::MODULE_NAME`, `t3dd_link::MODULE_NAME`, `t3dd_platform::MODULE_NAME`) : le module auquel appartiennent les nœuds du monde et pour lequel la façade inscrit ses ensembles. Les nœuds différés le prennent au lieu de leur constante privée `MODULE` (`deferred/nodes.rs`), la façade au lieu de `ECS_MODULE` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur` (archive)), le module des ressources de la fondation (`FOUNDATION_RESOURCES`, `resource/mod.rs`) et les essais qui inscrivent les ensembles de l'ECS aussi (`settings/world.rs`, `tests/l7_spatial/settings.rs`, `tests/l7c_spatial.rs`, et ceux du gabarit des pas de `t3dd_frame`, `step/template.rs`) ; le canal `"ecs"` du journal (les lignes `journal!` de la crate) reste écrit : un canal est un autre nom que le module, hors du sujet de ce lot *(`crates/t3dd_ecs/src/lib.rs`, `deferred/nodes.rs`)*
- **67.2** **Les noms de réglages et de faits de l'ECS tenus par leur déclaration** : les lectures des règles dérivées (`ecs.chunk.*`, `ecs.log.*`) et les noms que citent les refus et les essais (`settings/world.rs`, `registry/rules.rs`, `registry/error.rs`, `change/log.rs`) prennent `<CHAMP>_NAME` de l'ensemble qui les déclare (`001-socle-du-moteur-et-reglages/236-reglages-decision-058-le-nom-de-chaque-reglage-une-constante-une-le.md`) et `fact_names` (`cpu.levels`, `memory.page_bytes`, `memory.allowed_bytes`) ; les copies locales `L1_FRACTION`, `UNREAD_L1D`, `MEMORY_FRACTION`, `DERIVED_FLOOR`, `DERIVED_CAP`, `MIN_ROWS` et `MAX_ROWS` de `settings/world.rs` s'en vont. Gardés écrits : les noms que prend `build_setting!` (`ecs.deferred.reference_depth`, `ecs.deferred.judged_room`, `ecs.deferred.cached_types`, un littéral pour la variable de construction) et `passes = "…"` de `#[system]`, que la macro de l'ECS veut texte *(`crates/t3dd_ecs/src/**`)*
- **67.3** **Précision du §3 (table des plateformes, ligne « ligne de cache »)** : le fait lu est `cpu.cache_line_bytes`, celui que déclarent les faits ; « `memory.cache_line_bytes` » y est un ancien nom, qu'aucun fait ne porte (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur` (archive) point 2) *(§3)*
- **67.4** **Ce qui change de visible** : rien *(—)*
- **67.5** **Coût** : aucun *(§6)*

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs.
