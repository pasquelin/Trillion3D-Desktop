# scene — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 2/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après le tour d'accord final des sept designs (treize points tranchés par l'agent qui conduit le
chantier), sa relecture de la première passe, puis les réponses des autres designs reçues pendant
la passe, lues sur `develop` : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `1d68a3f`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `41e2b07` et `13e9e7f`,
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `391a616`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `104e545`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `5734fe3`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `13a337d`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| `001-scene-sommaire-et-validation.md` A1 module ; historique au socle ; `undo`, `redo` | module « sous réserve de la réponse » (question 1) ; la pile générique vit dans `t3dd_command` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2), ce design fournit les pas de scène et ne possède plus le domaine `history` ; verbes retenus ; le moyen d'un module présent en développement et absent du jeu livré est celui de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 (`only_in = development`) | §3.1, §3.2, §3.14, §4, §9, §14 |
| `001-scene-sommaire-et-validation.md` A2 R1 et lot de service | l'application en volume est le **nœud S4 « projection de scène »** du lot de service de chaque piste (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) : `apply_pending(track, &mut World, budget)`, sous `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot ; sans session prêtée : tout l'état par piste vit dans le monde ; le nœud 1(e) de la frontière n'est pas employé ; `at_once` n'est permis que pour une piste en pause, et ce qu'il fait aux autres pistes et à l'étage d'images est écrit ; une piste créée pour un document naît en pause au nœud S2, la scène la relance (`scene.load.resume`) | §3.11, §3.12, §3.15, §4, §5, §9 |
| `001-scene-sommaire-et-validation.md` A3 un seul lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect`, lecteur à événements sans `serde` : la couche de syntaxe de la scène lui passe les événements de `toml_parser` ; l'écriture passe par `Reflect::visit` ; `t3dd_scene` ne dépend plus de `serde` ; même analyseur de base que les réglages (`toml_edit` est bâti sur `toml_parser`), versions épinglées ensemble ; deux couches pour la taille des fichiers | §3.1, §3.4, §4, §10, §11 |
| `001-scene-sommaire-et-validation.md` A4 réglages à la forme de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3 | `machine = none` avec sa raison, ou `derived(…)` ; budgets en fraction du pas ; `scene.edit.inline_projection_max_changes` retiré ; **`history.max_bytes` ne dépend pas de la mémoire** (`machine = none`, défaut de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; `scene.load.max_concurrent` (d'abord dérivé des unités disponibles ; **sa seule forme depuis, au §9** : `machine = none`, défaut 2, avec sa raison — un chargement occupe déjà tous les workers ; passe de cohérence du 2026-11-19) ; ajoutés : `scene.load.resume`, `scene.projection.outbox_max_bytes` | §9 |
| `001-scene-sommaire-et-validation.md` A5 les cœurs | les travaux de décodage, de résolution et de préparation sont **écrits en pas**, reprenables, sans entrée-sortie, `should_yield()` à chaque objet, sous `task.background_step_budget_fraction` (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.13) : les workers de frame les prennent entre deux exécutions ; gros blocs à la famille de service | §3.12, §5 |
| B1 un document, plusieurs pistes | le document vit dans le **monde de sa piste d'édition** (ressource privée) ; ligne définitive de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15 écrite ; la commande nomme sa piste dans l'enveloppe (piste principale par défaut, `scene.wrong_track` sinon) ; les autres mondes reçoivent des **paquets** comme **suites internes** dans leur file datée, ce qui les inscrit au relevé des appels et les rejoue à leur pas ; accès à la ressource par fermeture (`with_resource_mut`), en trois temps sans allocation | §3.11, §3.15, §4, §5, §9, §11 |
| B2 ajouter un champ | un champ ajouté ou retiré ne demande pas de version : défaut pris à la lecture, signalé, gravé au prochain enregistrement ; seule une conversion que la lecture ne peut pas deviner demande une version et un pas ; gestes comptés ; le contrôle de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` est resserré (accepté) | §3.5, §3.7, §1, §11 |
| B3 relire le texte ; durée d'ouverture | cache local pesé : attendu de P4 (le cook), clé définie ici ; banc annoncé `bench/scene-files` (B9) : budget à fixer par la mesure | §3.12, §12, §1 |
| B4 durabilité sous macOS | lue dans le source de la bibliothèque standard (1.99.1) : `sync_all` et `sync_data` font `F_FULLFSYNC` ; page `fcntl(2)` : vidange complète du disque et barrière ; trois valeurs de `scene.save.sync`, dont `once` par `rustix` ; la durabilité d'un renommage reste à vérifier dans la documentation d'Apple | §3.13, §10 |
| réservation des handles (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §13) | **réservation d'avance** (`World::reserve_entities` au nœud S4), pas les références locales : le travail réfléchi reste hors de la frame, l'aller et retour n'est qu'un délai, une fois par chargement | §3.11, §3.12, §11 |

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| `t3dd_scene` n'est pas dans le socle mais un **module** (`scene`), contre la première version de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 ; proposé au mainteneur (question 1) et décidé par lui (DEC-108) ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` l'avaient accepté sous cette réserve | un `ObjectRef` en chemin rend `module_absent` dans un projet sans le module | DEC-101 : un projet a monde, boucle et pilotage sans lui ; un jeu livré lira des scènes cuites (§3.2) |
| Un champ ajouté ou retiré ne demande pas de version de type (§3.5) | une fenêtre où un défaut agit encore, dite et fermable par un geste | l'itération rapide de l'auteur d'un jeu (D10), sans retirer les valeurs gravées ; décidé par le mainteneur (question 7, DEC-108) |
| Dépendances directes : `toml_parser` (option `simd`), `toml_writer`, `zmij`, `ryu` (DEC-221) et `memchr`, retenus par les règles 4 et 7 (§12) | aucune crate de plus dans le graphe pour les deux premières (déjà sous `toml_edit`) ; `memchr` est déjà dans `Cargo.lock` ; `ryu`, une petite crate sans dépendance | lecture en flux d'un format standard |

### Risques

- **La vitesse de lecture de `toml_parser`** sur une grosse scène, et le coût de la traduction de
  ses événements en événements de valeur pour `ReflectReader` (un appel indirect par champ,
  `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14). **Mesuré avant la porte** (Q-SC1) : 163 Mo/s, 13 Mo/s au-dessus du seuil de la
  règle 1, traduction comprise (4,6 %) ; la marge est faible, et elle tient à l'option `simd` (sans
  elle, 152,9 Mo/s, dans le bruit du seuil). Ce qui reste : le décodage vers les vrais composants
  par la réflexion, que le banc ne fait pas ; `bench/scene-document` B1 le mesurera, et si
  l'ouverture manque ses seuils, le lecteur de la forme canonique écrit chez nous redevient la voie,
  par amendement.
- **Les conflits de fusion réels** : deux auteurs qui changent deux champs voisins du même composant
  ont un conflit textuel (lignes voisines) : **mesuré**, 1 000 essais sur 1 000 (Q-SC5). C'est une
  limite dite (§3.8) ; l'outil de fusion par champ est à P8.
- **Un objet déplacé dans la hiérarchie déplace son bloc** dans le fichier (ordre de la hiérarchie,
  règle 5) : un diff de retrait et d'ajout, et un conflit si un autre auteur a changé ce bloc en
  même temps. Le banc ne l'a pas mesuré (ses auteurs ne déplaçaient pas d'objets).
- **Enregistrer beaucoup de tranches d'un coup** avec `persist.sync = full` : 256 tranches de 1 Mio
  en 1,29 s (Q-SC6), en travail de fond ; changer le nombre de tranches ou migrer toute une grosse
  scène paie ce temps une fois.
- **Une scène d'un seul fichier très gros** (centaines de Mio) : lent à comparer pour git et pour un
  éditeur de texte. Moyen : l'avertissement de `scene.file.shard_warn_bytes` et la commande
  `scene.layout.set`.
- **La mémoire de pointe du chargement en jeu** (deux fois les valeurs). Moyen : B2 la publie ; si
  elle gêne, l'application par archétype au fil de la préparation se conçoit par amendement.
- **Le coût des identités dérivées** pour des instances très nombreuses (une empreinte par objet à
  chaque projection). Moyen : B3 ; si elle pèse, un cache des identités dérivées par instance
  (16 octets par objet dérivé).
- **Un monde cible en retard** (file pleine, piste cible lente) : la piste d'édition garde les
  paquets dans sa boîte sortante ; au-delà de `scene.projection.outbox_max_bytes`, la cible est
  **reprojetée** depuis un instantané, et c'est dit (`scene.projection.list`, `scene.projected`).
- **Le délai de la réservation** (un lot de service de la piste cible entre la première tranche
  décodée et le premier remplissage ; les tranches suivantes se recouvrent) : B2 et B9 le publient.
- **Une coupure pendant un enregistrement** : la fiche de reprise du mécanisme commun la fait
  terminer ou revenir au prochain enregistrement ; l'ouverture lit la version que la reprise
  laissera et le dit (`scene.save_interrupted`) ; seuls un fichier changé entre-temps par un autre
  outil, ou une tranche déjà renommée dont la copie gardée est absente ou abîmée, ouvrent le
  document en lecture seule (`scene.save_torn`, §3.13). Avec `persist.sync = none`,
  la promesse est celle du §3.13 : après un arrêt du processus seul, l'écriture coupée se termine
  ou revient ; après une coupure de courant ou un arrêt du système, rien n'est promis, ni le
  contenu ni la détection. Sous Windows, la durabilité d'un renommage n'est pas
  promise `[à vérifier : documentation de Microsoft]` ; sous macOS, celle d'un renommage après la
  synchronisation du dossier `[à vérifier : documentation d'Apple]`.
- **Une édition longue** occupe la file de son document plusieurs frontières : les autres commandes
  sur ce document attendent (`pending`). B6 publie le nombre de frontières d'une édition de 10⁶
  objets.
- **La fenêtre où un défaut agit encore** sur un champ ajouté (§3.5). Moyen : le signalement à
  chaque ouverture, `scene.migrate {grave_filled}`, et `scene.validate {deny: ["filled"]}` avant une
  livraison.

### Réponses aux attendus des autres designs

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** (`391a616`)

| Attente | Réponse |
|---------|---------|
| §3.15 : la ligne « document de scène », écrite par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | **écrite, définitive** (§3.15) : la frontière de la piste d'édition, ou le nœud S4 du lot de service de cette piste ; jamais la tâche des commandes globales, qui dépose une demande |
| §3.8.2 : `UndoEntry`, `ChangeKey`, `DocumentAccess`, `StepSink`, `NoDocuments` | **pris** (§3.14, §4) ; la scène implémente `DocumentAccess` (révision, `check_expectations`) |
| §3.8.1 : `EditCtx` donne la source d'identifiants, l'état du module (une ressource du monde), le geste ouvert | **pris** (§3.8, §3.15) ; l'état du module s'atteint par fermeture (`with_resource_mut`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.16), en trois temps sans allocation |
| §3.7.1 : la suite interne d'un travail de fond | **prise** pour la fin d'un chargement et, en plus, pour les **paquets de projection** vers une autre piste (§3.15) : ils entrent au relevé des appels et le rejeu les remet à leur pas |
| §3.15 « Nommer sa piste » : `track` dans l'enveloppe | **pris** : c'est le routage de la scène (§3.15) ; le routage automatique demandé à la première passe est **retiré** (§11) |
| §9.4 : `history.max_steps` 1 000, `history.max_bytes` 64 Mio, `machine = none` | **acceptés** ; la proposition dérivée de la mémoire est retirée (§9) |
| §3.8.4 : formes textuelles d'`ObjectRef` | inchangées (§3.8) |

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** (`41e2b07`, `13e9e7f`, puis `0ccf7b2`)

| Attente | Réponse |
|---------|---------|
| §3.11 : la source « scène » réservée au document racine d'une piste ; une erreur par entrée, avec sa position | **acceptée** (§3.16) |
| §3.11 : la table vaut dès le pas 0 pour un monde qui naît de son document ; sinon à l'étape 1c du premier pas pas encore commencé | **acceptée** (§3.16) |
| §3.11 : `setting.module_absent_kept` pour l'entrée d'un module absent | **pris** (§3.16, §9) |
| §3.11 : même version de TOML, mêmes versions de `toml_parser`, `toml_writer`, `winnow` (les deux premières épinglées, `winnow` tenue par `Cargo.lock`, A1) ; `ReflectReader` commun | **accepté** (§3.4, §10) |
| §3.11 : `scene.*` déclarés par la macro, `history.*` dans `t3dd_command` | **accepté** (§9) |

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** (`104e545`, puis `425f3ad`, qui a pris ces réponses)

| Attente | Réponse |
|---------|---------|
| §3.8 : nœud S4 `apply_pending(track, &mut World, budget)`, après les modules, avant le vidage des caches ; budget `ecs.apply.batch_budget_fraction`, borné par le lot | **accepté** (§3.11, §4, §5) ; **sans session prêtée** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` écrivait « la session de scène prêtée par la façade » ; deux lots de service de deux pistes la voudraient en même temps, donc tout l'état par piste vit dans le monde, et S4 ne reçoit que le monde. À relire par la conformité, comme `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 l'annonce |
| §3.8 : piste créée en pause au nœud S2 ; c'est la scène qui la relance | **pris** : `scene.load.resume` (`at_end` par défaut, ou `never`) ; une piste d'édition n'est jamais relancée (§3.12) |
| §3.8 : `at_once` seulement pour une piste en pause | **pris** : demandé pour une piste qui joue, le chargement passe en `progressive`, avertissement `scene.reveal_downgraded` (§3.12, §9) |
| §3.8 : retrait d'une piste à la fermeture, par S2, au retour de son monde | **pris** (§3.15) |
| §3.8 : « qui tient le document entre les lots de ces pistes est à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` » | **répondu** (§3.15) : le monde de la piste d'édition |
| `425f3ad` §13 : le lot de création reste offert par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, mais la scène ne l'emploierait pas | **corrigé** : la scène l'emploie. Le nœud S4 applique les lots de création (`CreationBatch`, `World::apply_creation_batch`) que les travaux de fond ont remplis ; seule la petite projection d'une édition, dans la frontière, passe par `insert_reflected` et la création directe (§3.11) |

**`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`** (`5734fe3`, puis `15dd586`)

| Attente | Réponse |
|---------|---------|
| §13 : réserver les handles, deux formes au choix | **réservation d'avance** (`reserve_entities` au nœud S4), raisons et coûts en §3.11 ; les références locales sont écartées (§11) |
| §3.14 : `ReflectReader`, événements de `toml_parser`, sans `serde` ; champs inconnus rendus avec l'empan de toute la valeur | **pris** (§3.4, §4) |
| §3.16 : accès à une ressource par fermeture | **pris** (§3.15, §4) |
| §3.15 : `DetachedColumn`, `CreationBatch` à sections et groupes, `EntityHandle::DANGLING`, `ObjectLink` (module `identity`), index qui refuse (`IdentityTaken`), `Clone` des composants `authored`, `type_by_name`, `read_reflected` par emprunt | **pris** (§3.6, §3.8, §3.10, §6) |
| §3.14 : contrôle de version resserré sur le genre d'un champ existant | **pris** (§3.5) |
| `ecs.apply.batch_budget_fraction` au lieu d'une durée | **pris** (§3.11, §9, §12) |
| `15dd586` : noms (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `CreationBatch`, `apply_creation_batch`, `BorrowedValue`) ; `reserve_entities` remplit une tranche fournie par l'appelant ; références locales retirées ; journal de structure jamais coupé dans un pas | **pris** partout ; la réservation se fait par tranches dans un tampon que le chargement possède (§3.11) ; la scène ne lit pas le journal de structure |

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (`1d68a3f`) : `only_in = development` (§3.2 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), `scan_types` lié par
`t3dd_project` (son §3.10), `ContentHasher` par morceaux (son §3.4) — **pris** (§3.2, §3.8, §4).
Une précision : `scan_types` prend les **octets** d'un fichier, pas son chemin ; `t3dd_project` lit
le fichier (une entrée-sortie reste chez celui qui l'ordonne), la scène ne lit que des en-têtes.
La demande d'une table d'emplacements publiée est **retirée** : le routage automatique qui
l'employait est écarté (§11).

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** (`13a337d`) : travaux en pas reprenables, `should_yield()` à chaque objet,
`task.background_step_budget_fraction`, `is_cancelled()` entre deux pas, tâches bloquantes à la
famille de service, `worker_counts()` (que `scene.load.max_concurrent` ne lit plus : `machine = none`, défaut 2, §9), rangement à la famille de
service après trois dépassements — **pris** (§3.12, §9, §12).

### Tour de clôture (2026-11-17) : réponses reçues

**Les trois demandes à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` sont acceptées** (`b561a7d`) ; ce design écrit la forme
acceptée :

| Demande | Réponse, et où elle est prise ici |
|---------|-----------------------------------|
| un pas d'annulation qui continue à la frontière suivante | `UndoProgress { Done, Continue }`, rendu par `revert` et `reapply` ; le même pas continue comme suite interne, et les commandes qui nomment le document attendent dans la file (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2) ; pris en §3.14 et §4 |
| une borne totale de l'historique | `history.max_total_bytes`, dérivée de `memory.allowed_bytes` (un huitième), tenue par le nœud S5 de chaque piste (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.8.2, §9.4) ; prise en §6 |
| une suite interne qui porte un tampon par déplacement | une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1) ; prise en §3.15 et §6 |

**La copie de secours est le mécanisme commun** (tour de clôture, point B ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) :
`scene.backup.copies`, `scene.backup.dir` et `scene.backup.list` sont retirés ; le lien dur de ce
design y est repris ; la scène garde `scene.reload {backup: n}` (§3.13, §9). Noms de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` :
`PresentModule`, `id.session_seed`.

**L'enregistrement en lot, traité dans le même tour** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1, `1b13345`) : le
point ouvert que ce design avait écrit est repris par le mécanisme commun
(`PersistCtx::replace_files`, `persist.sync`, fiche de reprise, reprise qui termine ou revient,
`persist::pending_write`). Un enregistrement écrit toutes ses tranches par un seul lot ; la fiche
propre à la scène et `scene.save.sync` sont retirés ; la scène garde ce qu'elle voit à l'ouverture
(`scene.save_interrupted`, `scene.save_torn`, §3.13). Aucun point ouvert ne reste.

**Seconde lecture de conformité (`cc0070f`).** `history.clear` suit `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2
(`control`, réserve, `history.restore`) ; `scene.changes.clear` reste `destroy`, la seule de ce
design (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` dira qu'elle existe ; elle s'annule depuis `001-scene-sommaire-et-validation.md` A20, qui a retiré la
raison écrite alors au §3.14) ; la commande qui
déplaçait les fichiers d'un document est retirée, déplacer, renommer et supprimer allant ensemble à
P4, et un fichier déplacé hors du moteur est retrouvé par son identité (§3.13) ; la promesse de
`persist.sync = none` et la synchronisation des dossiers (`full` et `once`, macOS et Linux) disent
la même chose que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (§3.13, règle 6) ; les deux lignes de l'exemple sont une
demande au lot qui le possède (§14).

### `[à accorder]` qui restent : aucun

Il ne reste aucun point à accorder avec un autre design de P1. Ce qui attend encore attend une
**mesure** ou une **documentation** ; ce qui attendait le **mainteneur** est tranché depuis le
2026-11-17 :

| Point | Ce qu'il attend |
|-------|-----------------|
| le format de lecture (TOML ou JSON Lines), le lecteur (`toml_parser` ou le nôtre), le formateur des flottants, le grain des tranches, la fusion, la taille des tranches, la synchronisation (`full` ou `once`) | **tranchés par la mesure** du banc préparatoire `prep-scene-formats` (§12, « Résultats ») : TOML, `toml_parser` avec `simd`, `ryu` pour les `f32` et `zmij` ailleurs (DEC-221), 1 Mio, ordre de la hiérarchie, 256 tranches, `full` ; les quatre lectures de règle sont tranchées par le mainteneur (questions 8 à 11, DEC-125, DEC-221) |
| les vitesses (ouverture, édition, enregistrement, mémoire par objet, compositions, travail en pas) et le délai de la réservation | une **mesure** : `bench/scene-document`, B1 à B8 et B10 ; à trancher par la mesure, avec leur défaut (§13, TM-S12 et TM-S14) |
| la durée d'ouverture | une **mesure** : `bench/scene-files`, B9, sur les scènes de mesure de P3 (§13, TM-S13) |
| le module au choix plutôt qu'au socle | **tranché** par le mainteneur (question 1, DEC-108) |
| les autres choix par défaut (valeurs gravées, apparition progressive, annulation d'un pas précis, dernière écriture qui gagne, une seule tranche par défaut, champ ajouté sans version) | **tranchés** par le mainteneur (questions 2 à 7, DEC-108) |
| la durabilité d'un renommage sur APFS après synchronisation du dossier | la **documentation d'Apple** (aucun banc ne la prouve) |

### Attendu des designs à venir

- `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4) : consommer la forme résolue (§3.17) ; remplacer l'index des documents par le
  registre d'assets derrière `DocumentResolver` ; fournir le **cache local de la forme décodée** par
  le cache de son cook, sous la clé de §3.12 ; le chargeur cuit ne dépend que du monde.
- `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (P4) : lectures asynchrones derrière la même interface de lecture.
- `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (P6) : lecture sélective, tranches, document partiel (§3.10).
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) : panneaux sur les commandes de §9.
- `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7) : un jeu livré sans le module `scene` (`only_in = development`).
- `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4), **seconde passe** : arrêter avec ce design, avant tout lot de code, la forme du
  fichier d'accompagnement qui porte l'`AssetId` d'un asset (128 bits aléatoires, forme textuelle
  de 32 chiffres hexadécimaux minuscules, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.3, collision testée à la création et par la CI, index reconstruit, DEC-145,
  T-IO-3) ; une scène n'écrit que cette identité (§3.10), jamais un chemin.
- la spec de l'éditeur complet (à écrire) (P8) : l'écran des conflits de fusion, sur `scene.conflict.list` et
  `scene.conflict.set` ; la fusion et le pilote de git sont en P1 depuis DEC-143 (§3.19).
- `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1, l'autre architecte) : la seconde passe ne lui demande rien pour la remarque R-a ;
  elle lit `TrackRole` et `TrackGroup` (`frame-L1`) au nœud 1 d'une piste cible, comme pour
  `scene.open`.
- `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b) : conversion depuis la forme résolue.
- Les scènes de mesure de P3 (DEC-050) : une scène de mesure sert aussi
  `bench/scene-files`.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

**Ce qui reste au mainteneur, depuis DEC-224** : rien. La question B, la seule qui restait depuis
DEC-223, est **tranchée le 2026-11-19 par DEC-224, option (a)** (recommandation suivie) ; son texte
reste ci-dessous pour mémoire. Les questions 1 à 11 sont **tranchées** (DEC-108, DEC-125, DEC-221) : leur réponse est écrite sous chacune, pour
mémoire. La question 12 est **devenue un point à trancher par la mesure** (TM-S15 ci-dessus), avec son
défaut : pas de lecteur à nous en P1.

B. **Autoriser trois téléchargements pour des bancs de mesure** : Mergiraf 0.20.0 (un programme de
   fusion sous GPL-3.0, l'étalon extérieur de `prep-scene-fusion`, jamais une dépendance ni une ligne
   du dépôt, DEC-061), la cible `wasm32-wasip1` du compilateur et le lanceur `wasmtime` (la partie
   WebAssembly de `prep-pistes`). Aucun ne retient un lot ; les bancs disent aujourd'hui « bloqué »
   faute d'eux. **Tranchée : (a), DEC-224** — aucun téléchargement maintenant ; Mergiraf au
   lancement de `prep-scene-fusion`, dans un dossier temporaire effacé après ; la cible
   `wasm32-wasip1` et `wasmtime` à l'ouverture de P8b.
   (a) **recommandé** — Mergiraf au lancement de `prep-scene-fusion`, après la validation, installé
   dans un dossier temporaire et effacé à la fin (DEC-131) ; la cible WebAssembly et `wasmtime` à
   l'ouverture de P8b, où l'export web se mesure ;
   (b) les trois dès maintenant ;
   (c) aucun : Mergiraf n'est pas publié (notre pilote n'est jugé que sur ses seuils absolus), et le
   web reste conçu sans être mesuré jusqu'à P8b.
   *Pour l'auteur d'un jeu :* avec (a), il saura, chiffres à l'appui, que la fusion de ses scènes
   fait au moins aussi bien que le meilleur outil existant, et le coût de ses pistes sur le web sera
   mesuré quand l'export web arrive ; avec (c), la fusion reste prouvée par nos tests seuls.

Les questions déjà tranchées, avec leur réponse :

1. **Le document de scène : une partie du moteur que chaque projet choisit, ou une partie toujours
   présente ?**
   (a) **recommandé** — une partie au choix, prise par défaut dans chaque nouveau projet : l'éditeur
   et le jeu en développement l'ont ; un jeu livré, qui lira ses scènes déjà préparées, peut s'en
   passer ; (b) toujours présente.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pendant qu'il développe, et son jeu livré est
   plus léger ; avec (b), le jeu livré emporte de quoi éditer des scènes sans jamais s'en servir.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le document de scène est un
   module au choix, pris par défaut dans chaque nouveau projet ; un jeu livré peut s'en passer.
2. **Une valeur égale à la valeur par défaut : l'écrire dans le fichier, ou la laisser suivre le
   code ?**
   (a) **recommandé** — l'écrire : le fichier dit exactement ce qu'il y a ; si le moteur change un
   défaut, ses scènes ne bougent pas ; ce qui doit être partagé passe par une scène réutilisée ;
   (b) ne pas l'écrire : fichiers plus courts, mais un changement de défaut change toutes ses scènes
   sans qu'il le voie.
   *Pour l'auteur d'un jeu :* avec (a), une scène ouverte dans un an est celle qu'il a laissée.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Une valeur égale au défaut
   est écrite dans le fichier.
3. **Quand le jeu charge une grande scène, par défaut :**
   (a) **recommandé** — les objets apparaissent petit à petit, sans à-coup ; (b) tout d'un coup : la
   partie du jeu qui charge attend le temps de l'installer, le reste continue (adapté à un écran de
   chargement, qui doit alors vivre à part pour rester animé ; possible seulement quand cette
   partie du jeu est en pause, sinon le moteur charge petit à petit et le dit).
   *Pour l'auteur d'un jeu :* il peut choisir l'autre par un réglage ; la question porte sur le
   défaut d'un nouveau projet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Par défaut, une grande scène
   se charge petit à petit ; le chargement d'un coup reste un réglage.
4. **Annuler quand une personne et une IA travaillent sur la même scène :**
   (a) **recommandé** — chacun peut annuler une action précise ; si quelqu'un a modifié les mêmes
   choses depuis, l'annulation est refusée avec la liste de ce qui gêne ; (b) une seule pile : le
   dernier changement, quel qu'en soit l'auteur.
   *Pour l'auteur d'un jeu :* avec (a), son assistant IA ne peut pas défaire son travail en défaisant
   le sien.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Chacun annule le sien ; une
   annulation gênée par un changement plus récent est refusée avec la liste de ce qui gêne.
5. **Deux personnes ou agents qui modifient en même temps :**
   (a) **recommandé** — la dernière modification d'un même réglage d'un même objet l'emporte, et
   celui qui veut être sûr de partir du bon état le demande (la commande est alors refusée si la
   scène a changé entre-temps) ; (b) exiger ce contrôle de toute IA.
   *Pour l'auteur d'un jeu :* avec (a), les outils restent simples ; (b) protège plus mais oblige
   chaque IA à relire avant chaque modification.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). La dernière modification
   l'emporte ; le contrôle de l'état de départ se fait à la demande.
6. **Les très grandes scènes :**
   (a) **recommandé** — un seul fichier tant que l'auteur ne demande pas de les répartir en plusieurs
   fichiers ; le moteur le lui propose au-delà d'une taille ; (b) répartir automatiquement au-delà
   d'une taille.
   *Pour l'auteur d'un jeu :* avec (a), rien ne bouge dans son dépôt sans qu'il l'ait demandé ; avec
   (b), il n'a rien à faire, mais un enregistrement peut un jour réécrire toute la scène en
   centaines de fichiers.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un seul fichier tant que
   l'auteur ne demande pas de répartir ; le moteur le lui propose au-delà d'une taille.
7. **Quand l'auteur ajoute une propriété à un de ses objets de jeu** (un nouveau champ à un
   composant), que deviennent ses scènes déjà écrites ?
   (a) **recommandé** — elles prennent la valeur par défaut de la nouvelle propriété, le moteur le dit
   à chaque ouverture, et la valeur est écrite dans la scène au prochain enregistrement ; il n'a rien
   d'autre à faire ; seul un changement que le moteur ne peut pas deviner (une propriété qui change de
   nature ou de sens) lui demande d'écrire une conversion ;
   (b) chaque ajout lui demande de déclarer une nouvelle version et d'écrire la conversion, même
   quand c'est « prendre le défaut ».
   *Pour l'auteur d'un jeu :* avec (a), ajouter une propriété est un seul geste, et ses scènes restent
   exactes ; avec (b), quatre gestes à chaque fois, pour une garantie à peine plus forte (si l'on
   change le défaut d'une propriété qu'on vient d'ajouter avant d'avoir réenregistré ses scènes,
   celles-ci prennent le nouveau défaut, en le disant).

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les scènes déjà écrites
   prennent le défaut de la nouvelle propriété, le moteur le dit à chaque ouverture, et la valeur
   est écrite au prochain enregistrement.

**Après la mesure de `prep-scene-formats`** (§12, « Résultats »). Quatre lectures de règle, que ce
design applique en attendant ; aucune ne change un chiffre, chacune dit sur quoi une règle se lit.

8. **L'ordre des enfants d'un même parent, dans le fichier** (règle 5). Mesuré : une clé d'ordre
   par enfant et une liste des enfants dans le parent font presque aussi bien (50 et 51 fusions en
   conflit sur 1 000) ; la règle prévoyait, à égalité, le tri par identifiant, qui n'est pas parmi
   les ex æquo et fait bien pire (194).
   (a) **recommandé** — garder la clé par enfant, déjà écrite, qui donne aussi moins de blocs en
   conflit (51 contre 73) ; (b) la liste des enfants dans le parent.
   *Pour l'auteur d'un jeu :* avec (a), deux personnes qui ajoutent un enfant au même objet touchent
   deux lignes différentes.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Une clé d'ordre par enfant.
9. **L'accélération du texte par le processeur** (option `simd`, règle 7). Une seule des quatre
   lectures mesurées est plus rapide au-delà du bruit, celle que le moteur utilise (7 % de mieux : 6,7 %).
   (a) **recommandé** — la retenir, en lisant la règle sur la lecture du moteur ; (b) ne pas la
   retenir : la lecture tomberait juste au seuil de vitesse de la règle 1 (152,9 Mo/s pour 150), dans
   le bruit, et la règle 1 ne dit pas quoi faire dans ce cas.
   *Pour l'auteur d'un jeu :* avec (a), une grosse scène s'ouvre un peu plus vite, sans rien à faire.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `simd` pris.
10. **Le découpage du fichier en blocs** (règle 7). La règle dit « si le découpage pèse plus de 5 % »
    : la façon simple pèse 29 % de la lecture, la façon rapide 4,7 %.
    (a) **recommandé** — lire la règle sur la façon simple, celle qu'on remplacerait : la façon
    rapide est retenue (8 fois plus rapide) ; (b) la lire sur la façon rapide : elle ne serait pas
    retenue, et le découpage reprendrait 29 % de la lecture.
    *Pour l'auteur d'un jeu :* avec (a), une scène d'un million d'objets se lit en 0,73 s (réglage par défaut,
    tranches de 1 Mio) au lieu de 0,98 s, calculé (lecture 693,8 ms plus découpage simple 283,2 ms),
    pour cette étape.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Découpage par `memmem` pris.
11. **Le formateur des nombres à virgule** (règle 4). La règle ne prend `ryu` que s'il bat les deux
    autres ; il les bat sur un seul des quatre jeux (les nombres de rotation et d'échelle : 25,3
    contre 27,6 milliardièmes de seconde par nombre), perd sur les trois autres, et sur le fichier
    entier l'écart est dans le bruit.
    (a) **recommandé** — garder `zmij` : sur le seul critère d'ensemble, le fichier entier, rien ne
    les distingue ; (b) prendre `ryu`.
    *Pour l'auteur d'un jeu :* aucune différence visible ; les deux écrivent les mêmes nombres, exacts.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `zmij` gardé.

    **Décision du mainteneur du 2026-11-19 (DEC-221), qui remplace cette réponse** : on combine,
    `ryu` pour les `f32` de scène (25,27 contre 27,58 ns, au-delà du bruit), `zmij` ailleurs
    (il gagne sur les trois autres jeux) ; §3.4, §10, §12, §14 (L1).

12. **Écrire quand même un lecteur à nous de la forme canonique ?** (passe de cohérence, DEC-130).
    **Devenue un point à trancher par la mesure** (DEC-223, TM-S15 ci-dessus) : la recommandation
    d'alors est le défaut — pas en P1, le chemin rapide d'un jeu est le format cuit (P4) ; le
    lecteur s'écrit si `bench/scene-document` ou l'éditeur (P8) montrent que l'ouverture d'une
    grande scène source compte, et il est gardé dès qu'il gagne au-delà du bruit.

### Ce qui n'a pas pu être vérifié

- **Les vitesses dans le moteur** : la lecture et l'écriture du format sont mesurées, mais hors du
  moteur (banc préparatoire, §12) ; la projection, l'ouverture et le décodage par la
  réflexion ne le sont pas : leurs chiffres sont des propositions ou des seuils, en attente des
  bancs annoncés (`bench/scene-document`, `bench/scene-files`).
- **La fusion par git** de la forme canonique est mesurée (Q-SC5, `git` 2.54.0) sur des ajouts et
  des changements de champ ; pas sur des déplacements dans la hiérarchie, des suppressions, ni des
  scènes en tranches.
- **Le décodage vers les vrais composants** : le banc préparatoire ne fait qu'une somme de
  contrôle ; la réflexion, la projection et la mémoire du document attendent `bench/scene-document`.
- **Linux et Windows** : aucune mesure de Q-SC6 hors d'APFS.
- **La durabilité d'un renommage** sur APFS après la synchronisation du dossier : la page de manuel
  `fcntl(2)` parle des données d'un fichier ; la documentation d'Apple n'a pas été trouvée sur ce
  point `[à vérifier : documentation d'Apple]`. Ce que font `sync_all` et `sync_data` sous macOS, lui,
  est lu dans le source (§3.13).
- **Windows** : le remplacement atomique d'un fichier par `MoveFileExW` avec
  `MOVEFILE_REPLACE_EXISTING`, et la durabilité d'un renommage sans `MOVEFILE_WRITE_THROUGH` ni
  synchronisation du dossier `[à vérifier : documentation de Microsoft]` ; ce que fait la
  bibliothèque standard est lu dans son source. Linux et Windows sont conçus sans être mesurés.
- **Le lien d'une copie de secours** (`std::fs::hard_link`) sur un volume qui ne le permet pas
  (certains volumes réseau, FAT) : le repli est une copie ; non essayé.
- **Le décodage des valeurs scalaires** par `toml_parser` et la traduction en flux de ses événements
  en événements de valeur sont désormais essayés par le banc préparatoire (Q-SC1 : chaque lecture
  redonne la somme de contrôle attendue ; la traduction coûte 4,6 %), sur une copie de la forme, pas
  sur le code du moteur.
- **La forme finale de `ReflectReader`** et de son réceptacle : lue dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14,
  pas essayée par ce design.

