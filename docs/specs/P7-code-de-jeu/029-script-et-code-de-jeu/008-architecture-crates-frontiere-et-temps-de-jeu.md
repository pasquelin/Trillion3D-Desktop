# code de jeu — 3.1 à 3.13 : vue d'ensemble, crates et modules, systèmes du jeu, frontière, minuteries, reprises, modèles d'objets, construction, contrats, travaux, services, conditions
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Un jeu est un projet Rust qui lie le moteur et déclare **son** module (`071-modules-module-propre-au-jeu`,
fait). Sa logique est faite de **systèmes** de l'ECS, compilés, parallèles, aux accès déclarés. Ce
design n'ajoute aucun second modèle d'exécution : il donne au jeu ce que les systèmes seuls ne disent
pas encore (le temps de jeu, les modèles, les services par joueur, les conditions en données), il
itère sur ce code (rechargement), il isole le code des tiers (mods), et il livre des mécaniques
prêtes, chacune un module.

```text
 projet du joueur ─────────────────────────────────────────────────────────────────────────────┐
 │ module du jeu (crate du projet) : systèmes, composants, commandes, réglages, modèles          │
 └───────────────┬────────────────────────────────────────────────────────────────────────────┘
                 │ lie (Rust compilé)                       charge (WebAssembly, à part)
 ┌───────────────▼──────────────────────────────┐   ┌─────────────────────────────────────────┐
 │ t3dd_game (module `game`, pris par défaut)    │   │ t3dd_wasm_host (module `mods`)          │
 │  minuteries de pas, reprises, modèles en jeu, │   │  mods : un appel par mod et par pas,    │
 │  construction, contrats, travaux, services    │   │  carburant, trois plafonds, droits      │
 │  par joueur, conditions, mémoire d'intention, │   └─────────────────────────────────────────┘
 │  sentinelle, catalogue de l'API de jeu        │   ┌─────────────────────────────────────────┐
 └───────────────┬──────────────────────────────┘   │ t3dd_hot_reload (module `code_reload`,  │
                 │                                    │  jamais livré) : correctif binaire,     │
 mécaniques (une crate chacune, DEC-205) :           │  relance avec état gardé               │
 t3dd_camera · t3dd_save (pris par défaut)            └─────────────────────────────────────────┘
 t3dd_inventory · t3dd_ability · t3dd_dialogue · t3dd_quest (éteints)
                 │
 socle réemployé : t3dd_ecs · t3dd_frame · t3dd_tasks · t3dd_command · t3dd_scene · t3dd_input
                   t3dd_physics_* (027) · t3dd_ui (016) · t3dd_crash (023)
```

**Sur un pas**, dans l'ordre de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : la frontière applique les commandes datées (entrées,
commandes du jeu, résultats de travaux, commandes des mods) ; les systèmes du jeu, des mécaniques et
des mods tournent en parallèle selon leurs accès ; le système des minuteries ne tourne que si une
échéance tombe ; la passe de construction lit les lignes nées ; la publication sort l'état ; la caméra
se calcule au début de l'image puis se relit au dernier instant (`LatePresented`).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| deux langages pour une même logique, un pont réfléchi entre eux ; un interpréteur à code d'octets (`SCR-F1`, §12 de `001-…`) | un seul langage, Rust compilé ; un appel du moteur est un appel de fonction | coût d'appel d'une fonction du moteur égal à un appel Rust direct (aucune souche, aucune copie d'arguments) | `bench/code-de-jeu-appels` : 10⁶ appels d'une fonction du moteur depuis un système, comparés à l'appel direct |
| logique de jeu sur le fil de jeu (`SCR-F4`) | systèmes parallèles par défaut | la logique de jeu monte avec les cœurs (C-4) | `bench/code-de-jeu-appels`, série « 64 systèmes du jeu » sur 1 à N workers |

### 3.2 Crates et modules (DEC-101, DEC-205)

| Crate | Module | Couche | Pris par défaut | Marque | Hôtes | Domaine |
|-------|--------|:---:|:---:|:---:|-------|---------|
| `t3dd_game` (existe, vide) | `game` | 4 | **oui** (« code de jeu », `core.md` §3.2) | `all` | `game`, `editor`, `server` | `game` |
| `t3dd_hot_reload` (existe, vide) | `code_reload` | 4 | non (pris par l'outil sur le poste) | `development` | `editor`, `tool`, et le processus de jeu lancé par l'outil en développement ; bureaux seulement (T-NON-42) | `code_reload` |
| `t3dd_wasm_host` (existe, vide) | `mods` | 4 | non | `all` | `game`, `server`, `editor` | `mods` |
| `t3dd_mod_guest` (neuve) | aucun : bibliothèque de l'auteur de mod, compilée pour `wasm32-unknown-unknown` | 0 | — | — | — | — |
| `t3dd_camera` (neuve) | `camera` | 4 | **oui** (DEC-205) | `all` | `game`, `editor` | `camera` |
| `t3dd_save` (neuve) | `save` | 4 | **oui** (DEC-205) | `all` | `game`, `server`, `editor` | `save` |
| `t3dd_inventory` (neuve) | `inventory` | 4 | non, proposé par `project.module.suggest` | `all` | `game`, `server`, `editor` | `inventory` |
| `t3dd_ability` (neuve) | `ability` | 4 | non, proposé | `all` | idem | `ability` |
| `t3dd_dialogue` (neuve) | `dialogue` | 4 | non, proposé | `all` | idem | `dialogue` |
| `t3dd_quest` (neuve) | `quest` | 4 | non, proposé | `all` | idem | `quest` |

Les six crates de mécanique portent les noms que `MECHANIC_CRATES` impose (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, décision
005) ; chacune déclare sa table de module (`mechanic-without-module` sinon). Le module `input` (le
seul module d'entrées, DEC-352) est celui de P2 : ce design ne crée aucune crate d'entrées.

**Dépendances, sans cycle.** `t3dd_game` dépend de `t3dd_ecs`, `t3dd_frame`, `t3dd_tasks`,
`t3dd_command`, `t3dd_module`, `t3dd_scene`, `t3dd_input`, `t3dd_math`, `t3dd_collections`, et
`t3dd_crash` (023) **sous l'option `crash`** de `t3dd_game`, que prend un projet qui prend le module
`crash` : l'étage 3 de la sentinelle appelle `report_hang` (partie 009, §3.22). Chaque
mécanique dépend de `t3dd_game` et du socle, jamais d'une autre mécanique, avec deux exceptions
écrites : `t3dd_inventory` dépend de `t3dd_ability` **sous l'option `ability`** (les effets d'un objet
équipé sont des modificateurs, T-JEU-20) ; `t3dd_quest` lit l'état d'un dialogue par l'événement
public de `t3dd_dialogue`, sous l'option `dialogue`. `t3dd_hot_reload` et `t3dd_wasm_host` dépendent
de `t3dd_game`. Aucune mécanique ne dépend de `t3dd_hot_reload`.

**Ce que devient une scène qui nomme un module absent.** La règle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.7) : les blocs d'un
type inconnu du build sont gardés, non projetés, listés ; `project.module.suggest` propose le module
(T-JEU-26). Une sauvegarde qui en contient se lit de même : les blocs restent, rien n'est perdu.

**Coût d'un module pris mais éteint : rien.** Ses systèmes ont un plan nul (`stopped_module_node_plans_nothing`,
`ordonnanceur.md` §3.13) ; ses ressources ne sont pas réservées ; ses commandes rendent
`module_off` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3, avec la commande qui le rallume). Essai par module : `<module>_off_costs_nothing` (allocations et temps d'un pas
identiques avec et sans le module éteint, C-2).

### 3.3 Un système du jeu

Un système du jeu est un `#[system]` de `t3dd_ecs`, déclaré par le module du jeu à son `declare`. Il
reçoit ses paramètres (`Query`, `ResourceRead`, `ResourceWrite`, `EventInbox`, `EventOutbox`,
`DeferredWriter`, `Random`, `WakeAt`, `RowsAdded`) et, de ce design, quatre paramètres de plus :
`StepTimers<'_>` (armer, annuler), `Resumes<'_>` (lire les reprises des sortes déclarées), `ModelSpawner<'_>` (créer
d'après un modèle) et `GameJobs<'_>` (lancer un travail). Ce sont des types qui implémentent
`SystemNeed` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : leurs accès sont écrits à la construction du système, l'ordonnanceur les
range comme les autres.

- **EX-1, événements du moteur.** Le jeu lit : les commandes d'entrée (P2 §3.10), les événements de
  contact (027 §3.9), les naissances de lignes (`RowsAdded<T>`), les événements de ses propres
  mécaniques, les fins de minuterie. Il n'existe aucune fonction « implémentable » à déclarer dans le
  moteur : un système abonné à un type d'événement suffit.
- **EX-9, logique de niveau.** Un système du jeu filtre par l'origine du lot de ses entités (la
  marque de document de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15) ; le niveau charge son module de jeu par une variante de
  manifeste au besoin. Aucune classe de niveau.
- **EX-20 et Q-5, partage.** Deux systèmes qui écrivent le même type ne tournent pas ensemble ; un
  système qui lit pendant qu'un autre écrit suit l'ordre déclaré. Un système qui doit voir tout le
  monde se déclare exclusif ; c'est visible par `system.list` (coût publié).
- **Erreurs.** Un système rend `()` ou `Result<(), GameError>` ; une erreur rendue est comptée,
  journalisée avec le système et le pas (`game.system_error`), et le système continue au pas suivant.
  Une **absence** se dit par `Option` ou `Result` : jamais un zéro silencieux (`SCR-F10`).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| un appel sur une référence absente rend zéro et continue ; en livraison, sans trace (`SCR-F10`, `CL-4`) | une absence est un type (`Option`, `Result`) ; une erreur rendue est comptée et datée, en livraison aussi | aucun bogue masqué par un zéro | essai `a_missing_entity_is_an_error_not_a_zero` |

### 3.4 La frontière entre le moteur et le jeu (EX-15, T-JEU-3)

**Ce que le jeu peut appeler** : les API publiques des crates qu'il lie, sans générique entre crates
(`07-conventions-rust.md`) ; les commandes du registre ; les types réfléchis. **Ce qu'il peut
redéfinir** : ses propres systèmes, composants, événements, commandes, réglages, modèles, sources de
conditions. **Ce qui lui est interdit** :

| Interdit | Comment c'est tenu | Vérification |
|----------|--------------------|--------------|
| écrire hors de l'autorité | l'ECS refuse (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1, « ce qui s'écrit hors de l'autorité refusé ») | existant |
| ouvrir un fil, lire l'horloge du système, toucher le disque | `clippy.toml` du gabarit de projet : `disallowed_methods` pour `std::thread::spawn`, `Instant::now`, `SystemTime::now`, `std::fs::*` (la même liste que T-WEB-1) ; le temps se lit par `StepTime`, le disque par `StorageBackend` | `game_template_denies_threads_clock_and_files` |
| une valeur en dur de comportement | le contrôle `hardcoded` du dépôt s'applique au module du jeu par le gabarit | existant (`xtask/src/hardcoded`) |
| `unsafe` | `#![forbid(unsafe_code)]` dans le gabarit | `game_template_forbids_unsafe` |

**Le catalogue de l'API de jeu** (`GameApiCatalog`) n'est pas une seconde table : c'est une **vue**
écrite à la demande par `game.api.export`, en un fichier JSON, des registres existants (commandes
`play` et `game`, types réfléchis marqués `saved` ou visibles des mods, événements, réglages
`writer = player`), avec l'empreinte de chargement (`LoadFingerprint`, `core.md` §3.16). Trois lecteurs :
l'interface des mods (partie 010, §3.29), l'export web (la liste des appels du jeu au moteur, T-WEB-21,
livrable `docs/references/demande-trillion3d-module-de-jeu.md`), et le rechargeur (empreinte).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| frontière par héritage : le jeu étend des classes du moteur, découvertes par parcours (`SCR-F14`) | frontière par données : descripteurs, poignées, commandes ; liste générée à la compilation | démarrage indépendant du nombre de types du jeu ; une seule description pour le natif, les mods et le web | essai `game_api_catalog_lists_every_play_command` ; `bench/demarrage-premier-lancement` de 023 (aucun parcours) |

### 3.5 Les minuteries de pas (EX-6, EX-7, EX-21, Q-6, DEC-352)

**Le besoin.** Un rappel unique ou périodique, adressé par poignée, annulable par entité, en pause par
entité, rattrapé de façon écrite, sans coût quand rien n'échoit, rejoué à l'identique, sauvé.

**Le temps de jeu se compte en pas** de la piste du monde (`TickIndex`, `StepTime`), jamais en temps
réel : c'est ce qui rend la minuterie rejouable et identique sur le serveur et le client (DEC-136). Les
minuteurs de `t3dd_tasks` comptent le temps de l'hôte, hors de la photo : ils ne servent jamais ici.

**La table.** `GameTimerTable`, ressource `predicted` du monde (donc dans la photo et rejouée), de
capacité `game.timer.capacity` réservée à l'installation. Une entrée tient en 48 octets :

| Champ | Taille | Rôle |
|-------|:---:|------|
| `due` | 8 | pas d'échéance (`TickIndex`) |
| `period_steps` | 4 | 0 : unique ; sinon période en pas |
| `resume` | 4 | rang de la sorte de reprise (`ResumeId`), fixé au gel |
| `entity` | 8 | `EntityHandle` du propriétaire, ou aucune |
| `payload` | 16 | charge de la reprise, octets d'un type `Copy` (§3.6) |
| `generation` | 4 | génération de la case (poignée périmée inoffensive) |
| `flags` | 2 | en pause ; rattrapage `each` ou `once` |
| `seq` | 2 | rang de création dans le pas, pour l'ordre |

**La roue.** Une roue hiérarchique indexée par pas (Varghese et Lauck, « Hashed and Hierarchical
Timing Wheels », SOSP 1987, <https://www.cs.columbia.edu/~nahum/w6998/papers/sosp87-timing-wheels.pdf>,
lu le 2026-12-18) : quatre niveaux de 64 cases (1, 64, 4 096, 262 144 pas par case), une liste
chaînée par case dans la table, une échéance au-delà du dernier niveau gardée dans une case de
débordement relue au tour. Armer et annuler coûtent O(1) ; un pas coûte O(échéances tombées + 1).
Les paramètres (niveaux, cases) sont des constantes de format écrites au §9 de la partie 013.

**Le système `game.timers`** est un nœud du graphe du module `game`. Il **dort** : à chaque passage il
demande `WakeAt::at(prochaine échéance)` ; son plan est nul jusqu'à ce pas, sauf si la table a été
écrite (armer réveille le système par le suivi de changement d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6). Quand une échéance
tombe, il range les entrées dues par `(due, clé stable de l'entité, seq)`, ordre total et identique sur
toute machine, et émet pour chacune un événement `ResumeFired { resume, entity, payload, count }`
(`EventOutbox`). Une entrée périodique est remise à `due + period`.

**Rattrapage, écrit.** À pas fixe, aucun pas simulé n'est sauté : chaque pas traite ses échéances, il
n'y a rien à rattraper. À pas variable, une minuterie armée en durée (`after_duration`, sémantique de
`WakeAt` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) peut voir plusieurs périodes tomber dans un même pas : `each` émet une fois avec
`count` = nombre de périodes, `once` émet une fois avec `count = 1` et recale la phase. Jamais plusieurs
appels du même rappel dans un pas : l'auteur lit `count` (`CL-16` évité : « au prochain pas » veut
dire le pas suivant, toujours).

**Pause.** Piste en pause : aucun pas, donc aucune échéance (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Par entité :
`StepTimers::pause_entity(e)` marque ses entrées (liste par entité dans la table) ; leur `due` est décalé
de la durée de la pause à la reprise. Par poignée : `game.timer.pause`, `game.timer.resume`.

**Mort d'une entité.** Un observateur de structure (`entity::observer`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) annule à la
destruction toutes les entrées dont elle est propriétaire, dans le même point d'application : une
reprise ne vise jamais une entité morte (INV-5 de la spec tenu sans test au moment de l'appel).

**Chronologies (EX-7).** Une chronologie est une courbe à clés de `t3dd_scene` (DEC-349) lue par un
système du jeu à l'instant du pas ; ses dates clés sont des minuteries armées à son départ. Aucune
crate ni type neuf.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| un gestionnaire par instance qui tique **une fois par image**, des appels multiples en rattrapage, des liaisons par nom de fonction (`SCR-F7`, §6 de `001-…`) | roue par pas dans l'autorité, système qui dort, un événement par échéance avec `count`, poignée typée | coût nul sans échéance ; 10⁵ minuteries armées sans coût par pas ; rejouées et sauvées | `bench/code-de-jeu-minuteries` : 10², 10⁴, 10⁶ minuteries, 0 %, 1 %, 10 % d'échéances par pas ; essai `idle_timers_plan_nothing` (C-5) ; `timers_replay_identically` |
| actions différées interrogées à chaque image (`SCR-F6`, `CL-9`) | aucune interrogation : la roue | idem | idem |

### 3.6 Les reprises (EX-5, Q-7, DEC-352)

**Le besoin.** Une logique s'arrête (attendre une seconde, la fin d'une animation, un délai de grâce)
puis reprend là où elle était, sans bloquer, annulée si l'entité disparaît.

**La forme.** Rust stable n'a pas de coroutine sérialisable : la logique en attente ne garde pas sa pile.
Elle garde son **état dans des composants** (où il est rejoué et sauvé) et une **reprise** : une
sorte déclarée (`ResumeKey`, rang `ResumeId` au gel) et une charge de 16 octets (`ResumeBytes`). Aucun
générique ne traverse la frontière des crates (D14, partie 013, §4) : le typage vient de la macro,
développée dans la crate du jeu.

- `resume_key!(DOOR_CLOSES: DoorCloses = "mygame.door_closes");` déclare une sorte de reprise : un nom
  stable (fichiers, outils, messages), un type de charge (`Copy`, réfléchi, au plus 16 octets, vérifié à
  la compilation), et, dans la crate du jeu, `DOOR_CLOSES.encode(&DoorCloses) -> ResumeBytes` et
  `DOOR_CLOSES.decode(&ResumeBytes) -> DoorCloses`. Le module la nomme à son `declare` ; le gel lui
  donne un rang (`ResumeId`). Une sorte inconnue du gel est refusée à l'armement (`game.resume_unknown`).
- `timers.after(steps, spec)` arme, avec `spec` un `StepTimerSpec { resume, entity, payload:
  DOOR_CLOSES.encode(&…), period_steps, catch_up }` ; rend `GameTimer` (poignée à génération) ou
  `game.timer_table_full`.
- Le système qui reprend déclare le paramètre `Resumes<'_>` et les sortes qu'il lit ; il parcourt
  `resumes.of(&DOOR_CLOSES)` et décode la charge par `DOOR_CLOSES.decode`. Ce paramètre est une
  lecture d'événements : il suit l'ordre et le parallélisme de l'ordonnanceur, ses accès sont déclarés,
  aucune fonction n'est appelée par pointeur.
- **Liaison typée** : un renommage de la constante casse la compilation. Le nom stable ne sert qu'aux
  fichiers et à l'outillage (DEC-352). Une sauvegarde qui nomme une sorte disparue : l'entrée est
  gardée, non armée, listée (`game.timer.list {orphaned: true}`), signalée (`game.resume_orphaned`) ;
  elle se réarme si la sorte revient.

**Coût de lecture.** Chaque lecteur d'une sorte parcourt les `ResumeFired` du pas : O(échéances du pas
× sortes lues). Le nombre d'échéances par pas est borné par `game.timer.max_fired_per_step` ; au-delà,
le reste attend le pas suivant, dans l'ordre, et le dépassement est compté (`game.timer_fired_deferred`).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| reprise d'une action par recherche **par nom** de la fonction, décalage dans un cadre persistant par instance, alloué sur le tas (`SCR-F5`, `SCR-F7`) | sorte typée par rang, charge fixe, état dans des composants | aucune allocation par attente ; aucune recherche par nom ; reprise rejouée et sauvée | essai `waiting_allocates_nothing` (C-2) ; `resume_kind_rename_breaks_build` (essai de compilation qui doit échouer) |

### 3.7 Les modèles d'objets (EX-3, Q-9, DEC-352)

**Un modèle est une composition** de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9 : objets, composants, valeurs, variantes,
surcharges champ par champ, héritage par instance de composition. Ce design ne crée **aucun** second
format de « prefab ». Il ajoute la création **en jeu** d'après un modèle.

- **Dans l'éditeur et en développement**, la source est le document : la résolution de `t3dd_scene`
  (`Resolution`, ouverte une fois et partagée, A15.10 : aucune allocation chaude) donne les objets.
- **Dans un jeu livré**, la source est un asset cuit de sorte `model` : la forme résolue aplatie, en
  colonnes, prête pour la création en masse (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.17 laisse ce choix à P4) : demande D-8 à
  018.
- `ModelSpawner::create(model, variant, at) -> PendingInstance` prépare, par le `DeferredWriter`, un **lot
  de création** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, lots de création réutilisés, lot `053-monde-lots-de-creation-reutilises`) ;
  les entités naissent au point d'application suivant, dans l'ordre de la clé. Commande
  `game.instance.create {model, variant?, at, parent?}` pour le même chemin.
- **Identités** : les entités nées d'un modèle prennent l'identité dérivée de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8 à partir
  de l'estampille de la commande ou du système qui les crée et de leur identifiant d'origine dans le
  modèle : même identité sur le serveur et le client, sans échange.
- **Surcharges à la création** : le jeu écrit des valeurs de composants dans le même lot
  (`PendingInstance::set`), comme une surcharge d'instance ; aucune résolution n'est refaite.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| un « prefab » qui ajoute un composant n'est plus « données seules » : il est compilé et repasse par le script de construction à chaque création (`CL-12`) | tout modèle est une donnée, sans compilation, quel que soit son contenu ; la construction ne tourne que pour les types qui ont un système de construction | aucune compilation pour composer ; création en masse | `bench/code-de-jeu-modeles` : 10⁴ créations d'un modèle de 8 objets par pas ; essai `model_with_components_needs_no_build` |

### 3.8 La passe de construction (EX-4)

**Le besoin.** Calculer la configuration d'un objet à sa naissance, et dans l'éditeur à sa
modification, avec un contrôle des créations pendant ce calcul.

- Un système se déclare de phase `construction` (une phase nommée par le module, `PhaseName` de `SystemDecl` : aucune ligne d'`ecs` à changer). Il lit `RowsAdded<T>` (les
  lignes nées au dernier point d'application) et, dans l'éditeur, `RowsChanged<T>` sur les types qu'il
  construit. Il écrit par le `DeferredWriter`.
- **Une création pendant la passe** est permise et différée : ses entités naissent au point
  d'application suivant et seront construites au pas suivant. Une chaîne de constructions qui crée sans
  fin est bornée : chaque entité née d'une construction porte la profondeur de sa chaîne
  (`ConstructionDepth`, 1 octet) ; au-delà de `game.construction.max_depth`, la création est refusée
  (`game.construction_too_deep`, avec la chaîne des modèles).
- **Dans l'éditeur**, une modification de champ ne reconstruit que l'entité touchée, par `RowsChanged<T>` ;
  rien n'est détruit puis refait.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| à chaque geste dans l'éditeur, le script de construction range les données, détruit les composants, refait tout, réapplique (§4.3 de `001-…`) ; création refusée pendant la construction (`INV-7`, `CL-5` : objet nul) | reconstruction de l'entité touchée seulement ; création différée et bornée, refus nommé | coût d'un geste proportionnel à ce qui change | essai `editor_edit_rebuilds_only_the_touched_entity` ; `construction_chain_is_bounded` |

### 3.9 Les contrats entre objets (EX-10)

Un **contrat** est un type d'événement ou une commande qui porte sa cible (`target: EntityHandle`).
L'envoyeur n'a pas à connaître le type de la cible. Le récepteur est le système qui lit ce type
d'événement et filtre par les composants qu'il attend. **Comportement défini sans contrat** : une
cible qui n'a aucun composant écouté ne voit rien ; l'envoi n'a aucun effet et n'est pas une erreur.
En sortie « test », le système `game.contract_audit` (marque `test`, absent d'un jeu livré) compte les
contrats sans lecteur par type (`game.contract_unread`), pour l'auteur.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| un message d'interface sur un objet qui ne l'implémente pas est sans effet, en silence (§3 de `001-…`) | sans effet aussi, **et** compté en sortie « test » | l'auteur voit les contrats mal câblés | essai `unread_contract_is_counted_in_test_output` |

### 3.10 Les travaux longs (EX-11)

`GameJobs::spawn(&JOB_DECL, input) -> GameJobHandle` lance une tâche de la bande de fond de
l'ordonnanceur (`Band::Deferred` de `t3dd_tasks`). Le travail est une fonction Rust pure sur ses entrées (un chemin
d'asset, des octets, des nombres). **Son résultat rentre dans le monde comme une commande datée**
(DEC-132) du pas où il arrive : il est relevé, rejoué, et identique sur le serveur et le client. Un
monde qui prédit ne lance pas le travail : il reçoit la commande de l'autorité, par le chemin commun
(aucun test « en réseau ou non » dans le code du jeu, DEC-136). Plafond `game.job.max_in_flight` ; au-
delà, `game.job_limit`. Un travail est annulé avec son module (`stop` rend tout, `core.md` §3.16) ou par
`game.job.cancel`.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| une action asynchrone est un objet fortement référencé, gardé du ramasse-miettes, qui rappelle le graphe sur le fil de jeu ; alerte à 10 000 en développement (§6 de `001-…`) | une tâche de fond et une commande datée ; plafond en livraison aussi | résultat rejouable ; aucune durée de vie liée à un ramasse-miettes | essai `job_result_is_a_dated_command` ; `job_limit_holds_in_shipped_build` |

### 3.11 Les services à portée (EX-12, Q-11, DEC-352)

| Portée | Ce qu'est le service | Créé quand | Dépendances | Filtre |
|--------|----------------------|-----------|-------------|--------|
| moteur (le processus) | l'état du module (`RunningModule`) | `install` du module | `requires` du manifeste | hôtes, plateformes, faits (`needs`) du manifeste (`core.md` §3.2) |
| monde | une ressource ECS déclarée par le module | à l'installation dans le monde | idem | idem, et la piste (un monde d'aperçu peut l'exclure) |
| joueur | `PlayerScoped<'_, T>` (seul générique entre crates, justifié au §4 de la partie 013) : une ressource `predicted` qui tient un `T` par place de joueur | à `play.player.add`, détruite à `play.player.remove` | idem | idem |

Aucun parcours de classes : la liste des modules est générée à la compilation, et chaque module dit ce
qu'il crée. Un service se lit par son type (`ResourceRead<'_, T>`, `PlayerScoped<'_, T>`) : c'est la poignée
typée de DEC-352. `game.service.list` liste les services vivants par portée.

**Le lien entre un profil et un joueur** (demande de `presentation.md` §13.6, DEC-251) appartient au
module `game` : `game.player.profile.set {player, profile}` lie un profil de réglages
(`setting.user.create`, `reglages.md` §3.4) à un joueur de `play.player.*`, et le dit au module `input`
par sa fonction publique (demande D-9 à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; `game.player.profile.get` le lit. Le lien
est un réglage de session, pas une donnée de partie.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| sous-systèmes découverts en parcourant les classes dérivées, sur le fil de jeu (`SCR-F14`, §6 de `001-…`) ; aucune commande ne les liste (trou du §16) | liste générée, services lisibles par `game.service.list` | démarrage indépendant du nombre de services ; services pilotables | essai `service_list_matches_modules` |

### 3.12 Le découpage des responsabilités (EX-13)

| Responsabilité | Ce qui la porte | Ce que le jeu écrit |
|----------------|-----------------|---------------------|
| session | l'hôte et ses pistes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | rien |
| règles | systèmes du module du jeu | ses systèmes |
| état partagé | l'autorité du monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) | ses composants `saved` et `predicted` |
| joueur | `play.player.*`, liaisons des sources (`commandes.md` §3.16) ; `PlayerScoped<'_, T>` | ses services par joueur |
| personnage | une entité, `CharacterState` (027 §3.13) | ses forces et contraintes, son contrôleur (partie 012, §3.66) |

Aucune hiérarchie de classes n'est imposée ; un jeu peut ignorer toute ligne de ce tableau.

### 3.13 Les conditions de jeu (DEC-206, T-JEU-24)

Les dialogues et les quêtes ont besoin de conditions qu'un non-programmeur écrit **en données**, sans
langage embarqué (T-NON-48). Elles vivent une fois, ici, pour les deux mécaniques et pour le jeu.

- **La forme écrite** (dans un document de scène ou un graphe de données) : un arbre de nœuds typés.
  Feuilles : comparer une **source** à une constante (`<`, `≤`, `=`, `≠`, `≥`, `>`), tester une étiquette,
  tester l'état d'une quête, compter des objets, appeler un **prédicat** Rust enregistré par nom stable.
  Nœuds : `all`, `any`, `not`. Profondeur bornée par `game.condition.max_depth`.
- **Les sources** sont déclarées par les modules à leur `declare` (`ConditionSourceDecl` : nom stable,
  genre de valeur, accès en lecture) : `ability` déclare les attributs, `quest` les états, `inventory`
  les nombres d'objets, le jeu les siennes. `t3dd_game` ne dépend d'aucune mécanique.
- **La compilation au chargement** donne un programme plat en notation postfixe (`ConditionProgram`),
  sources et prédicats résolus en rangs au gel ; une source ou un prédicat inconnu est refusé au
  chargement avec son chemin dans le fichier (`game.condition_unknown_source`).
- **L'évaluation** est une fonction pure du monde en lecture, sans allocation (pile fixe de
  `game.condition.max_stack` valeurs), appelée par les systèmes des mécaniques.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| la logique d'un non-programmeur passe par un graphe interprété ; des nœuds purs sont recalculés devant chaque consommateur (`SCR-F11`, `CL-6`) | conditions typées compilées au chargement en programme plat ; chaque sous-expression évaluée une fois | évaluation sans allocation, sans interprétation de graphe | `bench/code-de-jeu-conditions` : 10⁵ évaluations d'une condition de 16 nœuds ; essai `condition_eval_allocates_nothing` |

**La mémoire d'intention** (T-JEU-16) vit aussi dans `t3dd_game` : `IntentMemory`, composant de taille
fixe (`game.intent.memory_slots` cases), où le gestionnaire d'une commande d'entrée note
`(commande, pas, valeur)` ; un contrôleur demande « cette commande dans les N derniers pas ? ». Le temps
de grâce d'un contrôleur est une lecture de cette mémoire et une minuterie de pas. Le mouvement reste
celui de 027 (partie 012, §3.66).
