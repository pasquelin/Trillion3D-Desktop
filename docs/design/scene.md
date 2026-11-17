# Design — Le document de scène

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (première passe ; les choix marqués `[à mesurer : banc préparatoire prep-scene-formats, Q-SC…]` attendent le banc demandé, ceux marqués `[à mesurer : bench/scene-document, …]` le banc annoncé, ceux marqués `[à accorder avec …]` l'accord avec les designs écrits en même temps) |
| **Specs d'entrée** | `docs/specs/core-modele-objet.md` (4.7 à 4.10, S12 à S16, §7, CL-21 à CL-35, `OBJ-F25` à `OBJ-F37`, EX-21 à EX-31, Q-15 à Q-22) ; `docs/specs/pilotage-et-automatisation.md` (EX-8, EX-10, EX-11, Q-3, Q-5, Q-10, Q-12) ; à connaître : `assets-registre-et-cook.md`, `assets-chargement-et-streaming.md`, `monde.md` ; étude `docs/references/trillion3d-actions-et-mcp.md` (§3.4, §4, §5) |
| **Crates concernées** | `t3dd_scene` |
| **Designs dont celui-ci dépend** | `ecs.md` (sa base : §3.15), `core.md`, `commandes.md`, `reglages.md`, `frame.md`, `ordonnanceur.md`, tous en BROUILLON sur `develop` le 2026-11-17 ; ce que ce design attend de chacun et lui fournit est en §13 |

Sources de ce design, lues le 2026-11-17 : les specs et l'étude ci-dessus ; `docs/plan/P1-coeur.md`
en entier ; les décisions DEC-060, DEC-063, DEC-066, DEC-083, DEC-086, DEC-091 à DEC-105 ; les six
designs de P1 ; la documentation des bibliothèques candidates à la version citée ; des pages
publiques citées là où elles servent (§8). Un essai compilé hors du dépôt (toolchain 1.99.1,
édition 2024, `toml` 1.2.1 et `toml_parser` 1.1.5) a vérifié trois points dont dépend la forme du
fichier : la forme de §3.4 est du TOML 1.1 valide, lu en entier par `toml` ; chaque bloc qui
commence par `[[object]]` se lit **seul**, sans le reste du fichier ; l'analyseur à événements
de `toml_parser` rend clés, valeurs et commentaires avec leur empan, sans construire d'arbre.
Aucune vitesse n'a été mesurée : tout chiffre de vitesse est une proposition, marquée. Rien ici
ne vient du source d'Unreal : les constats sur Unreal sont ceux de la spec, et aucun choix ne
repose sur ce qu'elle marque `[à vérifier]` (la détection d'identifiants en double, ce que son
éditeur montre d'une surcharge sans cible, l'usage du suivi par état de modification) : ce
design fait mieux dans tous les cas, quelle que soit la réponse.

## 1. Objectifs et non-objectifs

Ce design pose **le document de scène** : ce que l'éditeur ouvre et enregistre, ce que le jeu
charge, ce que les commandes et l'annulation modifient.

- **le modèle** : le document est la vérité, le monde de l'ECS en est la projection ; ce qui vit
  où selon qu'on édite, qu'on joue en développement ou qu'on joue un jeu livré ;
- **le format en source** : du TOML 1.1 sous une forme canonique, un objet par bloc, lisible,
  comparable ligne à ligne, fusionnable par git, lu en flux et en parallèle ;
- **les versions et la migration** : une version de format, une version par type de composant,
  des pas de migration déclarés et testés ;
- **ce que le code ne connaît pas** : gardé tel quel, réécrit à l'identique, signalé avec le
  nom de son module ;
- **les valeurs gravées** : le fichier dit ce que l'auteur a, pas un écart à un défaut qui peut
  changer ;
- **les identités** : 128 bits par objet, sans horloge, sans coordination entre auteurs ;
- **les compositions** : un seul mécanisme (instance, variante, surcharge champ par champ,
  imbrication) au lieu de quatre ;
- **plusieurs documents**, la **projection** dans un ou plusieurs mondes, le **chargement**
  sans blocage, l'**enregistrement** sûr, l'**annulation** par document, **plusieurs clients**
  à la fois, les **réglages de scène** ;
- les commandes `scene.*` et la forme de l'historique (`history.*`).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le format cuit, lisible sans désérialisation, et le cook | P4, `assets.md` ; ce design lui donne une forme résolue et ses garanties (§3.17) |
| Les entrées-sorties asynchrones du système (Metal IO, io_uring) | P4, `io-et-streaming.md` ; en P1 la lecture d'un fichier est une tâche de service déclarée bloquante (§3.12) |
| Le découpage d'un grand monde en cellules et leur streaming | P6, `monde.md` ; ce design lui prépare la lecture sélective et les tranches (§3.10) |
| Les panneaux de l'éditeur (arbre de scène, inspecteur) | P3b, `editeur.md` ; ils n'appellent que les commandes de §9 |
| L'outil de fusion à trois voies, la collaboration en direct entre machines | P8, `editeur-complet.md` (DEC-088 : travail à plusieurs sur un projet versionné) ; ce design rend la fusion ligne à ligne de git sans conflit artificiel (§3.4) |
| Le mode Play dans un processus enfant | P8, `mode-play.md` ; il reçoit le document ou sa forme résolue |
| La conversion vers le document de niveau de Trillion3D | P8b, `export-web.md` (DEC-060) ; ce design ne l'empêche pas (§8, « Export web ») |
| Le profil de livraison d'un jeu (ce qu'il lie) | P7, `application-native.md` (§3.2) |
| La vie des assets et leurs références | P4, `assets.md` ; le document les stocke comme des valeurs |
| Le rechargement à chaud des types | P7, `code-de-jeu.md` ; les alias et la migration en sont la base |

**En quoi ce système fait mieux qu'Unreal.** Le document ne touche ni à l'image ni au temps de
frame en régime établi : un module `scene` allumé et sans commande ne fait **aucun** travail par
frame (§3.11, §6) ; C-10 n'en reçoit qu'une garantie (aucun coût), C-11 est sans objet. Ses gains
se montrent sur le temps et la mémoire de l'édition et du chargement, et sur ce qui n'est jamais
perdu.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Rien n'est perdu en silence** : un composant d'un module absent, un type retiré, un champ inconnu, un bloc trop récent, une surcharge dont la cible a disparu, une référence pendante sont gardés tels quels, réécrits à l'identique et signalés avec leur module, leur fichier et leur ligne | `OBJ-F28`, CL-22, CL-25, CL-28 : la conservation des inconnues est éteinte par défaut, les surcharges orphelines sont élaguées sans trace | test `unknown_blocks_round_trip_bytes` : ouvrir puis enregistrer sans le module donne un fichier identique octet pour octet ; test `orphan_overrides_survive_base_change` |
| **Une identité qui ne dépend ni du nom, ni du fichier, ni de l'emplacement**, pour chaque objet de document : les liens survivent au renommage, au déplacement et à la fusion, sans redirection à entretenir ; le fichier d'un objet ne change pas quand on le renomme | `OBJ-F29`, `OBJ-F30`, `OBJ-F31`, `AST-F6` : liens par chemin de noms, fichier dérivé du nom, identité stable réservée à quelques familles d'objets | tests `rename_keeps_links`, `move_keeps_file` ; banc préparatoire `prep-scene-formats` Q-SC5 (fusions sans conflit artificiel) |
| **Une annulation qui coûte ce que coûte la modification** : un champ changé enregistre l'ancienne et la nouvelle valeur du champ, pas une copie de l'objet ; un agent annule **son** pas, pas celui d'une personne | `OBJ-F36` : copie sérialisée complète de l'objet par transaction ; une seule pile | `bench/scene-document` (banc annoncé), B5 : ≤ 64 octets plus deux fois la taille du champ par pas ; test `selective_undo_refuses_on_overlap` |
| **Moins de mémoire par objet en édition** : un objet placé avec une référence de maillage, document et projection compris, pèse au moins cinq fois moins que la somme des membres d'un objet de jeu et de son composant de maillage dans l'éditeur d'Unreal (3 168 octets, relevé de la spec) | spec §7 (tailles relevées en éditeur) ; `OBJ-F14` | `bench/scene-document`, B4 : ≤ 600 octets par objet `[à mesurer : bench/scene-document, B4]` |
| **Un chargement qui ne bloque jamais une frame** : lecture et décodage en tâches de service, application par tranches bornées **en durée** (pas en nombre d'objets), aucune collecte globale au retrait | `OBJ-F37`, CL-33, CL-34, `STR-F2` à `STR-F4` : mise en place par paquets de 10 composants avec échéance vérifiée entre paquets, collecte complète à chaque niveau retiré, chargement bloquant courant | `bench/scene-document`, B2 : part de la frame prise par l'application ≤ budget + coût d'un groupe, au p99 ; test `unload_touches_only_its_entities` |
| **Des migrations déclarées, rejouables et testées une à une**, dont l'état se lit sans lire le code ; un document plus récent que le moteur s'ouvre en lecture partielle au lieu d'être refusé en entier | `OBJ-F26`, `OBJ-F27` : conversions écrites à la main dans la lecture de chaque classe, refus du document entier | test `every_migration_step_has_a_fixture` ; commande `scene.migration.list` |

## 2. Exigences reprises des specs

### `core-modele-objet.md`

Les exigences EX-1 à EX-20 sont celles du monde : `ecs.md` y répond (§2 de `ecs.md`). Ce design
répond à celles du document.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-21` un document ancien se relit ; ce que le code ne sait pas lire n'est jamais lu de travers en silence ; le refus nomme le domaine et la version | §3.5 : version de format et version par bloc de composant ; un bloc qu'aucune migration ne sait monter, ou plus récent que le code, est gardé tel quel, en lecture seule, et nommé (type, version lue, version du code, fichier, ligne) ; le reste du document s'ouvre |
| `EX-22` chaque conversion couverte par un test sur un document de chaque version ; l'état de conversion se lit sans lire le code | §3.5 : un pas de migration est déclaré avec son exemple avant et après ; un test exige un exemple par pas ; `scene.describe` et `scene.migration.list` |
| `EX-23` ce que le code ne connaît pas est conservé ou signalé, jamais perdu sans message | §3.6 |
| `EX-24` changer un défaut ne change pas en silence le sens des documents | §3.7 : valeurs gravées ; un champ nouveau est rempli par un pas de migration qui déclare sa valeur |
| `EX-25` un renommage n'empêche pas de relire un ancien document et ne coûte rien à qui n'ouvre que des documents à jour | §3.5 : alias de type, de champ et de variante (`ecs.md` §3.14), consultés seulement quand un nom lu est inconnu |
| `EX-26` une instance distingue ce que l'auteur a fixé de ce qui vient de la source ; ce qui ne peut plus s'appliquer est listé | §3.9 : surcharges explicites, gardées même égales à la source ; orphelines gardées et listées |
| `EX-27` réutiliser des classes, des niveaux et des sous-ensembles, avec imbrication, sans dupliquer les données de la source | §3.9 : un document sert de composition ; une seule copie en mémoire par document source, quel que soit le nombre d'instances ; imbrication à toute profondeur |
| `EX-28` une identité qui ne dépend ni du nom, ni de l'emplacement, ni du fichier ; une copie reçoit une identité neuve ; l'identité désigne le même objet dans deux versions | §3.8 |
| `EX-29` un renommage ou un déplacement ne casse aucun lien et ne laisse rien à entretenir | §3.8, §3.10 : liens par identifiant ; le chemin d'un fichier n'est qu'une indication rafraîchie |
| `EX-30` annulation proportionnelle à la modification ; toute action d'outil annulable ; mémoire bornée, perte annoncée | §3.14 |
| `EX-31` ajout au monde borné en temps par frame, indépendant de la taille du monde ; sortie sans collecte globale | §3.11, §3.12 |
| S12 versions et migration ; S13 composition à écarts ; S14 identité d'édition ; S15 annulation ; S16 mise en place progressive | §3.5 ; §3.9 ; §3.8 ; §3.14 ; §3.12 |

| Question | Réponse |
|----------|---------|
| `Q-15` plus petit élément qui porte une identité stable | l'**objet** du document (`StableId`) ; un composant se désigne par (objet, nom stable du type), un champ par (objet, type, chemin de champ) ; une surcharge par (chaîne d'instances, objet cible, type, champ). Aucune autre famille d'identités (§3.8) |
| `Q-16` une version unique ou une par domaine ; que faire d'un domaine inconnu | les deux, à deux niveaux : une version du **format** (la grammaire du fichier) et une version **par type de composant**, écrite sur chaque bloc ; un type inconnu est gardé tel quel (§3.5, §3.6) |
| `Q-17` défaut gravé ou hérité | **gravé** (§3.7) ; un changement de défaut ne touche pas les documents existants ; une valeur partagée qui doit suivre une source passe par une composition |
| `Q-18` lien vivant avec la source ou copie | vivant par défaut (instance) ; détacher (`scene.instance.set {detach}`) copie les objets dans le document avec des identités neuves, sur demande, comme un pas d'annulation (§3.9) |
| `Q-19` montrer ce qui n'a pas pu se réappliquer | liste par instance (`scene.instance.get`, `scene.override.list {orphaned}`), événement `scene.overrides_orphaned` à l'ouverture et quand la source change ; rien n'est retiré sans commande (§3.9) |
| `Q-20` fusionner deux versions sans outil dédié | oui, ligne à ligne par git, tant que deux auteurs ne touchent pas le même champ : un objet par bloc, trié par identifiant, un champ par ligne, ordre des frères par clé (§3.4) `[à mesurer : banc préparatoire prep-scene-formats, Q-SC5]` ; l'outil de fusion par champ est à P8 |
| `Q-21` annulation par journal de commandes ou copie d'état ; une action qui n'est pas une commande | ni l'un ni l'autre : un pas garde le changement minimal **et son inverse**, calculés à l'application (§3.14). Toute modification du document est une commande `scene.*` : il n'existe pas d'autre chemin d'écriture |
| `Q-22` le nom lisible est-il une donnée comme une autre | oui : un champ de l'objet, séparé de l'identité et du fichier ; projeté dans le composant `Name` de `ecs.md` |

### `pilotage-et-automatisation.md`

Les autres exigences (déclaration, surfaces, sécurité, réglages) sont à `commandes.md` et
`reglages.md`.

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `EX-8` commandes destructrices marquées, essai à blanc, transaction annulable ; appels de modification d'un client externe transactionnels par défaut | toute modification du document est une commande `edit` : un pas par appel et par document, sans rien à demander (§3.14) ; l'essai à blanc rend le changement calculé par l'édition pure, sans l'appliquer (§3.14) ; les commandes `destroy` sont rares et nommées (§9) |
| `EX-10` événements abonnables, dont le changement de scène | `scene.changed`, `scene.opened`, `scene.loaded`, `scene.saved`… (§9) |
| `EX-11` une suite de commandes se rejoue avec le même résultat | identités tirées de la source du contexte de commande, mêmes identifiants au rejeu ; refaire ne tire rien de neuf (§3.8, §3.14) |
| `Q-3` commandes, tampons différés et transactions | une commande `scene.*` change le document à la frontière, pousse un pas, puis projette dans le monde par les mêmes changements que tout le monde (`insert_reflected`, `SpawnBatch`) ; le tampon différé de l'ECS n'est pas un pas (`commandes.md` §3.8.1) |
| `Q-5` garanties sur plusieurs commandes | `command.batch {atomic}` de `commandes.md` : un pas par document touché ; ce design fournit l'inverse de chaque pas pour le retour arrière (`StepSink::rollback_scope`) |
| `Q-10` référence stable à une entité pour une IA | `ObjectRef` : identifiant stable, chemin dans un document, ou poignée de session ; formes textuelles en §3.8 |
| `Q-12` essai à blanc d'un effet qui dépend de la simulation | le plan d'une commande `scene.*` décrit le document après l'édition et les entités que la projection créerait, retirerait ou toucherait ; il ne simule aucune frame (`commandes.md` §3.6) |

### Les specs d'assets et du monde (ce que ce design prépare)

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `assets-registre-et-cook` EX-1, Q-1, Q-2 : identité d'un asset qui survit au renommage, sans redirection | un document de scène est un fichier du projet : son identité est le `StableId` écrit dans son en-tête, pas son chemin (§3.10) ; P4 étend la règle aux autres assets |
| `assets-registre-et-cook` EX-13 : cook déterministe | la forme résolue d'un document est canonique et déterministe (§3.17) |
| `assets-registre-et-cook` EX-17 : collision d'identifiants détectée à la création | un identifiant en double dans un document ou entre deux documents est signalé dès l'ouverture, avec les deux emplacements (§3.8) |
| `assets-registre-et-cook` Q-6, Q-7 : données dérivées de l'éditeur, format de développement distinct | le format source se lit en flux, sans copie optimisée à côté ; le format livré est celui de P4, tiré de la forme résolue (§3.17) |
| `assets-chargement-et-streaming` EX-1, EX-6, Q-3 : ne jamais bloquer au-delà du budget, budget exprimé comment | §3.12 : budget en durée par point de service, lectures en tâches de service |
| `assets-chargement-et-streaming` EX-2, Q-10 : lire sans désérialiser ; part évolutive du format | en source, chaque bloc porte ses noms et sa version (la part évolutive) ; la lecture sans désérialisation est celle du cuit (P4) |
| `assets-chargement-et-streaming` EX-7, EX-10, EX-12 : déchargement déterministe, aucune allocation par objet, annulation qui libère tout | §3.12 : retrait des seules entités de la scène ; colonnes typées, pas d'allocation par objet ; `job.cancel` défait ce qui est appliqué |
| `monde` EX-2 : un descripteur léger par objet sans le charger | lecture sélective : seuls les types demandés sont décodés, les autres blocs sautés (§3.10) |
| `monde` EX-14, EX-16, Q-14 : contenu injecté à chaud ; instance intégrée ou à part ; un ou deux modèles de composition | inclusions et instances (§3.9, §3.10) ; un seul modèle de composition, le choix « intégré ou à part » revient au cuit et au streaming de P6 |
| `monde` EX-17, Q-15 : un paquet par cellule, cook incrémental sans charger chaque objet | la forme résolue porte une empreinte de contenu par objet (§3.17) ; les tranches source sont indépendantes des cellules |

### L'étude de Trillion3D (propositions pesées)

| Proposition | Prise en compte |
|-------------|-----------------|
| `EX-6` une action d'édition = un pas, identité du pas par l'appel | §3.14, avec `commandes.md` §3.8.1 |
| `EX-7` historique lisible et pilotable par document | `history.*` (§9) |
| `EX-8` le document est la vérité, le moteur la projection, résultat lu dans le document | §3.3, §3.11 ; l'exception « l'objet mène pendant un glisser » n'existe pas ici (§3.11) |
| `EX-17` source d'identifiants et de temps injectable, session exportable | §3.8 : aucune horloge ni hasard dans le module ; la graine vient du contexte |
| `EX-18` essai à blanc général | §3.14 |
| `EX-20` migration de format à la lecture, version explicite | §3.5, avec des versions par type en plus |

### Ce que les autres designs attendent de celui-ci

| Attendu | Réponse |
|---------|---------|
| `commandes.md` §3.8.1, §13 : `StepSink` et `UndoEntry`, l'édition pure qui sert le plan d'un essai à blanc, la forme textuelle d'`ObjectRef`, la source d'identifiants, `history.*` | §3.14, §3.8, §4, §9 |
| `core.md` §3.9 : état restaurable de la source d'identifiants ; ce qui est gardé d'un composant d'un module absent | §3.8, §3.6 |
| `ecs.md` §3.15 : format, versions, migration, inconnues, défauts, compositions, identités, liens, annulation, projection, calendrier de chargement, chemin lisible, fusion | §3.3 à §3.14 |
| `reglages.md` §13 : source « scène », `scene.setting.*`, rien de perdu | §3.16 |
| `frame.md` §13 : le chargement crée sa piste ; une projection volumineuse passe par le point de service | §3.11, §3.12 |

## 3. Architecture

### 3.1 La crate et sa place

```text
couche 0  t3dd_base (StableId, IdSource), t3dd_alloc, t3dd_collections (FastMap, ContentHash, NameId),
          t3dd_journal
couche 1  t3dd_reflect, t3dd_ecs (World, SpawnBatch, StableIdentity, Name, ChildOf, Placement),
          t3dd_tasks, t3dd_command (StepSink, gestes), t3dd_settings, t3dd_frame, t3dd_module
          t3dd_scene   le document de scène, module « scene »
                       ← base, alloc, collections, journal, reflect, ecs, tasks, command,
                         settings, frame, module ; toml_parser (lecture) ; zmij si Q-SC4 le retient
```

Une seule crate, `t3dd_scene`, sans script de build (DEC-094), sans macro procédurale à elle :
les composants sont décrits par `t3dd_reflect` et les migrations se déclarent par une macro
déclarative (§3.5). Ses modules internes suivent les lots (§14) : `format` (lecture, écriture,
forme canonique), `migrate`, `document`, `identity`, `compose`, `project`, `load`, `save`,
`edit`, `diff`, `commands`, `settings`.

Une seconde crate n'est pas demandée : séparer « ce qui charge » de « ce qui édite » ne
retirerait rien d'un jeu livré, qui ne lira que des scènes cuites (§3.2), et obligerait les
commandes `scene.*` à vivre dans deux domaines.

### 3.2 Module au choix ou socle (DEC-101)

**Le document de scène est un module, pas le socle.** C'est un écart à `core.md` §3.2, qui
range `t3dd_scene` dans le socle ; il est demandé par amendement (§13). La raison : le socle est
ce sans quoi « un projet n'a ni monde, ni boucle, ni pilotage ». Un projet sans document de
scène a tout cela : il crée ses entités par code ou par commandes `entity.*`, et, à partir de P4,
il charge des scènes **cuites** par le chargeur d'assets, qui ne dépend que du monde
(`SpawnBatch`, index des identités stables). Le document, son format source, sa migration, son
annulation et ses commandes d'édition ne servent qu'à qui **édite** ou lit des sources.

| | |
|---|---|
| Identifiant du module | `scene` ; domaines possédés : `scene` (et `history` si l'historique reste chez lui, §3.14 et §13) |
| Hôtes | `editor`, `tool`, `game` |
| Actif par défaut dans un nouveau projet | **oui** : chaque projet édite et charge ses scènes en développement ; l'exemple `p1-simulation` en dépend |
| État initial | allumé en développement ; dans un jeu livré, voir ci-dessous |
| Dépend de | le socle seul |
| Ce qui se passe quand le projet ne le prend pas | ses commandes n'existent pas (`module_absent` : « les commandes `scene.*` viennent du module `scene` ») ; un `ObjectRef` en forme de chemin rend `module_absent`, les deux autres formes marchent (index du monde) ; la source « scène » des réglages reste vide ; les scènes cuites (P4) se chargent quand même |
| Pris mais éteint | aucun document ouvert, aucune tâche, aucune mémoire hors du code ; ses commandes rendent `module_off`. L'éteindre est refusé tant qu'un document a des changements non enregistrés (`unavailable`, avec la commande qui enregistre) ; les entités déjà projetées restent dans le monde : elles appartiennent au monde |
| Pris, allumé, sans commande | **rien** : aucun système dans le graphe de frame, aucune tâche, aucune lecture à chaque frame. Le module ne travaille qu'à la réception d'une commande, au point de service quand une projection attend, et dans ses tâches de chargement et d'enregistrement |

**Un jeu livré.** À partir de P4, ses scènes sont cuites : il n'a pas besoin du module, et le
profil de livraison de P7 ne devrait pas le lier. Ce qui permet à un module d'être pris en
développement et absent du jeu livré (un module « de développement ») est un mécanisme de
`core.md` et d'`application-native.md` `[à accorder avec core.md et application-native.md]`.
Un jeu qui charge des niveaux écrits par ses joueurs en source (mods) le prend dans son profil de
livraison. Avant P4, aucun jeu n'est livré.

### 3.3 Le document est la vérité : ce qui vit où

**Le contrat.** Le document est ce que l'auteur a écrit ; le monde de l'ECS en est une
**projection**, qu'on peut jeter et refaire. Quatre garanties en découlent, chacune avec son
test :

| Garantie | Ce qui la tient | Test |
|----------|-----------------|------|
| Le monde se refait à l'identique depuis le document | la projection est une fonction du document (§3.11) | `reproject_gives_same_content` : projeter, vider le monde, reprojeter ; empreintes `content` de `ecs.md` égales |
| La simulation n'écrit jamais le document | le document n'a qu'un chemin d'écriture : les commandes `scene.*` (§3.14) ; aucun système n'y a accès | lecture de code ; test `systems_cannot_reach_document` (le type du document n'est ni une ressource ni un composant) |
| Tout l'état écrit par l'auteur se lit sans faire tourner le monde | les lectures `scene.*` lisent le document | `scene_reads_without_world` (hôte outil, aucune piste) |
| Enregistrer écrit le document, pas le monde | `scene.save` sérialise le document ; ce qui vient du monde y entre seulement par `scene.world.import` (§3.11) | `simulation_changes_not_saved` |

**Ce qui vit où, selon ce qu'on fait.** Le choix structurant (point 1 du brief) : seul celui qui
édite paie le document.

| Situation | Ouverture | Ce qui vit en mémoire | Ce qui n'y vit pas |
|-----------|-----------|------------------------|--------------------|
| L'éditeur, un outil, un agent qui édite | `scene.open {mode: "edit"}` | le **document** (enregistrements, colonnes typées, blocs inconnus, surcharges, commentaires), son historique, une carte de projection par monde (8 octets par objet et par monde) ; le monde projeté | le texte du fichier |
| Un jeu en développement (l'exemple, une partie lancée par l'outil) | `scene.open {mode: "play"}` | **rien du document** une fois chargé : le décodage remplit directement les lots de création de l'ECS ; il reste un petit état de scène chargée (identifiant, nombre d'entités, réglages de scène, erreurs) | le document, l'historique, les blocs inconnus (signalés, puis oubliés : rien ne sera réécrit) |
| Un jeu livré (P7, scènes cuites de P4) | chargeur de `assets.md` | le monde seul | le module `scene` |

**Ce que cela coûte, et comment on le saura** (`bench/scene-document`, banc annoncé, §12) :

| Coût | En édition | En jeu | Mesure |
|------|-----------|--------|--------|
| mémoire par objet | document (≈ 80 octets d'enregistrement + 32 d'index + la taille des valeurs, §6) **plus** la projection dans le monde | la projection seule ; `StableIdentity` (16 octets) et son entrée d'index gardés par défaut (`scene.play.stable_ids`) | B4 |
| une édition d'un champ | changer la valeur dans le document, calculer et garder l'inverse, projeter une valeur : O(taille du champ) | sans objet | B5, B6 |
| une ouverture | décoder, bâtir le document, projeter : environ deux copies des valeurs, la seconde par colonnes | décoder, projeter : une copie | B1, B2 |
| un enregistrement | sérialiser les tranches modifiées seulement, hors de la frame | sans objet | B7 |
| rien ne change | **zéro** | zéro | B8 ; test `idle_scene_costs_nothing` |

### 3.4 Le format source

**Choix : du TOML 1.1, sous une forme canonique que le moteur écrit toujours de la même
façon.** Le choix est pesé sur les trois critères de DEC-102 au §10 ; la vitesse de lecture le
confirme ou l'amende `[à mesurer : banc préparatoire prep-scene-formats, Q-SC1 à Q-SC3, règles 1
et 2]`. Il **partage** le choix de `reglages.md` (§3.11 de ce design-là) : même famille de fichiers
pour tout ce que l'auteur écrit, mêmes outils (coloration, validation), et la table des réglages
de scène a la forme d'un fichier de réglages (§3.16). Il y ajoute ce qu'une grosse scène exige :
lecture en flux sans arbre, découpage en blocs lus en parallèle, écriture canonique.

**Un fichier, en entier :**

```toml
format = "t3dd.scene.v1"
id = "9f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[include]]
document = "77aa00bb11cc22dd-0000000000000003"
path = "scenes/terrain.scene.toml"

# A crate on the floor
[[object]]
id = "9f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "9f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25]   # metres
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[object."anim.curve@2"]
keys = [
  { t = 0.0, v = 1.0 },
  { t = 1.0, v = 0.1 },
]

[[object]]
id = "9f2c4a1b7e3d5f60-000000000000002b"
name = "Tower A"
instance_of = { document = "a91f00000000beef-0000000000000001", path = "scenes/props/tower.scene.toml" }
variant = "ruined"

[[object.override]]
target = "a91f00000000beef-0000000000000003"
component = "render.mesh_ref@4"
field = "material"
value = "5d0c11aa22bb33cc-0000000000000010"
```

**La forme canonique** (ce que l'écrivain produit ; le lecteur accepte tout TOML 1.1 valide qui
respecte le schéma, et le remet dans cette forme au prochain enregistrement) :

| Règle | Pourquoi |
|-------|----------|
| En tête : `format`, `id` (identité du document), `layout` si les objets sont en tranches ; puis `[settings.*]`, les `[[include]]`, les `[[variant]]` (§3.9), puis les objets | l'en-tête change rarement : il n'est presque jamais en conflit |
| **Un objet par bloc** `[[object]]`, avec ses clés propres (`id`, `name`, `parent`, `order`, `instance_of`, `variant`), puis un tableau `[object."<type>@<version>"]` par composant, puis ses surcharges `[[object.override]]` | un bloc est un document TOML valide à lui seul (essai, §1) : il se lit seul, en parallèle ; deux auteurs qui touchent deux objets touchent deux blocs |
| **Objets triés par identifiant** ; composants triés par nom stable de type ; champs dans l'ordre de déclaration du type ; surcharges triées par (cible, type, champ) | l'ordre ne dépend pas de l'ordre des éditions : un objet inchangé s'écrit à l'identique ; deux auteurs aux graines de session différentes ajoutent leurs objets à des endroits différents du fichier (§3.8) `[à mesurer : banc préparatoire prep-scene-formats, Q-SC5, règle 5]` |
| **Un champ par ligne** ; une liste de valeurs composées : un élément par ligne, virgule finale | un changement de champ est un changement d'une ligne ; ajouter un élément en fin de liste ne touche pas la ligne d'avant |
| **L'ordre des frères est une clé par enfant** (`order`), pas une liste d'enfants dans le parent | deux auteurs qui ajoutent chacun un enfant au même parent ne touchent pas la même ligne (indexation fractionnaire, §3.8) |
| **La version du type est sur chaque bloc** (`@N`), pas dans une table d'en-tête | un document fusionné dont une moitié a été migrée et l'autre non reste exact : chaque bloc dit sa version ; aucune ligne que tous les auteurs touchent |
| Nombres flottants : l'écriture la plus courte qui se relit **au bit près dans le type du champ** (un `f32` s'écrit comme un `f32`), toujours avec une partie décimale ou un exposant ; `inf`, `-inf`, `-0.0` gardés ; un NaN s'écrit `nan` et perd sa charge (signalé à l'écriture) | sans perte, stable d'une écriture à l'autre, d'une machine à l'autre `[à mesurer : banc préparatoire prep-scene-formats, Q-SC4, règle 4]` |
| Entiers en décimal ; un `u64` au-delà de `i64::MAX` en texte décimal (TOML n'a que des entiers signés de 64 bits) | sans perte ; le type du champ est connu de la réflexion |
| Textes : chaînes TOML échappées ; un texte qui contient des fins de ligne en chaîne multiligne | lisible, comparable ligne à ligne |
| Identifiants, références d'entité : texte `"<16 hex>-<16 hex>"` (§3.8) ; lien vers un objet d'un autre document : `{ document = "…", object = "…" }` | lisible, cherchable, trié |
| Énumérations : une variante sans donnée en texte (`"dynamic"`) ; avec données, en table en ligne (`{ capsule = { radius = 0.4, height = 1.8 } }`) | un nom, pas un rang : réordonner les variantes ne change pas le sens |
| `Option` : la clé absente signifie « aucune valeur » ; toute autre clé est écrite, même égale au défaut (§3.7) | TOML n'a pas de valeur nulle ; l'absence d'un champ non optionnel est une erreur nommée, pas un défaut silencieux |
| Extension `.scene.toml` ; encodage UTF-8, fins de ligne `\n` | un seul format sur les trois systèmes |

**Les commentaires sont gardés.** Un commentaire est rattaché à l'élément qui le suit (objet,
composant, champ) ou à la ligne qu'il termine ; le document le garde et l'écrivain le remet à sa
place. Ce qui n'est pas gardé : les lignes vides et l'alignement, que l'écrivain normalise. Un
commentaire dont l'élément est supprimé part avec lui. C'est mieux que RON, JSON et la plupart
des formats de scène, qui perdent tout commentaire à la réécriture.

**Une scène, un fichier ou plusieurs.** Deux dispositions, même grammaire :

| Disposition | Fichiers | Quand |
|-------------|----------|-------|
| `single` (défaut) | `<nom>.scene.toml` | toute scène tant que l'auteur ne choisit pas autre chose |
| `sharded` | un dossier `<nom>.scene/` : `scene.toml` (en-tête, réglages, inclusions, variantes) et `objects/<xx>.toml`, une **tranche** par valeur d'une fonction fixe de l'identifiant (mélange des 128 bits, modulo le nombre de tranches, puissance de deux écrite dans l'en-tête) | les grosses scènes, sur commande (`scene.layout.set`) ; l'écrivain le propose quand un fichier dépasse `scene.file.shard_warn_bytes` |

La tranche d'un objet ne dépend **que de son identifiant** : le renommer, le déplacer dans la
hiérarchie ou dans le monde ne change pas son fichier (contraire de `OBJ-F30`, CL-29). Une scène
d'un million d'objets en 256 tranches fait des fichiers de l'ordre du mégaoctet `[à mesurer :
banc préparatoire prep-scene-formats, Q-SC7]`, que git et un éditeur de texte supportent ;
un enregistrement ne réécrit que les tranches modifiées. Un fichier par objet (un million de
fichiers) est écarté (§11). Changer le nombre de tranches réécrit toutes les tranches : c'est une
commande explicite, jamais un effet de bord.

**La lecture** (§3.12) : `toml_parser` émet des événements (ouverture de table, clé, valeur,
commentaire, chacun avec son empan) ; un lecteur conduit par la réflexion les range directement
dans les colonnes du document (édition) ou dans les lots de création de l'ECS (jeu), sans arbre
intermédiaire. Le fichier est d'abord découpé en blocs (les lignes qui commencent par
`[[object]]`, avec les commentaires qui les précèdent), puis les blocs sont lus par tranches en
tâches parallèles. Si la vitesse de `toml_parser` ne tient pas son seuil, un lecteur de la seule
forme canonique s'ajoute, écrit chez nous, et `toml_parser` reste le lecteur de tout fichier qui
n'est pas canonique (règle 1 de la demande de banc).

**Une erreur se lit** : fichier, ligne, colonne (calculées depuis l'empan, seulement quand il y a
une erreur), identifiant de l'objet s'il est connu, type et champ, code stable et raison ; un
marqueur de conflit de fusion laissé dans le fichier (`<<<<<<<`) a son propre message. Une erreur
dans un bloc n'empêche pas les autres de se lire (§3.12).

**L'écriture** est canonique et déterministe : mêmes données, mêmes octets, quel que soit l'ordre
des éditions, la machine ou le nombre de workers. Elle se fait en tâches de service sur un
instantané (§3.13).

### 3.5 Versions et migration

**Deux niveaux de version.**

| Version | Où | Qui la pose | Ce qu'elle couvre |
|---------|----|-------------|-------------------|
| du **format** | `format = "t3dd.scene.v1"` en tête | ce design | la grammaire du fichier : clés de l'en-tête, forme des blocs, des surcharges, des inclusions |
| du **type** | `@N` sur chaque bloc de composant | l'auteur du type (`#[reflect(version = N)]`, `ecs.md` §3.14) | la forme et le sens des champs d'un type ; l'empreinte de forme de `ecs.md` refuse à la compilation une forme changée sans version changée |

**Une migration est une suite de pas déclarés.** Un pas monte un type de la version `n` à `n + 1`.
Il est déclaré par le module qui possède le type, à son étape `declare`, comme une donnée
statique :

```rust
// in the module that owns physics.rigid_body (sketch)
scene_migrations! {
    "physics.rigid_body": 2 => 3, "mass is now in kilograms, was in grams",
        ops: [ScaleNumber { field: "mass", factor: 0.001 }],
        fixture: (r#"mass = 2000.0"#, r#"mass = 2.0"#);
    "physics.rigid_body": 3 => 4, "friction split into static and dynamic",
        run: split_friction,                                   // fn(&mut BlockValue) -> Result<(), MigrationError>
        fixture: (r#"friction = 0.5"#, "static_friction = 0.5\ndynamic_friction = 0.5");
}
```

| Forme d'un pas | Exemples | Ce qu'elle reçoit |
|----------------|----------|-------------------|
| **opérations déclarées** (données) | renommer un champ, retirer un champ (gardé comme inconnu si `keep = true`), **ajouter un champ avec une valeur écrite dans le pas**, changer d'unité par un facteur, renommer une valeur d'énumération | la valeur du bloc, en arbre de valeurs (`BlockValue` : tables ordonnées, listes, scalaires avec leur texte d'origine) |
| **fonction pure** | ce qu'aucune opération ne dit | la même valeur ; aucun accès au monde, au disque, à l'horloge |
| **pas d'objet** | répartir un composant en deux, en fusionner deux | la valeur de tous les blocs d'un objet ; rare, déclaré comme tel |

Les pas opèrent sur la **valeur du bloc avant qu'elle ne devienne le type Rust**, parce que la
forme ancienne n'existe plus dans le code. C'est ce qui permet d'écrire une migration sans garder
l'ancien type, et sans branche dans la lecture du type actuel (contraire de `OBJ-F26`).

**Rejouable et testé.** Un pas est une fonction pure de la valeur : le même bloc donne le même
résultat. Chaque pas porte son **exemple avant et après** ; le test
`every_migration_step_has_a_fixture` parcourt tous les pas déclarés par les modules présents et
échoue s'il en manque un, ou si l'exemple ne donne pas le résultat écrit. La chaîne entière d'un
type (de sa plus vieille version encore lue à la version courante) est rejouée sur l'exemple de
chaque pas (EX-22). Les pas de la **version du format** vivent dans `t3dd_scene`, avec leurs
exemples.

**Ce qui se passe à la lecture.**

| Cas | Ce qui est fait | Signalé |
|-----|-----------------|---------|
| bloc à la version courante | lu | — |
| bloc plus ancien, chaîne de pas complète | pas appliqués en mémoire, puis lu ; le fichier n'est **pas** réécrit à l'ouverture | `scene.describe` : par type, versions trouvées et pas en attente ; l'enregistrement suivant écrit la version courante, et le diff le montre |
| bloc plus ancien, un pas manque | bloc **gardé tel quel**, non projeté, en lecture seule | `scene.migration_missing` (type, version lue, version du code, fichier, ligne) |
| bloc **plus récent** que le code (un coéquipier a un moteur plus récent) | bloc gardé tel quel, non projeté, en lecture seule ; le reste du document s'ouvre et s'édite | `scene.type_version_too_new` |
| **format** plus récent que le moteur | le document ne s'ouvre pas : la grammaire elle-même peut avoir changé | `scene.format_too_new`, avec la version lue et celle du moteur ; aucun fichier n'est jamais réécrit par un moteur plus ancien |
| nom de type inconnu mais alias connu | résolu par l'alias, écrit sous le nouveau nom à l'enregistrement | `scene.describe` le liste comme renommage en attente |

Unreal refuse un document entier dès qu'un domaine est plus récent (`OBJ-F27`) ; ici seul le
bloc l'est, et il n'est jamais détruit.

**Migrer en lot.** `scene.migrate {paths, dry_run}` ouvre, migre et enregistre une liste de
documents (classe `persist`), et rend par document les pas appliqués, les blocs gardés et ce qui
reste à faire ; l'essai à blanc rend ce plan sans rien écrire.

### 3.6 Ce que le code ne connaît pas

| Donnée | Gardée | Projetée | Éditable | Signalée |
|--------|--------|----------|----------|----------|
| composant d'un **module absent** (le préfixe `module.` du nom stable désigne un module de l'annuaire que le projet ne prend pas) | le bloc, **octet pour octet**, commentaires compris | non : le monde ne stocke pas ce qu'il ne connaît pas (`ecs.md` §3.2) | non (lecture seule) ; supprimer l'objet le supprime avec lui | `scene.module_missing {document, module, types, count}`, une fois par document et par module (`core.md` §3.10) ; `project.module.suggest` le liste |
| composant d'un module **inconnu de l'annuaire** (moteur plus récent, module d'un tiers) | idem | non | non | `scene.type_unknown` |
| type **retiré** par un module présent (déclaré retiré, ou simplement absent) | idem | non | non | `scene.type_retired`, avec la raison si le module l'a déclarée ; `scene.migrate {drop_retired}` le retire, comme un pas annulable |
| **champ inconnu** d'un type connu | la ligne, rattachée au bloc, réécrite après les champs connus dans son ordre d'origine | le reste du composant oui | le reste oui | `scene.field_unknown` |
| **valeur invalide** (hors bornes, mauvais genre, champ obligatoire absent) | le bloc tel quel | non (le composant n'est pas projeté, l'objet l'est) | en remplaçant la valeur par commande | `scene.value_invalid` (fichier, ligne, champ, plage admise) |
| réglage de scène d'un module absent | la ligne de la table | non | non | `scene.setting_unknown` (§3.16) |

**Quand le module revient** (le projet le reprend et reconstruit) : à la prochaine ouverture,
les blocs gardés sont relus avec leur type, les migrations s'appliquent, et ils sont projetés
comme les autres. Rien n'a été perdu entre-temps, même si le document a été édité et enregistré
plusieurs fois sans le module. Un module pris mais éteint, lui, a ses types déclarés : ses
composants sont connus, gardés dans le document et dans le monde (`ecs.md` §3.2, rôle
`authored`).

**En mode jeu**, rien n'est gardé (rien ne sera réécrit) : les mêmes signalements partent, une
fois par scène chargée.

### 3.7 Les valeurs sont gravées, pas héritées

**Règle.** Le fichier écrit **tous** les champs enregistrés (`saved`) des composants de rôle
`authored`, même ceux qui valent le défaut du type. Le défaut d'un type ne sert qu'à **créer**
un composant (`scene.component.add` sans valeur) ; ensuite la valeur est celle du document.

| Ce qui change | Effet sur les documents existants | Ce que voit l'auteur |
|---------------|-----------------------------------|----------------------|
| le défaut d'un champ dans le code | **aucun** : la valeur écrite reste | rien à voir : le sens n'a pas changé (EX-24) |
| un champ ajouté au type | le module monte la version du type et déclare, dans le pas, la valeur que reçoivent les documents anciens (souvent le nouveau défaut, mais écrite) | `scene.describe` : pas en attente ; le diff de l'enregistrement suivant montre le champ ajouté |
| un champ retiré | pas de migration « retirer » (gardé comme inconnu si le pas le demande) | idem |

Pourquoi : Unreal, Godot et USD n'écrivent que ce qui diffère d'un défaut ou d'une valeur de
repli ; un changement de défaut change alors en silence tous les documents où la valeur n'était
pas écrite, et un choix de l'auteur égal au défaut n'est pas gardé (`OBJ-F25`, CL-21). Une valeur
qui doit suivre une source commune passe par une **composition** (§3.9), où ce qui suit la
source et ce que l'auteur a fixé sont explicites.

Le prix : un fichier plus long (chaque champ écrit) `[à mesurer : banc préparatoire
prep-scene-formats, Q-SC7]`. Il est stable, puisque l'écrivain est canonique : écrire tous les
champs n'ajoute aucune ligne de diff aux enregistrements suivants.

### 3.8 Les identités

**L'identité d'un objet est un `StableId` de 128 bits** (`core.md` §3.3), écrite dans son bloc.
Elle ne dépend ni du nom, ni du parent, ni du fichier, ni de la tranche. Deux familles, que l'on
distingue par un bit `[à accorder avec core.md : le bit de poids fort de la part de session vaut 0
pour une graine tirée]` :

| Famille | Forme | Qui la crée | Quand |
|---------|-------|-------------|-------|
| **tirée** | 64 bits de graine de session, 64 bits de rang | la source d'identifiants du **contexte de commande** (`commandes.md` §3.8.3) : celle de la session, ou celle du script en cours de rejeu | à la création d'un objet par commande (`scene.object.create`, copie, détachement d'une instance) ; jamais à la lecture, jamais dans une frame |
| **dérivée** | empreinte de 128 bits (BLAKE3 de `core.md`, `ContentHash`) de la chaîne des identifiants d'instance et de l'identifiant d'origine, bit de poids fort à 1 | la projection et la résolution d'une composition (§3.9) | à chaque projection ; jamais écrite dans un fichier source ; même valeur sur toutes les machines, sans échange |

**Pourquoi la graine est celle de la session, pas celle du document.** Deux personnes qui
partent du même commit et créent chacune des objets dans le même document doivent obtenir des
identifiants différents : une graine et un compteur rangés dans le document leur donneraient les
mêmes. La graine de session est tirée par la façade au démarrage (`core.md` ; 63 bits d'entropie
une fois le bit de famille réservé), ou fixée par `ids.session_seed` ; deux sessions données ont
une chance sur 2⁶³ de tirer la même graine (et une collision serait détectée, ci-dessous). Rien ne
passe par l'horloge.

**État restaurable, rejeu identique.** Le module ne garde aucune source à lui : il prend
celle que le contexte de commande lui donne (`[à accorder avec commandes.md : EditCtx donne
&mut IdSource]`). Un pas d'annulation garde les identifiants qu'il a tirés ; **refaire** les
réutilise au lieu d'en tirer de neufs. Rejouer un script depuis le même document, avec sa graine
et son rang de départ, redonne les mêmes identifiants (`frame.md` §3.11).

**Formes textuelles** (pour le fichier, les commandes et `ObjectRef`, que `commandes.md` attend) :

| Forme | Exemple | Sens |
|-------|---------|------|
| identifiant stable | `9f2c4a1b7e3d5f60-000000000000002a` | 16 chiffres hexadécimaux minuscules, un tiret, 16 chiffres : 33 caractères, triables comme du texte `[à accorder avec core.md : forme textuelle de StableId]` |
| chemin | `/Level/Props/Crate` | depuis la racine du document visé (argument `document`, ou le document actif de la session) ; segments séparés par `/` ; `\/` et `\\` échappent un `/` et un `\` dans un nom |
| poignée de session | `17v3` | `EntityRef` de `ecs.md` ; valable le temps du processus ; périmée, rend `stale_reference` |

Un `ObjectRef` accepte les trois ; un résultat rend toujours l'identifiant **et** le chemin
**et** la poignée de l'entité projetée dans le monde visé, quand elle existe. Un chemin qui
désigne plusieurs objets rend `scene.ambiguous_path` avec la liste de leurs identifiants.

**Noms et chemins.** Le nom est un champ de l'objet. Deux frères peuvent porter le même nom (une
fusion peut en produire, et on ne refuse pas d'ouvrir un document pour cela) ; une création par
commande, elle, reçoit un nom libre parmi ses frères (« Crate 2 ») quand
`scene.names.auto_unique` est vrai. Le chemin est **calculé** à la demande (EX-14), jamais stocké.

**L'ordre des frères** est une clé d'ordre par enfant (`order`), un texte comparé
lexicographiquement sur l'alphabet `0-9A-Za-z` : insérer entre deux frères choisit une clé
entre les leurs, sans renuméroter personne (indexation fractionnaire, §8). Deux insertions
concurrentes au même endroit peuvent recevoir la même clé : l'égalité se départage par
l'identifiant, l'ordre reste total et identique partout.

**Après une fusion par git, une copie, une erreur de manipulation.**

| Situation | Détection | Ce qui est fait | Ce que voit l'auteur |
|-----------|-----------|-----------------|----------------------|
| deux auteurs ont créé des objets en même temps | — | rien : graines différentes, identifiants différents, blocs à des endroits différents | une fusion propre |
| deux auteurs ont changé le même champ du même objet | git | conflit textuel réel, sur une ligne | le marqueur de conflit ; à l'ouverture, `scene.parse_failed` nomme la ligne du marqueur |
| un même identifiant apparaît deux fois dans un document (copie de texte, fusion mal faite) | à l'ouverture | les deux blocs sont gardés ; le premier est projeté ; les deux sont en lecture seule | `scene.object_id_duplicate` avec les deux lignes ; `scene.identity.set {object, occurrence: 2, new: "draw"}` donne une identité neuve à l'un, comme un pas annulable |
| une référence (parent, champ de genre `entity_ref`, lien vers un autre document, cible de surcharge) désigne un objet absent | à l'ouverture et après chaque édition qui retire un objet | la valeur (l'identifiant) est **gardée** telle quelle ; projetée comme une référence pendante (`EntityRef` sentinelle qui rend toujours `Stale`, ou `None` pour une `Option`) ; un objet dont le parent manque est projeté à la racine | `scene.reference_dangling` (objet, type, champ, identifiant visé) ; une restauration ou une fusion qui ramène la cible répare le lien sans rien faire |
| un fichier de scène copié à la main (deux documents de même identité, mêmes objets) | index des documents (§3.10) | les deux s'ouvrent ; aucune projection commune ne mélange leurs entités (ci-dessous) | `scene.document_id_duplicate` avec les deux chemins ; `scene.identity.set {document, scope: "document"}` donne au document et à tous ses objets des identités neuves, références internes remappées |
| copie d'objets dans l'éditeur | — | identités neuves tirées ; les références **internes** à la copie sont remappées vers les copies, les références vers l'extérieur restent | EX-28 |

**Identité dans le monde.** Une entité projetée porte `StableIdentity` (`ecs.md` §3.3) : l'identité
de l'objet pour un objet propre au document, l'identité dérivée pour un objet d'instance. Si un
monde reçoit une identité déjà présente (deux copies d'un document chargées ensemble),
la projection ne remplace rien : elle donne à la seconde entité l'identité dérivée de
(chargement, objet) et le signale (`scene.identity_collision`) `[à accorder avec ecs.md : l'index
rend une erreur au lieu de remplacer]`. L'identité réseau (P9) dérive de `StableIdentity`, donc
la même sur toutes les machines (`ecs.md` §3.13).

### 3.9 Les compositions

**Un seul mécanisme, au lieu de quatre** (`OBJ-F32`). Tout document de scène peut servir de
**composition** ; un objet d'un autre document peut en être une **instance**. Une variante, une
composition imbriquée, un niveau réutilisé, un assemblage d'objets : tout s'exprime avec les
mêmes trois notions.

| Notion | Ce que c'est | Dans le fichier |
|--------|--------------|-----------------|
| **instance** | un objet qui porte `instance_of = { document, path }` ; projeté, il devient une entité (sa propre transformation) dont les objets racines de la composition sont les enfants | clés de l'objet |
| **surcharge** | un écart **posé par l'auteur** sur un objet de la composition, vu depuis l'instance : changer un champ, ajouter ou retirer un composant, ajouter un objet (enfant d'un objet de la composition), retirer un objet (et son sous-arbre), changer un parent | un bloc `[[object.override]]` par écart : `target` (chaîne d'identifiants, §ci-dessous), `component`, `field`, et `value`, `add`, `remove` ou `parent` |
| **variante** | un ensemble nommé de surcharges déclaré **dans la composition** (`[[variant]]`, `name`, puis ses `[[variant.override]]`) ; une instance en choisit une par `variant = "…"` | en tête de la composition |

Ordre d'application, du plus faible au plus fort : la composition, puis la variante choisie, puis
les surcharges de l'instance. Un **document dérivé** d'un autre (une variante de document, au
sens de « même tour, mais en ruine, comme document à part ») est simplement un document dont un
objet racine est une instance de la base : aucune notion de plus.

**Une surcharge est explicite et gardée, même égale à la source.** Mettre une valeur égale à la
source n'efface pas la surcharge : l'auteur a **fixé** la valeur, et elle ne suivra plus la
source. Retirer une surcharge se fait par commande (`scene.override.remove`), qui la rend à la
source. Unreal écarte une surcharge égale à son parent et ne sait pas « fixer » une valeur
(`OBJ-F33`, B.5.g de la spec) ; USD distingue les opinions, mais sans liste d'orphelines.

**L'identité d'un objet dans une instance.** Un objet de la composition a son identité
d'**origine** (celle de son bloc dans le document source). Vu depuis l'instance `I`, il a
l'identité **dérivée** `derive(I, origine)` ; dans une instance imbriquée `I → J`, `derive(I, J,
origine)`. La cible d'une surcharge s'écrit par la chaîne des **identifiants d'origine** depuis
l'instance qui porte la surcharge : `"<J>/<origine>"` pour un objet d'une instance imbriquée.
Conséquences :

- une surcharge et une référence vers un objet d'instance survivent au renommage et au
  déplacement de l'objet dans la source (ses identifiants ne changent pas) ;
- dupliquer l'instance donne une identité neuve à la copie, donc des identités dérivées neuves
  pour son contenu ; ses surcharges, écrites en identifiants d'origine, restent valables ;
- on surcharge **à toute profondeur** depuis l'instance extérieure (Unreal : un niveau
  d'imbrication à la fois, `OBJ-F33`).

**Quand la source change.**

| Changement dans la source | Ce que deviennent les instances |
|---------------------------|---------------------------------|
| un objet ajouté | il apparaît dans chaque instance, à sa place |
| un objet **retiré** | il disparaît des instances ; les surcharges qui le visaient deviennent **orphelines** : **gardées** dans le document de l'instance, non appliquées, listées (`scene.override.list {orphaned: true}`, `scene.instance.get`), annoncées (`scene.overrides_orphaned`). Elles se réappliquent si l'objet revient (annulation dans la source, fusion). Les retirer est une commande (`scene.override.remove {orphaned: true}`), annulable |
| un objet renommé, déplacé, réordonné | rien ne casse : les surcharges visent des identifiants |
| un type renommé | l'alias le résout (§3.5) |
| un type monté de version | la valeur d'une surcharge porte la version du type (`component = "render.mesh_ref@4"`) ; les mêmes pas de migration la montent ; un champ qui n'existe plus rend la surcharge orpheline (gardée, listée) |
| une valeur que l'instance a fixée change dans la source | l'instance garde sa valeur (c'est le sens de « fixée ») |
| le document source disparaît ou ne s'ouvre pas | l'instance est projetée vide (une entité seule, à sa place) ; ses surcharges sont gardées ; `scene.document_not_found` ou l'erreur d'ouverture de la source |

Unreal élague en silence les surcharges d'un objet retiré de la source, et retire avec une seule
ligne de journal celles d'un composant hérité supprimé (CL-25, CL-28) ; rien de cela n'existe ici.

**Détacher** une instance (`scene.instance.set {detach: true}`) remplace l'instance par une copie
de ses objets, surcharges appliquées, avec des identités tirées neuves : c'est un pas annulable,
et la seule façon de couper le lien (Q-18).

**Cycles.** Une composition qui s'instancierait elle-même, directement ou par une chaîne, est
refusée : à l'ouverture (parcours en profondeur du graphe des documents, O(liens)), et par la
commande qui la créerait (`scene.composition_cycle`, avec la chaîne). La profondeur d'imbrication
est bornée par `scene.composition.max_depth`.

**Ce que cela coûte, et quand.**

| Moment | Coût |
|--------|------|
| à l'édition | chaque document source est ouvert **une fois** et partagé par toutes ses instances : mémoire O(source), pas O(instances × source) (EX-27 ; contraire de `OBJ-F34`) ; la résolution d'une instance coûte O(objets de la source + surcharges) ; changer la source reprojette les instances ouvertes, O(instances × objets touchés) |
| à la projection | chaque objet d'instance devient une vraie entité (le monde n'a pas d'entités virtuelles) ; les identités dérivées coûtent une empreinte par objet `[à mesurer : bench/scene-document, B3]` |
| à la cuisson (P4) | une fois : la forme résolue est aplatie (§3.17) ; le format cuit peut garder « composition cuite + surcharges » pour les compositions très instanciées, choix de P4 |
| au chargement en jeu (source, P1 à P3) | la résolution se fait au décodage, en tâches de service |

### 3.10 Plusieurs documents

**Une session tient plusieurs documents ouverts**, chacun avec son identité (`DocumentKey` : le
`StableId` de son en-tête), sa poignée de session (`DocumentId`), son chemin, sa révision, son
historique. Les sources de compositions ouvertes pour une instance sont des documents comme les
autres (ouverts en lecture, sans projection propre, comptés).

**Trouver un document par son identité.** Un lien (`instance_of`, `[[include]]`, champ de lien vers
un objet d'un autre document) porte l'identité du document **et** un chemin, qui n'est qu'une
indication. La résolution passe par l'**index des documents** du projet (identité → chemin),
bâti par une tâche de service qui lit l'en-tête de chaque fichier `*.scene.toml` sous les dossiers
de `scene.index.roots`, sans lire les objets. Si l'index ne connaît pas l'identité, l'indication
est essayée, et l'en-tête du fichier doit porter la bonne identité. Renommer ou déplacer un
fichier ne casse donc aucun lien (EX-29) et ne laisse aucun objet de redirection (contraire de
`OBJ-F29`, `AST-F6`) ; les indications périmées sont rafraîchies au prochain enregistrement du
document qui les porte. En P4, le registre d'assets remplace cet index derrière la même interface
(`DocumentResolver`) `[à accorder avec assets.md]`.

**Trois sortes de liens.**

| Lien | Sens | Projection |
|------|------|------------|
| `[[include]]` | le document en **inclut** un autre : ses objets font partie du même monde, sans transformation ni surcharge ; chacun garde son fichier, son historique, ses auteurs | les objets des deux documents dans le même monde ; les réglages de scène sont ceux du document racine seul (§3.16) |
| `instance_of` | composition (§3.9) | expansion avec identités dérivées |
| champ de lien vers un objet d'un autre document | une donnée de jeu (une porte qui mène au point d'arrivée d'une autre scène) : `ObjectLink { document, object }`, valeur de 32 octets `[à accorder avec ecs.md : type du socle]` | résolu quand le document visé est chargé (`world.find_stable`) ; sinon état « non chargé » explicite (EX-9 de `core-modele-objet`) |

**Les grands mondes** (`monde.md`, P6) : ce design ne conçoit pas les cellules ; il leur prépare
quatre choses.

1. **Lecture sélective** : le lecteur ne décode que les types demandés et saute les autres blocs
   sans les décoder ; lire les placements et la partition d'un million d'objets coûte la lecture
   de ces seuls blocs (le « descripteur léger » de `monde` EX-2).
2. **Tranches par identifiant** (§3.4) : des fichiers stables quand les objets bougent, lisibles
   un par un.
3. **Inclusions** : plusieurs auteurs sur plusieurs parties d'un même monde, chacun dans son
   document.
4. **Document partiel** : le modèle du document sait qu'une tranche n'est pas chargée ; éditer un
   objet d'une tranche absente la charge d'abord. Le calendrier (quelles tranches, quand) est à
   P6, avec la question « éditer un monde plus grand que ce qui est chargé » de `docs/plan/ETAT.md`.

La disposition des sources (tranches par identifiant) et celle du monde cuit (cellules par
position) sont **indépendantes** : un objet qui bouge change de cellule à la cuisson, jamais de
fichier source.

### 3.11 La projection

**Une cible de projection** est un monde de l'ECS (une piste de `frame.md`) et une **carte**
objet → entité (un `EntityRef` par objet, 8 octets). Un document peut avoir plusieurs cibles :
le monde d'édition de l'éditeur, un aperçu, une partie en cours dans l'éditeur, des vignettes.
Chacune a sa carte ; aucune ne connaît les autres.

**La projection initiale** (ouverture, ajout d'une cible) :

1. résoudre les compositions et les inclusions (§3.9, §3.10) en une suite d'enregistrements à
   plat : identité, parent, rang d'ordre, nom, valeurs des composants connus et valides ;
2. réserver d'un coup les `EntityRef` de tous les objets (`ecs.md` §3.3 : un handle réservé est
   utilisable tout de suite), ce qui permet de remplir les champs `entity_ref` et `ChildOf` vers
   n'importe quel objet, avant ou après lui ;
3. ranger les enregistrements par archétype, en **groupes** : un objet et son sous-arbre, ou un
   ensemble déclaré, jamais coupés ; parents avant enfants (profondeur croissante) ;
4. remplir les colonnes des `SpawnBatch` depuis les colonnes typées du document (une copie par
   colonne, pas par valeur) ;
5. appliquer au **point de service** de la piste (`frame.md` §3.8), sous le budget
   `ecs.apply.batch_budget_us`, groupe par groupe (§3.12).

Chaque entité reçoit : les composants `authored` connus de l'objet ; `StableIdentity` ; `Name`
si l'objet a un nom ; `ChildOf` si l'objet a un parent ; son `Placement` (le monde calcule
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

Une projection petite (≤ `scene.edit.inline_projection_max_changes`) se fait **dans la même
frontière** que la commande, par le monde que porte `EditCtx` ; une plus grosse part au point de
service, sous budget. Le document, lui, est à jour dès la frontière : une lecture `scene.*` voit
toujours la dernière révision. L'événement `scene.projected {document, world, revision}` dit
quand le monde la reflète.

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
| 1. `scene.open` accepté à la frontière ; un travail de fond démarre (`commandes.md` §3.7.1) | frontière | une file de travail | — |
| 2. lire le fichier (ou les tranches) | tâche de service **déclarée bloquante** (`ordonnanceur.md` §3.10, plafond `tasks.service.max_blocking`) ; P4 la remplace par des lectures asynchrones | taille du fichier | aucune lecture sur une bande de frame |
| 3. découper en blocs | tâche de service | une recherche de motif sur le texte | — |
| 4. décoder les blocs par tranches de `scene.load.chunk_bytes`, migrer, valider | **tâches de service en parallèle**, chacune avec son tampon possédé | O(octets) `[à mesurer : banc préparatoire prep-scene-formats, Q-SC1, Q-SC2]` | aucun verrou partagé : chaque tâche rend ses résultats par sa file de fin |
| 5. ouvrir les compositions et les inclusions (récursivement, une fois chacune), détecter les cycles, résoudre | tâches de service | O(liens + objets des sources) | — |
| 6. bâtir le document (édition) ; préparer les lots de création, groupes et réservations | tâches de service | une copie des valeurs | — |
| 7. appliquer au monde | **point de service** de la piste, sous budget de durée, un groupe entier ou rien | O(entités du groupe) par tranche | jamais plus d'un groupe au-delà du budget |
| 8. fin | frontière suivante | — | `scene.loaded` (ou `scene.opened`), résultat du travail |

**Rien ne bloque une frame** (D13, T-LAT-6) : les étapes 2 à 6 tournent hors de la frame ; la frame
ne voit que les tranches de l'étape 7, bornées en **durée**, contrôlées entre deux groupes (un
groupe est petit : un objet et son sous-arbre). Unreal borne la mise en place par un nombre
d'objets entre deux contrôles d'échéance : un objet lourd dépasse (CL-34).

**Ce qu'on voit pendant le chargement** (`scene.load.reveal`) :

| Mode | Effet | Pour |
|------|-------|------|
| `progressive` (défaut) | les groupes apparaissent dans le monde au fil des points de service, parents d'abord ; chaque groupe est entier ; la ressource d'état de la scène dit « en chargement » jusqu'à la fin | un monde ouvert, un chargement pendant le jeu |
| `at_once` | tout est décodé et préparé hors de la frame, puis appliqué en **une** fois, au-delà du budget (une frame longue, mesurée et annoncée) | un écran de chargement, où une frame longue ne se voit pas |

**Annuler** (`job.cancel` sur le travail du chargement) : les tâches s'arrêtent au bloc suivant ;
ce qui est déjà appliqué est retiré du monde, par tranches sous budget ; le monde revient à son
état d'avant. Le résultat le dit (`stopped`, entités retirées). Un document ouvert en édition et
annulé n'est pas ouvert.

**Les erreurs** : en **édition**, un document abîmé s'ouvre toujours (c'est pour le réparer) :
chaque bloc fautif est gardé tel quel et listé ; en **jeu**, `scene.load.on_error` décide : `fail`
(défaut : rien n'est appliqué, et la décision se prend avant l'étape 7, parce que l'application
ne commence qu'après le décodage complet) ou `continue` (ce qui se lit est chargé, le reste
signalé). Au plus `scene.load.max_reported_errors` erreurs détaillées, puis un compte.

**Un million d'entités.** Ordre de grandeur, à confirmer : un fichier de quelques centaines de
mégaoctets `[à mesurer : banc préparatoire prep-scene-formats, Q-SC7]` ; décodage proportionnel
aux octets, réparti sur les workers de service ; application par l'ECS en parallèle par magasin
(`ecs.md` §3.8). Seuils proposés en §12 (B1, B2). La mémoire de pointe d'une ouverture en jeu est
d'environ deux fois les valeurs (les lots, puis le monde) le temps de l'application ; le texte du
fichier est rendu dès le décodage de sa tranche.

**Rien ne suppose le nombre de cœurs** (DEC-105). Le travail est découpé en **octets**, pas en
nombre de workers : un fichier donne `taille / chunk_bytes` tâches, que la famille de service
prend à mesure, quel que soit son nombre de workers et même s'il change pendant le chargement.

| Machine | Ce que donne la règle |
|---------|-----------------------|
| un cœur, un worker de service | les tâches passent l'une après l'autre ; le chargement dure plus, la frame n'est bloquée par aucun verrou ni aucune attente (elle partage le cœur avec le service, comme le système le décide) |
| deux à quatre cœurs | parallélisme limité par les workers de service |
| la machine de référence (exemple, pas un défaut) | les workers de service de `ordonnanceur.md` ; les cœurs performance restent à la frame |
| 32 à 64 cœurs et plus | autant de tâches que de tranches (un fichier de 256 Mio en tranches de 1 Mio : 256 tâches) ; l'étape séquentielle restante est le plan d'application de l'ECS, O(objets), que `ecs.md` découpe par archétype s'il devient le goulot (son §13) |

**Décharger** (`scene.close` en mode jeu, ou retrait d'une cible) : le module connaît les
entités de la scène (sa carte ou la liste rendue par le chargement) ; il les détruit par
tranches au point de service. Aucune collecte globale, aucun parcours du monde (contraire de
`OBJ-F37`, CL-33).

### 3.13 L'enregistrement

| Étape | Où | Ce qui se passe |
|-------|----|-----------------|
| 1. `scene.save` | frontière | rien à faire si la révision est celle du dernier enregistrement : `unchanged`, aucun fichier touché. Sinon : les **tranches sales** (celles qui contiennent un objet modifié, ou l'en-tête) sont listées |
| 2. instantané | frontière, sous `scene.save.snapshot_budget_us`, en une ou plusieurs frontières | chaque page d'objets d'une tranche sale est **copiée** (enregistrements et valeurs, en binaire, par colonnes) dans un tampon possédé, remis à une tâche de service. Une édition qui touche une page pas encore copiée la copie d'abord : l'instantané est l'état au moment de `scene.save`, sans verrou et sans arrêter l'édition |
| 3. sérialiser | tâches de service, une par tranche | écrivain canonique ; texte en mémoire |
| 4. écrire | tâche de service bloquante | pour chaque tranche : fichier temporaire à côté, rendu durable selon `scene.save.sync`, puis renommé sur l'ancien. Un arrêt brutal laisse l'ancien fichier ou le nouveau, jamais un mélange `[à mesurer : banc préparatoire prep-scene-formats, Q-SC6, règle 6]` |
| 5. fin | frontière | révision enregistrée, document propre si aucune édition n'a eu lieu entre-temps ; `scene.saved {document, revision, files, bytes}` |

**Un fichier changé par quelqu'un d'autre.** À l'ouverture, le module garde l'empreinte
(`ContentHash`) de chaque fichier lu ; avant d'écrire, il la compare à celle du fichier sur le
disque. Si le fichier a changé (un `git pull`, un autre outil), l'enregistrement est refusé
(`conflict`, « le fichier a changé depuis l'ouverture », avec la commande qui recharge) ; l'option
`overwrite` passe outre, explicitement.

**Enregistrer sous** (`scene.save_as {path, as_copy}`) : sans `as_copy`, le document change de
chemin et garde son identité (un déplacement) ; avec `as_copy`, il reçoit une identité de
document neuve et ses objets des identités neuves, références internes remappées (une copie).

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

**Regrouper un glisser.** Un geste (`gesture.open` … `gesture.close`) fait un seul pas de tous ses
appels sur un même document. Dans ce pas, deux écritures successives du même champ ne gardent que
la première ancienne valeur et la dernière nouvelle (remplacement en place, sans croissance) : un
glisser de dix secondes à 120 images par seconde reste un pas de quelques dizaines d'octets.

**Annuler un pas précis.** `history.undo {document}` défait le dernier pas ; `history.undo
{document, step}` défait **un pas donné**, même s'il n'est pas le dernier, si aucun pas plus récent
n'a touché les mêmes clés ; sinon `history.step_conflict` liste les pas en cause, et `cascade:
true` les défait aussi, du plus récent au plus ancien. Un agent annule ainsi **son** pas (il a son
numéro dans l'enveloppe de résultat, `undo: {document, step}`) sans défaire ce qu'une personne a
fait entre-temps, et sans que la commande ait à savoir qui l'appelle (`commandes.md` §3.5.1 : le
contexte ne porte ni la surface ni le client). `history.redo` refait le dernier pas défait ; une
nouvelle édition vide la pile de ce qui peut être refait.

**Bornes, annoncées.** L'historique d'un document est borné en nombre de pas
(`history.max_steps`) et en octets (`history.max_bytes`). Au-delà, les pas les plus anciens sont
retirés ; la réponse de la commande qui l'a causé porte l'avertissement, et `history.trimmed`
part (EX-30 ; contraire de CL-32, où la perte est silencieuse). Un pas plus gros que la borne à lui
seul (retirer un million d'objets) est gardé seul, les autres partent, et c'est dit.

**Propre ou modifié.** Le document est propre quand le pas courant est celui de l'enregistrement
(par identité du pas, pas par compteur) : défaire jusqu'à l'état enregistré rend le document
propre.

**Ce qui n'est pas annulable, et pourquoi.**

| Action | Classe | Pourquoi |
|--------|--------|----------|
| `scene.save`, `scene.save_as`, `scene.migrate`, `scene.layout.set` appliqué au disque | `persist` | elles écrivent hors du processus ; l'ancien fichier se retrouve par le contrôle de version (`commandes.md` §3.4) |
| `scene.changes.clear` (oublier les changements non enregistrés), `history.clear` | `destroy` | perte voulue de ce qui n'est écrit nulle part |
| `scene.open`, `scene.close`, `scene.create`, `scene.projection.*` | `control` | état de session : aucun document ne change |
| les lectures | `observe` | — |

Tout le reste (créer, retirer, changer, surcharger, instancier, inclure, réglages de scène,
identités) est `edit` : un pas par appel.

**Où vit l'historique.** Les règles ci-dessus ne sont pas propres aux scènes : les matières (P3),
les interfaces (P3b) et les autres documents à venir auront chacun leur historique (étude de
Trillion3D, §4.2). Ce design propose donc que **la pile par document soit générique** (des pas
`UndoEntry` en objets de trait, une pile par `DocumentId`, les commandes `history.*`), et qu'elle
vive dans le socle, avec `StepSink`, dans `t3dd_command` (domaine `history`, déjà rangé dans le
socle par `commandes.md` §9.3) ; `t3dd_scene` en fournit les pas de scène
`[à accorder avec commandes.md]`. À défaut, elle vit dans `t3dd_scene`, qui possède alors le
domaine `history` (§3.2).

**Rejeu identique.** Les pas sont déterministes : même document de départ, mêmes commandes, mêmes
identifiants tirés, mêmes numéros de pas, mêmes octets enregistrés (test
`replay_gives_same_file`).

### 3.15 Plusieurs clients à la fois

Une personne dans l'éditeur, un ou plusieurs agents par MCP : toutes les commandes passent par la
même porte et sont appliquées dans **un ordre total**, à la frontière (`commandes.md` §5). Chaque
commande voit l'état laissé par la précédente : il n'y a jamais de lecture d'un état à moitié
écrit.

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

**Une personne au milieu d'un geste.** Une commande d'un autre appelant qui touche des objets
qu'un geste ouvert est en train de modifier attend la fin du geste, au plus
`scene.edit.gesture_wait_ms` (elle rend `pending` si l'appelant n'attend pas) ; au-delà, elle rend
`conflict` (« une modification en cours touche ces objets »). Une commande qui touche d'autres
objets passe tout de suite : son pas se range avant celui du geste, et les deux se défont
indépendamment (clés disjointes). La règle porte sur les objets, pas sur qui appelle.

**Ce que l'appelant reçoit**, en plus de l'enveloppe de `commandes.md` : la révision après la
commande, le numéro du pas, les identifiants créés, et les avertissements (historique coupé,
références devenues pendantes, surcharges devenues orphelines).

### 3.16 Les réglages de scène

La source « scène » de `reglages.md` (rang 4) est la table `[settings]` du **document racine**
d'une piste (celui qu'on a ouvert ou chargé, pas ceux qu'il inclut ou instancie) :
`[settings.values]` (valeurs directes) et `[settings.select]` (choix de profils), mêmes clés et même
sens que les sections `[values]` et `[select]` du format `t3dd.settings.v1`.

| Règle | |
|-------|---|
| un document inclus ou instancié qui porte des réglages | ses réglages ne sont pas appliqués ; `scene.settings_ignored` le dit une fois (REG-14 : rien sans effet en silence) ; ils redeviennent actifs s'il est ouvert comme racine |
| au chargement | la table est validée par le registre de réglages (bornes, types, écrivain `author`) ; une valeur refusée est gardée telle quelle et signalée avec son fichier et sa ligne |
| un réglage d'un module absent | gardé tel quel, signalé (`scene.setting_unknown`, avec le module) (`reglages.md`, attendu 3 ; EX-18 de `pilotage`) |
| prise d'effet | la table validée est échangée à la frontière (`reglages.md` §3.4) |
| commandes | `scene.setting.set`, `scene.setting.clear`, `scene.setting.list` : classe `edit`, un pas par appel |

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

## 4. API publique

Esquisses. Aucune API publique générique : les valeurs passent par `&dyn Reflect` et par les
colonnes effacées de `ecs.md` ; les éditions sont une énumération de données.

```rust
// ---- t3dd_scene: the "scene" module ----
pub static SCENE_MODULE: ModuleDescriptor;          // core.md §3.6: name "scene", hosts editor, tool, game

t3dd_base::define_handle! { pub struct DocumentId; }   // session handle of an open document
pub struct DocumentKey(pub StableId);                    // persistent identity, written in the header
t3dd_base::define_handle! { pub struct ObjectSlot; }    // document-local row of an object
pub struct Revision(pub u64);
pub struct StepNumber(pub u64);

pub enum OpenMode { Edit, Play }
pub enum DocumentSource { Path(ProjectPath), Key(DocumentKey) }
pub enum ProjectionTarget { NewTrack { name: NameId }, Track(TrackId), None }
pub struct OpenRequest { pub source: DocumentSource, pub mode: OpenMode, pub target: ProjectionTarget,
                         pub read_only: bool, pub types: Option<TypeFilter> }   // types: selective decode (§3.10)

/// All open documents, loaded scenes, the document index and running jobs of one host.
pub struct SceneSession { /* documents, projections, index, jobs, settings */ }
impl SceneSession {
    pub fn open(&mut self, request: OpenRequest, jobs: &dyn BackgroundRunner) -> Result<LoadTicket, SceneError>;
    /// Called at the track's service point (frame.md §3.8): apply queued projection work.
    pub fn apply_pending(&mut self, track: TrackId, world: &mut World, budget: NanoDuration) -> ApplyProgress;
    pub fn plan(&self, document: DocumentId, edit: &Edit) -> Result<ChangeSet, SceneError>;      // pure: dry run
    pub fn apply(&mut self, document: DocumentId, edit: &Edit, ctx: &mut EditCtx<'_>)
        -> Result<EditOutcome, SceneError>;                                                      // one step, projects
    pub fn save(&mut self, document: DocumentId, options: SaveOptions, ctx: &mut PersistCtx<'_>)
        -> Result<SaveTicket, SceneError>;
    pub fn resolve_ref(&self, reference: &ObjectRef, document: Option<DocumentId>) -> Result<ResolvedObject, SceneError>;
    pub fn resolved_form(&self, document: DocumentId, out: &mut dyn ResolvedSink) -> Result<ResolveReport, SceneError>; // §3.17
    pub fn close(&mut self, document: DocumentId) -> Result<(), SceneError>;
}

pub enum Edit {
    CreateObjects { parent: Option<ObjectRef>, after: Option<ObjectRef>, objects: EditValues, copy_of: Option<ObjectRefs> },
    DestroyObjects { objects: ObjectRefs },
    SetObject { object: ObjectRef, name: Option<Text>, parent: Option<Option<ObjectRef>>, after: Option<ObjectRef> },
    AddComponent { object: ObjectRef, type_name: TypeName, value: Option<EditValue> },
    RemoveComponent { object: ObjectRef, type_name: TypeName },
    SetField { object: ObjectRef, type_name: TypeName, field: FieldPath, value: EditValue },
    CreateInstance { parent: Option<ObjectRef>, source: DocumentSource, variant: Option<NameId> },
    SetInstance { object: ObjectRef, variant: Option<Option<NameId>>, detach: bool },
    SetOverride { instance: ObjectRef, target: OverrideTarget, change: OverrideChange },
    RemoveOverride { instance: ObjectRef, selector: OverrideSelector },
    SetInclude { document: DocumentSource, present: bool },
    SetSetting { name: SettingName, value: Option<EditValue> },
    SetIdentity { scope: IdentityScope },
    ImportFromWorld { world: TrackId, objects: ObjectRefs, types: TypeFilter },
}
pub struct ChangeSet { /* ordered changes with their keys (object, type, field); counts per kind */ }

/// Where decoded records go: the document (edit mode) or the ECS spawn batches (play mode).
pub trait RecordSink {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError>;
    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError>;
    fn kept_block(&mut self, block: &KeptBlock<'_>);         // unknown, too new, invalid: verbatim text and reason
    fn end_object(&mut self);
}

/// Migration steps, declared by the module that owns the type (static data).
pub struct MigrationStep { pub type_name: &'static str, pub from: u32, pub to: u32, pub summary: &'static str,
                           pub action: StepAction, pub fixture: (&'static str, &'static str) }
pub enum StepAction { Ops(&'static [ValueOp]), Run(fn(&mut BlockValue) -> Result<(), MigrationError>),
                      Object(fn(&mut ObjectValue) -> Result<(), MigrationError>) }
pub enum ValueOp { RenameField { from: &'static str, to: &'static str }, RemoveField { name: &'static str, keep: bool },
                   AddField { name: &'static str, value: &'static str }, ScaleNumber { field: &'static str, factor: f64 },
                   RenameVariant { field: &'static str, from: &'static str, to: &'static str } }

// ---- forms given to commandes.md (to be agreed: they may live in t3dd_command, §3.14) ----
/// One undo step of one document kind. Object-safe: the history store is generic.
pub trait UndoEntry: Send {
    fn label(&self) -> CommandName;
    fn bytes(&self) -> usize;
    fn keys(&self) -> &[ChangeKey];                                  // for selective undo conflicts
    fn revert(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<(), CommandError>;
    fn reapply(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<(), CommandError>;
    fn absorb(&mut self, next: &dyn UndoEntry) -> bool;              // gesture coalescing, in place
}
pub struct ChangeKey { pub object: StableId, pub component: u32, pub field: u32 }   // stable-name and path hashes
pub enum ObjectRef { Stable(StableId), Path { document: Option<DocumentKey>, path: Text }, Handle(EntityRef) }
impl ObjectRef { pub fn parse(text: &str) -> Result<Self, SceneError>; pub fn write_text(&self, out: &mut String); }

pub enum SceneError { FormatTooNew, ParseFailed(SourceSpot), TypeVersionTooNew(SourceSpot), MigrationMissing(SourceSpot),
                      CompositionCycle, DocumentNotFound, ObjectIdDuplicate, DocumentIdDuplicate, AmbiguousPath,
                      ReadOnly, UnsavedChanges, FileChangedOnDisk, Conflict(ConflictReport), DepthExceeded,
                      Reflect(ReflectError), Ecs(EcsError) }
pub struct SourceSpot { pub file: ProjectPath, pub line: u32, pub column: u32, pub object: Option<StableId> }
```

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| commande `scene.*` de lecture | frontière de commandes (`commandes.md` §5), en parallèle des autres lectures | début du pas | `&SceneSession` |
| commande `scene.*` d'édition : plan, application au document, pas, petite projection | frontière, l'une après l'autre | début du pas | `&mut SceneSession` et le monde de `EditCtx` |
| essai à blanc | frontière | — | `&SceneSession` (le plan est pur) |
| lecture d'un fichier, écriture d'un fichier | tâche de service déclarée bloquante | après `scene.open`, pendant `scene.save` | tampons possédés ; fin rendue par la file de fin du travail |
| découpage, décodage, migration, validation, résolution, préparation des lots, sérialisation | tâches de service, en parallèle | pendant un chargement ou un enregistrement | chaque tâche possède ses entrées et ses sorties (`'static`, `ordonnanceur.md` §3.9) ; aucun verrou |
| application d'une projection volumineuse, retrait d'une scène | point de service de la piste (`frame.md` §3.8) | entre deux pas, sous budget | `&mut World` tenu par le conducteur `[à accorder avec frame.md : un crochet de service pour la scène]` |
| instantané pour l'enregistrement | frontière, sous budget | après `scene.save` | `&SceneSession` ; copie avant écriture des pages non copiées |
| index des documents | tâche de service | au démarrage du module, puis sur commande | résultat échangé à la frontière |
| module allumé sans commande | **rien** | — | — |

**Place dans le pipelining (D3).** Le module n'a **aucun système** dans le graphe de simulation :
il n'ajoute rien à l'étage N+1, rien à la préparation du rendu N, rien au GPU N-1. Son travail
au fil des frames se réduit aux tranches d'application au point de service, bornées en durée, et
aux commandes de la frontière.

## 6. Mémoire

**Le document (mode édition).**

| Partie | Disposition | Taille |
|--------|-------------|--------|
| enregistrements d'objets | un tableau dense d'`ObjectRecord` indexé par `ObjectSlot` (handle générationnel du document) : identité (16), parent (4), nom (`NameId`, 4), clé d'ordre (8 en ligne, plus longue dans une arène), révision (8), tranche et drapeaux (4), liste des composants (4 couples type-ligne en ligne, au-delà dans une arène) | ≈ 80 octets `[à mesurer : bench/scene-document, B4]` |
| index identité → objet | `FastMap<StableId, ObjectSlot>` (`core.md`) | ≈ 32 octets par objet |
| valeurs des composants | **une colonne typée par type de composant** (`Vec<T>` derrière une colonne effacée fournie par l'ECS, `[à accorder avec ecs.md]`), avec l'objet propriétaire de chaque ligne | la taille du type, plus 4 octets |
| blocs gardés (inconnus, trop récents, invalides), commentaires | le texte d'origine dans une arène par document, des plages par objet | rare ; proportionnel à ce qui est gardé |
| surcharges | par instance, triées par cible ; valeurs encodées dans une arène | proportionnel aux surcharges |
| historique | arène d'octets par document, bornée par `history.max_bytes` | borné |
| carte de projection | un `EntityRef` par objet et par cible | 8 octets par objet et par cible |

Aucun `Rc` ni `Arc` : les objets se désignent par `ObjectSlot` et `StableId`, les entités par
`EntityRef` ; le document appartient à la session du module, qui le prête à la frontière et au
point de service. Les tâches de service reçoivent des **copies possédées** (instantanés, tampons
de décodage), jamais une référence au document.

**Le chargement** : le texte d'une tranche est rendu dès qu'elle est décodée ; les tampons de
décodage d'une tâche sont repris d'un chargement à l'autre (capacité gardée) ; les lots de
création sont la seule copie des valeurs en mode jeu. Pointe : de l'ordre de deux fois les valeurs
de la scène le temps de l'application `[à mesurer : bench/scene-document, B2 ; banc préparatoire
prep-scene-formats, Q-SC3 pour la part du lecteur]`.

**Budget d'allocation.**

| Chemin | Allocations |
|--------|-------------|
| frame sans commande `scene.*`, documents ouverts ou non | **0** (aucun système, aucune lecture) ; test `idle_scene_allocates_nothing` sous l'allocateur de comptage de `core.md` |
| une édition à la frontière | 0 en régime établi pour un champ changé (arène de l'historique réservée par blocs, tables du document à capacité gardée) ; une création d'objets fait grandir les tables par doublement, compté et visible (`scene.status`) |
| tranche d'application au point de service | celles de l'ECS (`SpawnBatch` : 0 tant qu'un bloc a de la place, `ecs.md` §3.11) |
| tâches de service | permises (hors frame), réutilisées d'un travail à l'autre |

**Quand rien ne change** : rien. Pas de sondage du disque, pas de comparaison périodique entre
document et monde, pas de minuterie ; l'index des documents ne se relit que sur commande en P1
(la surveillance des fichiers est à P4, `assets-registre-et-cook`, limites).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Le document est un ensemble de tableaux indexés par handles générationnels (`ObjectSlot`) et par identités (`StableId`), sans `Rc`, `Arc` ni pointeur ; aucune collecte : un objet retiré l'est par la commande qui le retire, ses entités par la projection ; décharger une scène ne parcourt pas le monde | relecture du code (aucun `Rc`, `Arc`) ; test `unload_touches_only_its_entities` (compte des entités visitées) |
| D2 | oui | Lecture, décodage, migration, résolution et sérialisation en tâches de service parallèles, découpées en octets ; aucun thread à soi ; aucun verrou partagé | test `load_same_document_1_and_n_workers` (même document, même empreinte du monde) ; `bench/scene-document` B1 à 1, 2, 4, 8 workers |
| D3 | oui | Aucun système de scène dans le graphe de simulation ; seules des tranches bornées au point de service, entre deux pas ; aucune attente entre étages | `bench/scene-document` B2 (part de la frame) ; C-5 (`frame.md`) |
| D4 | oui | Aucune allocation quand aucune commande ne touche une scène ; éditions sans allocation en régime établi ; colonnes typées, pas d'allocation par valeur ni par objet | tests `idle_scene_allocates_nothing`, `field_edit_allocates_nothing` (allocateur de comptage de `core.md`) |
| D5 | oui | Lecture et écriture conduites par la réflexion statique de `ecs.md` : **aucune ligne de code par composant** ; migrations déclarées en données | test `new_component_round_trips_without_scene_code` (un type de test dérivé, jamais nommé dans `t3dd_scene`, s'écrit et se relit) |
| D6 | non | sans objet : aucun shader, aucun pipeline | — |
| D7 | non | sans objet : aucun rendu | — |
| D8 | non | sans objet : aucune ressource GPU | — |
| D9 | oui | Migrations, surcharges et variantes sont des données ou des fonctions Rust compilées ; aucun langage interprété ; un lot de commandes n'est pas un langage (`commandes.md` §3.7.2) | relecture ; aucun interpréteur dans les dépendances |
| D10 | oui | Itération rapide : une scène s'ouvre sans être réécrite ; un enregistrement ne réécrit que les tranches modifiées ; renommer un type ne demande pas de réécrire les documents (alias) ; une édition se projette en O(changement) | `bench/scene-document` B5, B7 ; test `rename_type_reads_old_documents` |
| D11 | non | relève de P8 (mode Play en processus enfant) ; ce design le prépare : le document est séparé de tout monde qui simule, et une partie tourne sur son propre monde (§3.11) | test `simulation_changes_not_saved` |
| D12 | oui | Positions `f64` écrites sans perte ; identités stables d'où dérive l'identité réseau, les mêmes sur toutes les machines ; tranches par identifiant et lecture sélective pour le monde partitionné | test d'aller-retour à 2⁴² unités de l'origine ; test `derived_ids_same_on_all_machines` (valeurs figées dans le test) |
| D13 | oui | Chargement en tâches de service, lu en flux sans arbre, application par tranches ; le format cuit sans désérialisation vient en P4 depuis la forme résolue (§3.17) | `bench/scene-document` B1, B2 ; banc préparatoire `prep-scene-formats` Q-SC1 à Q-SC3 |
| D14 | oui | Une crate, sans macro procédurale, sans script de build, une dépendance directe (`toml_parser`, déjà dans la chaîne de `toml` que lie `t3dd_settings`) ; aucune API publique générique | C-1 ; `cargo xtask crate-graph` |
| D15 | oui | Tranches d'application bornées en **durée**, un groupe entier ou rien ; le mode `at_once` ne fait sa frame longue que quand on le demande ; aucune collecte globale au retrait | `bench/scene-document` B2 : p99 de la tranche ≤ budget + un groupe |
| D16 | oui | Module sans commande : aucun travail ; une édition ne projette que ce qu'elle change ; un enregistrement sans changement n'écrit rien ; rien n'est sondé | tests `idle_scene_costs_nothing` (compteurs du module à zéro sur 10⁴ frames), `save_unchanged_writes_nothing` ; `bench/scene-document` B8 |

Défauts locaux relevés par les specs (ceux du modèle objet en mémoire, `OBJ-F1` à `OBJ-F24`, sont
à `ecs.md`) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `OBJ-F25` une propriété non écrite suit le défaut courant | valeurs gravées (§3.7) ; une valeur qui doit suivre une source passe par une composition, où « fixé » est explicite | test `default_change_does_not_change_documents` |
| `OBJ-F26` migration écrite à la main dans chaque classe, sans test de vieux document | pas déclarés hors de la lecture du type, sur la valeur du bloc, avec exemple avant-après obligatoire (§3.5) | test `every_migration_step_has_a_fixture` |
| `OBJ-F27` refus du document entier ou arrêt du processus selon l'endroit | un seul comportement : le bloc fautif est gardé et nommé, le reste s'ouvre ; seul un format plus récent refuse l'ouverture, avec un message (§3.5) | tests `newer_block_opens_rest`, `format_too_new_is_refused_cleanly` |
| `OBJ-F28` la donnée inconnue disparaît en silence | §3.6 : gardée, réécrite à l'identique, signalée | test `unknown_blocks_round_trip_bytes` |
| `OBJ-F29` liens entre documents par chemin, redirections à entretenir | liens par identité de document et d'objet ; le chemin n'est qu'une indication (§3.10) | test `rename_keeps_links` |
| `OBJ-F30` le nom décide du chemin du fichier | la tranche dépend de l'identifiant seul (§3.4) | test `move_keeps_file` |
| `OBJ-F31` identité stable réservée à quelques familles et aux données d'édition | tout objet de document a la sienne ; elle passe dans le monde (`StableIdentity`) et dans la forme cuite (§3.8, §3.17) | test `every_object_has_identity_in_world` |
| `OBJ-F32` quatre mécanismes de composition aux garanties inégales | un seul : instance, surcharge, variante (§3.9) | relecture ; tests de §12 |
| `OBJ-F33` surcharges d'instance limitées (un niveau, élagage, pas de valeur fixée, source figée) | surcharges à toute profondeur, gardées même égales, orphelines listées, source changeable (§3.9) | tests `nested_override_any_depth`, `pinned_value_survives_base_change`, `orphan_overrides_survive_base_change` |
| `OBJ-F34` chaque instance charge sa copie de la source | une source ouverte une fois par session ; seules les entités projetées sont par instance (§3.9) | `bench/scene-document` B3 : mémoire du document pour 1 000 instances d'une source de 100 objets |
| `OBJ-F35` réinstanciation par remplacement d'objets et balayage du graphe | changer une source reprojette les entités dérivées des seuls objets touchés ; aucune référence à chercher : les entités gardent leurs handles quand l'objet reste (§3.11) | test `base_edit_reprojects_only_touched` |
| `OBJ-F36` annulation par copie complète de l'objet ; pertes silencieuses au-delà de la borne | pas = changement minimal et inverse ; borne annoncée (§3.14) | `bench/scene-document` B5 ; test `history_trim_is_announced` |
| `OBJ-F37` mise en place sur le thread de jeu par nombre d'objets, collecte complète au retrait | tâches de service ; tranches bornées en durée ; retrait des seules entités de la scène (§3.12) | `bench/scene-document` B2 ; test `unload_touches_only_its_entities` |
| `STR-F1` désérialisation par recopie champ par champ | en source, lecture en flux directement dans les colonnes ; la lecture sans copie est celle du cuit (P4) | banc préparatoire Q-SC1 ; P4 |
| `STR-F2` création sans point d'interruption | contrôle de l'échéance entre deux groupes ; décodage hors frame | `bench/scene-document` B2 |
| `STR-F3` post-initialisation sur le thread de jeu | aucune étape de scène ne demande le thread principal ; ce qu'un module fait à l'apparition d'un composant est une réaction de l'ECS (`ecs.md` §3.6), ordonnancée comme les autres systèmes | relecture |
| `STR-F4` le chargement bloquant est courant | il n'existe pas : `scene.open` est un travail de fond ; même `at_once` décode hors de la frame | test `open_never_blocks_boundary` |
| `AST-F6` identité liée au chemin, redirections matérialisées | §3.10 | test `rename_keeps_links` |
| `AUT-F7` pas de transaction ni d'essai à blanc par défaut | chaque édition est un pas ; chaque commande d'édition a son plan (§3.14) | test de parité de `commandes.md` (`plan` exigé) |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement | MUST | oui | valeurs du document en colonnes par type ; enregistrements d'objets denses | mesurable |
| `T-CPU-2` SIMD | MUST | plus tard (si la mesure le montre) | le découpage en blocs est une recherche de motif ; la vectoriser ne se fera que si Q-SC2 montre qu'elle pèse ; le reste est de l'analyse de texte, pas une boucle de calcul | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui | arène d'octets par historique et pour les blocs gardés ; tampons de décodage réutilisés ; arène de tâche (`core.md`) pour le travail d'une tâche de service | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | oui, par l'ordonnanceur | tout le travail lourd sur la famille de service ; la frame garde ses cœurs | adaptée (classes de qualité de service) |
| `T-CPU-5` files sans verrou | MUST | oui | résultats des tâches par les files de fin ; aucun verrou entre la frame et les tâches | mesurable |
| `T-CPU-6` pas fixe | MUST | sans objet | le module n'a pas de système à pas fixe | — |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande table chaude parcourue à chaque frame | spécifiée seulement |
| `T-CPU-8` changements différés en lot | SHOULD | oui | la projection passe par `SpawnBatch` et par les changements de l'ECS au point de service | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | lecture, écriture, décodage, sérialisation hors frame ; tranches bornées | mesurable |
| `T-PIL-1` registre unique | MUST | oui | toutes les commandes de §9 déclarées par le mécanisme de `commandes.md` | mesurable |
| `T-PIL-2` sans fenêtre | MUST | oui | tout le module tourne dans un hôte sans fenêtre, et dans l'outil `t3dd` | mesurable |
| `T-PIL-3` parité des surfaces | MUST | oui | test de parité de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages | MUST | oui | réglages de §9 déclarés par `reglages.md` | mesurable |
| `T-REG-3` couverture des réglages | MUST | oui | test de couverture de `reglages.md` | mesurable |
| `T-IO-1` E/S du système (P4) | MUST en P4 | plus tard (P4) | en P1, une tâche de service bloquante ; l'interface de lecture (`DocumentResolver`, tampons possédés) est celle que P4 branchera sur Metal IO | spécifiée en P1 |
| `T-IO-2` formats lisibles sans désérialisation, adressés par contenu (P4) | MUST en P4 | préparée | forme résolue canonique et empreintes par objet (§3.17) | spécifiée en P1 |

Proposition d'identifiants pour les techniques retenues ci-dessous (à ajouter à
`03-techniques-de-pointe.md` une fois le design validé, à la demande du mainteneur) : `T-DOC-1`
format source canonique, un objet par bloc, lu en flux et en parallèle ; `T-DOC-2` identités tirées
par session, sans horloge ; `T-DOC-3` ordre des frères par indexation fractionnaire ; `T-DOC-4`
annulation sélective par pas.

### État de l'art

Lu le 2026-11-17. Le document de scène ne touche ni aux images par seconde ni à l'image : la
colonne « gain » dit ce qu'il apporte à l'édition et au chargement.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Scènes en « couches de correctifs » (BSN de Bevy 0.19, juin 2026 ; syntaxe revue en 0.20, octobre 2026) : une scène est un correctif posé sur des défauts et sur d'autres scènes ; scènes écrites en code ; pas encore de chargeur de fichier `.bsn` livré ; l'ancien format de scène renommé « sérialisation du monde » | https://bevy.org/news/bevy-0-19/ ; https://bevy.org/news/bevy-0-20/ | la composition par couches, des noms à portée locale | en partie : nos surcharges sont des couches explicites, mais **par identité**, pas par nom (BSN désigne une entité par un nom local), et sur un **fichier** lisible dès P1 ; nos valeurs sont gravées, là où un correctif BSN hérite des défauts | tests de §3.9 |
| Identifiants uniques de nœuds dans le format texte de Godot 4.6, en **repli** derrière les noms, pour que scènes héritées et instanciées gardent leurs références quand un nœud est renommé ou déplacé | https://docs.godotengine.org/cs/4.x/tutorials/migrating/upgrading_to_godot_4.6.html (GH-106837) | références qui survivent au renommage | **dépassé** : ici l'identité est la clé première, le nom une donnée ; Godot note de gros diffs à la première réécriture, que notre format n'a pas puisque l'identité est là dès la création | test `rename_keeps_links` |
| Surcharges de variantes par (identifiant de fichier, chemin de propriété), et fusion « intelligente » qui apparie les entrées de surcharge par cible (Unity 6.5) | https://docs.unity3d.com/Manual/yaml-prefab-serialization.html ; https://docs.unity3d.com/2021.2/Documentation/Manual/SmartMerge.html | surcharges fines, fusion par cible | **retenu et dépassé** : une surcharge par bloc, triées, gardées quand la cible disparaît (une source tierce rapporte que Unity les perd quand la cible est renommée ou déplacée dans la source, non vérifié) ; outil de fusion par champ renvoyé à P8 | Q-SC5 ; test `orphan_overrides_survive_base_change` |
| Composition d'OpenUSD : sept arcs ordonnés par force (sous-couches, héritages, ensembles de variantes, relocalisations, références, charges différées, spécialisations), opinions écrites seules | https://docs.nvidia.com/learn-openusd/latest/glossary.html ; https://docs.nvidia.com/learn-openusd/latest/creating-composition-arcs/strength-ordering/what-is-liverps.html | puissance de composition | **en partie** : trois notions (inclusion, instance, variante) et un ordre de force fixe suffisent aux jeux ; identité par chemin de primitive chez USD, par identifiant ici | relecture ; tests de §3.9 |
| Collaboration de Figma : objets identifiés par des identifiants que chaque client fabrique avec son propre identifiant de client ; la dernière valeur reçue l'emporte, propriété par propriété ; ordre des enfants par indices fractionnaires | https://madebyevan.com/figma/how-figmas-multiplayer-technology-works/ ; https://www.figma.com/blog/realtime-editing-of-ordered-sequences/ | aucune collision d'identifiants entre auteurs, ordres fusionnables | **retenu** : graine de session + rang (§3.8), dernière écriture par champ et garde de révision (§3.15), clés d'ordre (§3.8) | Q-SC5 ; tests de §3.8 |
| Indexation fractionnaire à longueur variable (David Greenspan, « Implementing Fractional Indexing », et ses portages) | https://github.com/rocicorp/fractional-indexing/ | insérer sans renuméroter | **retenu** (écrit chez nous, quelques dizaines de lignes, sans dépendance) | test `order_keys_total_and_stable` |
| Structures de données répliquées sans conflit pour l'édition collaborative : Eg-walker (EuroSys 2025), arbre déplaçable de Loro | https://arxiv.org/abs/2409.14252 ; https://loro.dev/blog/movable-tree | collaboration en direct entre machines, fusion sans conflit | **non en P1** : le document est un fichier texte fusionné par git, et les clients d'un même hôte passent par un ordre total ; ces structures ne rendent pas un fichier lisible ligne à ligne. À reconsidérer en P8 pour la collaboration en direct | — |
| Écriture des flottants au plus court par l'algorithme Schubfach et ses suites (`zmij`, portage Rust de l'implémentation de Victor Zverovich, 2025-2026, déjà utilisé par `serde_json`) | https://docs.rs/zmij ; https://lib.rs/crates/zmij | enregistrement plus rapide | **à mesurer** | banc préparatoire Q-SC4 |
| TOML 1.1 (décembre 2025) et l'analyseur à événements de `toml_parser` 1.1.5 (octobre 2026), qui garde la forme et n'exige aucun `unsafe` | https://toml.io/en/v1.1.0 ; https://docs.rs/toml_parser/latest/toml_parser/parser/trait.EventReceiver.html | lecture en flux d'un format standard, avec commentaires | **retenu**, sous réserve de mesure | banc préparatoire Q-SC1 à Q-SC3 ; essai compilé (§1) |
| Requêtes conditionnelles (`If-Match`, étiquette d'entité) pour éviter les mises à jour perdues | RFC 9110, §13.1.1, https://www.rfc-editor.org/rfc/rfc9110 | refuser une écriture faite sur un état périmé | **retenu** (`expect_revision`, `expect_objects`, §3.15) | test `stale_edit_is_refused` |
| Pilotes de fusion de git par attributs de fichier | https://git-scm.com/docs/gitattributes | fusion champ par champ dans git | **plus tard (P8)** : le format est conçu pour que la fusion ligne à ligne suffise d'ici là | Q-SC5 |

**C-10 et C-11.** Le module n'ajoute aucun système au graphe de frame et ne travaille pas quand rien
ne change : sa contribution à C-10 est nulle, ce que montre C-5 (`bench/scene-immobile-cpu` de
`frame.md`, scénario avec une scène ouverte). C-11 est sans objet.

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le niveau est la source unique de vérité ; les éditions sont des fonctions pures ; le résultat d'une action se lit dans le document (étude §3.4, §5) | **retenu** (§3.3, §3.14) | `reproject_gives_same_content` |
| La projection compare toutes ses entrées au document à chaque synchronisation (étude §5) | **dépassé** : projection par ensemble de changements, O(changement) (§3.11) | `bench/scene-document` B6 |
| Exception « l'objet mène » pendant un glisser (étude §5) | **dépassé** : un glisser est un geste de commandes ; le document mène toujours (§3.11) | test `drag_is_one_step_document_leads` |
| Format JSON simple, version de format et migration à la lecture (`LEVEL_VERSION`, étude §5) | **dépassé** : une version de format **et** une par type, pas déclarés et testés ; commentaires gardés (JSON n'en a pas) | `every_migration_step_has_a_fixture` |
| Un historique par document ; pas nommé d'après l'action ; geste comme jeton ; une commande sans effet ne pousse rien (étude §4) | **retenu** (§3.14), avec l'annulation d'un pas précis en plus | tests de §12 |
| Deux appels d'agent sur les mêmes objets fusionnés en un seul pas, par identifiant de contenu (étude §4.6) | **dépassé** : l'identité du pas est celle de l'appel (`commandes.md`) ; le regroupement n'existe que dans un geste ouvert | `two_calls_same_objects_two_steps` |
| Limite de 100 pas par document (étude §4.1) | **dépassé** : borne en pas **et** en octets, réglable, perte annoncée | `history_trim_is_announced` |
| Un appel d'agent attend la fin d'un geste de personne, 3 s au plus (étude §4.4) | **retenu**, par objets touchés et non par appelant ; 3 s comme défaut (valeur du mainteneur, T3D-9) | test `agent_waits_for_gesture_on_same_objects` |
| Identifiants fabriqués avec l'horloge et le hasard (étude EX-17) | **dépassé** : graine de session et rang, rejouables (§3.8) | `replay_gives_same_file` |
| Document « propre » comparé par identité du pas (étude §4.1) | **retenu** (§3.14) | test `undo_to_saved_is_clean` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| objets, hiérarchie, noms, identités | gardée | `export-web.md` part de la forme résolue (§3.17) ; les identifiants deviennent les identifiants textuels du document de niveau de Trillion3D ; la table de correspondance des types de composants est à lui (DEC-060) |
| positions `f64` | réduite | converties dans la précision du document de niveau ; avertissement si une position sort de la plage que la cible garde |
| compositions, variantes, surcharges, inclusions | réduite | aplaties par la forme résolue ; la structure d'instance est perdue côté web, signalé avant l'export (T3D-8) |
| composants sans équivalent web, blocs gardés (modules absents) | perdue | listés avant l'export, jamais perdus en silence |
| réglages de scène | gardée si la table de `export-web.md` a l'équivalent | sinon listés |
| historique, commentaires | perdue | sans objet côté web (le source reste le document natif) |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3. Domaine `scene` (module `scene`) ; domaine
`history` (socle si la pile générique est acceptée, §3.14). Toutes rendent l'enveloppe
`t3dd.result.v1`. Arguments communs à toute commande d'édition : `document` (poignée, identité ou
chemin ; le document actif à défaut), `expect_revision?`, `expect_objects?`, `dry_run`. Un objet
se désigne par un `ObjectRef` (§3.8). Les résultats d'édition rendent `revision`, `step`, les
identifiants créés et les avertissements.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `scene.create` | `path?`, `layout?` | document neuf, vide, non enregistré : poignée, identité | `control` | non | `scene.opened` |
| `scene.open` | `path` ou `document_key`, `mode` (`edit`, `play`), `into` (`new_track`, une piste, ou rien), `read_only?`, `types?` (lecture sélective), `wait_ms?` | travail de fond ; à la fin : poignée, identité, révision, nombre d'objets et d'entités, erreurs et blocs gardés | `control` | non | `job.progress`, `scene.opened` (édition) ou `scene.loaded` (jeu), `scene.load_failed`, `scene.module_missing` |
| `scene.close` | `document`, `remove_entities?` | document fermé ; entités retirées ou laissées | `control` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec la commande qui enregistre) | non | `scene.closed` |
| `scene.changes.clear` | `document` | document rechargé dans son état enregistré, historique vidé | `destroy` | **oui** | `scene.changed`, `history.cleared` |
| `scene.save` | `document`, `overwrite?` | fichiers écrits, octets, révision enregistrée ; `unchanged` si propre | `persist` (travail de fond si gros) | non | `scene.saved` |
| `scene.save_as` | `document`, `path`, `as_copy?` | chemin, identité (neuve si copie) | `persist` | non | `scene.saved` |
| `scene.list` | `mode?` | documents ouverts et scènes chargées : poignée, identité, chemin, mode, révision, propre ou non, cibles, piste | `observe` | non | — |
| `scene.describe` | `document` ou `path` | en-tête, format, disposition, types utilisés (versions lues, version du code, pas en attente), modules absents, blocs gardés, inclusions, compositions, réglages, erreurs, tailles | `observe` | non | — |
| `scene.status` | — | chargements et enregistrements en cours (progression, budgets consommés), mémoire par document, taille des historiques | `observe` | non | — |
| `scene.validate` | `path` ou `document` | erreurs et avertissements par fichier, ligne, colonne ; rien n'est projeté | `observe` | non | — |
| `scene.migrate` | `paths` ou `documents`, `drop_retired?` | par document : pas appliqués, blocs gardés, fichiers écrits | `persist` | non | `scene.saved` |
| `scene.migration.list` | `type?`, `module?` | pas déclarés : type, versions, résumé, forme | `observe` | non | — |
| `scene.diff` | `a`, `b` (chemin, document, ou `document@révision`), `limit?` | différences par identité : objets ajoutés, retirés, changés ; champs avant et après ; surcharges | `observe` | non | — |
| `scene.layout.set` | `document`, `layout` (`single`, `sharded`), `shards?` | disposition retenue, appliquée au prochain enregistrement | `edit` | non | `scene.changed` |
| `scene.object.create` | `parent?`, `after?`, `objects` (nom, composants et valeurs, ou défauts), `copy_of?` | identités, chemins, poignées d'entité | `edit` | non | `scene.changed` |
| `scene.object.destroy` | `objects`, `with_children?` (vrai par défaut) | objets retirés, références devenues pendantes | `edit` | non (annulable) | `scene.changed`, `scene.reference_dangling` |
| `scene.object.set` | `object`, `name?`, `parent?`, `after?` | état relu | `edit` | non | `scene.changed` |
| `scene.object.get` | `object`, `types?` | identité, chemin, poignée, nom, parent, ordre, révision, composants (valeurs par la réflexion), blocs gardés, surcharges reçues | `observe` | non | — |
| `scene.object.list` | `parent?`, `with?`, `without?`, `changed_since?` (révision), `limit`, `cursor` | page d'objets, nombre total | `observe` | non | — |
| `scene.object.search` | `name?`, `path?`, `type?`, `id?` | objets trouvés | `observe` | non | — |
| `scene.component.add` | `object`, `type`, `value?` | valeur effective | `edit` | non | `scene.changed` |
| `scene.component.remove` | `object`, `type` | valeur retirée | `edit` | non | `scene.changed` |
| `scene.component.set` | `object`, `type`, `value` ou `field` + `value` | valeur effective ; bornes vérifiées par la réflexion (`invalid_arguments`, champ et plage) | `edit` | non | `scene.changed` |
| `scene.component.get` | `object`, `type`, `field?` | valeur | `observe` | non | — |
| `scene.instance.create` | `parent?`, `source` (chemin ou identité), `variant?`, `placement?` | identité de l'instance, objets dérivés | `edit` | non | `scene.changed` |
| `scene.instance.set` | `object`, `variant?`, `source?`, `detach?` | état relu ; avec `detach`, identités des objets copiés | `edit` | non | `scene.changed`, `scene.overrides_orphaned` |
| `scene.instance.get` | `object` | source, variante, surcharges (appliquées, orphelines), objets dérivés | `observe` | non | — |
| `scene.override.set` | `instance`, `target` (chaîne), `type`, `field?`, `value` ou `add`, `remove`, `parent` ; `variant?` (pour écrire dans une variante d'une composition) | surcharge posée | `edit` | non | `scene.changed` |
| `scene.override.remove` | `instance`, `target?`, `type?`, `field?`, `orphaned?` | surcharges retirées | `edit` | non | `scene.changed` |
| `scene.override.list` | `instance`, `orphaned?` | surcharges, avec leur état | `observe` | non | — |
| `scene.variant.create` / `scene.variant.remove` | `name` | variante déclarée ou retirée (dans la composition) | `edit` | non | `scene.changed` |
| `scene.variant.list` | `document` | variantes et leurs surcharges | `observe` | non | — |
| `scene.include.add` / `scene.include.remove` | `source` | inclusion posée ou retirée | `edit` | non | `scene.changed` |
| `scene.include.list` | `document` | inclusions, état de résolution | `observe` | non | — |
| `scene.setting.set` / `scene.setting.clear` | `name`, `value` / `name` | valeur dans la table de scène, valeur effective et sa source (`reglages.md`) | `edit` | non | `scene.changed`, `setting.changed` |
| `scene.setting.list` | `document` | table de scène, entrées gardées d'un module absent | `observe` | non | — |
| `scene.identity.set` | `scope` (`document`, ou `object` + `occurrence`) | identités neuves, références internes remappées | `edit` | non | `scene.changed` |
| `scene.world.import` | `world` (piste), `objects`, `types?` | champs copiés du monde vers le document | `edit` | non | `scene.changed` |
| `scene.projection.add` / `scene.projection.remove` | `document`, `into` | cible ajoutée (travail de fond) ou retirée (entités retirées) | `control` | non | `scene.projected` |
| `scene.projection.list` | `document?` | cibles, révision projetée, travail en attente | `observe` | non | — |
| `scene.projection.diff` | `document`, `world`, `types?` | champs `authored` qui diffèrent entre le document et le monde | `observe` | non | — |
| `scene.document.list` | `roots?`, `refresh?` | index des documents du projet : identité, chemin, doublons | `observe` | non | — |
| `scene.document.check` | — | identités de documents en double, liens qui ne se résolvent pas, cycles | `observe` | non | — |
| `history.list` | `document`, `limit?`, `cursor?` | pas : numéro, commande, révision, octets, objets touchés ; pas refaisables ; pas retirés par la borne | `observe` | non | — |
| `history.get` | `document`, `step` | détail du pas : changements, clés | `observe` | non | — |
| `history.undo` | `document`, `step?`, `cascade?` | pas défaits, révision | `edit` | non | `history.changed`, `scene.changed` |
| `history.redo` | `document` | pas refait, révision | `edit` | non | `history.changed`, `scene.changed` |
| `history.clear` | `document` | historique vidé | `destroy` | **oui** | `history.cleared` |

**Sujets d'événements** : `scene.opened`, `scene.loaded`, `scene.load_failed`, `scene.closed`,
`scene.saved`, `scene.changed {document, revision, step, counts}` (un par pas, pas un par objet),
`scene.projected {document, world, revision}`, `scene.module_missing`, `scene.overrides_orphaned`,
`scene.reference_dangling`, `scene.document_id_duplicate`, `scene.settings_ignored`,
`history.changed`, `history.trimmed`, `history.cleared`. Sans abonné, aucun ne coûte rien
(`commandes.md` §3.7.3).

**Codes d'erreur** du domaine : `scene.format_too_new`, `scene.parse_failed`,
`scene.type_version_too_new`, `scene.migration_missing`, `scene.composition_cycle`,
`scene.document_not_found`, `scene.object_id_duplicate`, `scene.document_id_duplicate`,
`scene.ambiguous_path`, `scene.read_only`, `scene.unsaved_changes`, `scene.file_changed_on_disk`,
`scene.depth_exceeded`, `history.step_conflict` ; plus les codes généraux (`conflict`,
`not_found`, `stale_reference`, `id_conflict`, `invalid_arguments`).

**Verbes demandés** à la grammaire de `commandes.md` §9.3 : `undo` et `redo` (pour `history.*`) ;
aucun autre : charger et décharger passent par `open` et `close` avec un mode, dupliquer par
`create {copy_of}`, renommer et changer de parent par `set` `[à accorder avec commandes.md]`.

Ce qui ne peut pas être exposé : rien. L'outil de fusion à trois voies n'existe pas en P1 (§1).

### Réglages

Déclarés par le mécanisme de `reglages.md` une fois validé.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `scene.load.chunk_bytes` | entier | 1 Mio, à mesurer (`prep-scene-formats` Q-SC2, règle 3) | 64 Kio à 64 Mio | octets | moteur, projet | rechargement (prochain chargement) | — |
| `scene.load.reveal` | choix : `progressive`, `at_once` | `progressive` : aucune frame longue sans écran de chargement (§3.12) | — | — | projet, session | rechargement | — |
| `scene.load.on_error` | choix : `fail`, `continue` | `fail` : une partie ne démarre pas sur un monde à moitié lu (mode jeu ; l'édition ouvre toujours) | — | — | projet, session | rechargement | — |
| `scene.load.max_reported_errors` | entier | 1 000 : assez pour réparer, borne la taille d'une réponse | 1 à 10⁶ | erreurs | moteur, session | immédiat | — |
| `scene.load.max_concurrent` | entier ou `auto` | `auto` : le nombre de workers de service, suivi en marche (DEC-105) | 1 à 1 024 | chargements | moteur, projet | immédiat | — |
| `scene.edit.inline_projection_max_changes` | entier | 4 096, à mesurer (`bench/scene-document` B6) : au-delà, la projection passe au point de service | 0 à 10⁷ | changements | moteur | immédiat | — |
| `scene.edit.gesture_wait_ms` | entier | 3 000 : valeur de Trillion3D (étude §4.4), du mainteneur (T3D-9) | 0 à 60 000 | ms | moteur, session | immédiat | — |
| `scene.save.snapshot_budget_us` | entier | 1 000, à mesurer (`bench/scene-document` B7) | 100 à 10⁶ | µs | moteur, projet | immédiat | — |
| `scene.save.sync` | choix : `full`, `once`, `none` | `full`, à mesurer (`prep-scene-formats` Q-SC6, règle 6) | — | — | moteur, projet | immédiat | — |
| `scene.file.shard_warn_bytes` | entier | 8 Mio : au-delà, un fichier se lit et se compare mal dans un éditeur de texte (proposition) | 64 Kio à 1 Gio | octets | projet | immédiat | — |
| `scene.file.default_shard_count` | entier (puissance de deux) | 256, à confirmer par Q-SC7 (tranches de l'ordre du mégaoctet pour 10⁶ objets) | 2 à 65 536 | tranches | projet | à la commande `scene.layout.set` | — |
| `scene.names.auto_unique` | booléen | vrai : un chemin créé par commande désigne un seul objet | — | — | projet, session | immédiat | — |
| `scene.composition.max_depth` | entier | 32 : aucune scène connue n'imbrique plus ; borne une résolution fautive | 1 à 1 024 | niveaux | projet | rechargement | — |
| `scene.index.roots` | liste de chemins | `["scenes"]` : le dossier des scènes d'un projet neuf | — | — | projet | immédiat (`scene.document.list {refresh}`) | — |
| `scene.play.stable_ids` | choix : `keep`, `drop` | `keep` : identité réseau, sauvegardes et liens entre scènes en ont besoin ; `drop` économise 16 octets et une entrée d'index par entité | — | — | projet | rechargement | — |
| `scene.play.live_edit` | booléen | faux : une partie en cours ne reçoit pas les éditions | — | — | session | immédiat | — |
| `scene.diff.max_entries` | entier | 10 000 : une réponse lisible ; au-delà, un compte et un curseur | 10 à 10⁷ | entrées | session | immédiat | — |
| `history.max_steps` | entier | 1 000 : la borne réelle est en octets ; 1 000 pas d'un champ pèsent quelques centaines de Kio | 1 à 10⁶ | pas | utilisateur, session | immédiat | — |
| `history.max_bytes` | entier | 64 Mio, à mesurer (`bench/scene-document` B5) | 1 Mio à 16 Gio | octets | utilisateur, session | immédiat | — |

Aucun défaut ne dépend du matériel, sauf `scene.load.max_concurrent`, qui est une règle (`auto`)
et suit le nombre de workers de service (DEC-105).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| identifiant du format | `t3dd.scene.v1` | identifiant de format |
| extension | `.scene.toml` | identifiant de format |
| forme textuelle d'un identifiant | 16 chiffres hexadécimaux, tiret, 16 chiffres | format (à accorder avec `core.md`) |
| séparateur de version d'un bloc | `@` | format |
| alphabet des clés d'ordre | `0-9A-Za-z` | format : une clé écrite doit se comparer pareil sur toutes les versions du moteur |
| fonction de répartition en tranches | mélange fixe des 128 bits de l'identifiant | format : un fichier ne doit jamais changer de tranche d'une version à l'autre |
| bit de la famille d'identité | bit de poids fort de la part de session | format (à accorder avec `core.md`) |

### Dans l'éditeur

Sans objet en P1 : le premier éditeur arrive en P3b (DEC-063), et la section n'est exigée qu'à
partir de P3c. Ce que P3b trouvera : l'arbre de scène lit `scene.object.list` et
`scene.object.get` ; l'inspecteur lit la réflexion et écrit par `scene.component.set` dans un
geste ; l'historique lit `history.list` ; les surcharges d'une instance et les orphelines se lisent
par `scene.instance.get`. Aucune action de ces panneaux n'a d'autre chemin que ces commandes.

## 10. Stack et dépendances

**Le format des fichiers de scène**, pesé sur les trois critères de DEC-102. Capable : ce dont le
moteur a besoin, chantiers à venir compris (lu dans la documentation des bibliothèques aux versions
citées, et essayé pour TOML).

| Besoin du moteur (et le chantier où il arrive) | TOML 1.1 (`toml_parser` 1.1.5) | JSON Lines (`serde_json` 1.0.154) | RON (`ron` 0.12.3) | KDL 2 (`kdl` 6.7.1) | Grammaire à nous | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------------|-----------------------------------|--------------------|---------------------|------------------|-----------------------------------------------|
| commentaires de l'auteur, gardés à la réécriture (P1) | offert (événement `comment` avec son empan, essayé) | absent | offert à la lecture, perdu à l'écriture | offert (garde la forme) | à écrire | un format sans commentaires ne se complète pas |
| lecture en flux, sans arbre en mémoire, pour 10⁶ objets (P1, P6) | offert (analyseur à événements, essayé) | offert (`StreamDeserializer`) | absent (arbre ou `serde` d'un bloc) | absent (arbre `KdlDocument` avec la forme) | à écrire | écrire un lecteur à soi |
| un bloc lisible seul, pour lire en parallèle (P1) | offert (essayé) | offert (une ligne) | à découper soi-même | à découper soi-même | à écrire | — |
| même famille que les fichiers de réglages (`reglages.md`), mêmes outils de l'auteur | offert | absent | absent | absent | absent | deux formats à apprendre |
| fusion ligne à ligne sans conflit artificiel (P1, P8) | offert avec la forme canonique (§3.4) `[à mesurer : Q-SC5]` | partiel : une ligne par objet, donc un conflit dès que deux champs d'un même objet changent | dépend de l'écrivain | dépend de l'écrivain | offert | — |
| nombres sans perte, types nommés | offert (entiers signés 64 bits ; flottants avec `inf`, `nan`) ; `u64` au-delà en texte | flottants sans `inf` ni `nan` | offert | offert | à écrire | — |
| erreurs avec ligne et colonne | offert (empans) | offert | offert | offert | à écrire | — |
| norme stable et outils tiers (coloration, validation) | offert (TOML 1.1) | offert | partiel (propre à Rust) | partiel (KDL 2, peu d'outils) | absent | — |
| Rust sûr | `forbid(unsafe_code)` sans son option `unsafe`, **non activée** ; `winnow` en contient (47 occurrences, lu) | `unsafe` éprouvé | — | aucun `unsafe` dans `kdl` (lu par `reglages.md`) | sûr | — |
| vitesse de lecture et d'écriture | `[à mesurer : prep-scene-formats, Q-SC1 à Q-SC4]` | idem | idem | idem | — | — |

**Choix** : TOML 1.1, lu par `toml_parser` (événements), écrit par notre écrivain canonique. JSON
Lines est la seconde candidate, seulement si la règle 2 de la demande de banc le désigne.
**Réversible** : le format ne vit que dans le module `format` de `t3dd_scene`, derrière
`RecordSink` (lecture) et l'écrivain (écriture) ; le reste du moteur ne voit que le document, les
éditions et la forme résolue. Changer de format, c'est réécrire ce module et convertir les fichiers
par `scene.migrate` (une version de format de plus) ; un test vérifie qu'aucun autre module de la
crate ne nomme `toml_parser`.

**Le formateur des flottants** : la bibliothèque standard, ou `zmij` si la règle 4 le retient.
`zmij` est déjà dans la chaîne de `serde_json`, que lie `t3dd_command` : il n'ajoute rien à
l'exécutable.

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). Résolution faite le
2026-11-17 hors du dépôt, `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses
ok, sources ok`.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `toml_parser` | 1.1.5+spec-1.1.0 (publiée le 2026-10-09) | sans défaut ; `std` | MIT OR Apache-2.0 | `winnow` 1.0.5 : MIT | admise ; déjà dans la chaîne de `toml` (`reglages.md`) |
| `zmij` (si Q-SC4) | 1.0.23 (publiée le 2026-07-13) | défaut | MIT | aucune dépendance | admise ; déjà dans la chaîne de `serde_json` |

Dépendances du moteur reprises : `t3dd_base`, `t3dd_alloc`, `t3dd_collections` (dont BLAKE3 pour les
identités dérivées et les empreintes), `t3dd_journal`, `t3dd_reflect`, `t3dd_ecs`, `t3dd_tasks`,
`t3dd_command`, `t3dd_settings`, `t3dd_frame`, `t3dd_module`.

### Frontières non Rust

Aucune. Le module n'appelle aucun code qui ne soit pas du Rust, et ne demande aucune
crate-frontière. Bibliothèques tierces qui contiennent du `unsafe` : `winnow` (sous `toml_parser`),
analyseur éprouvé, utilisé par Cargo lui-même au travers de `toml` ; `zmij` (72 occurrences, des
écritures dans un tampon), utilisé par `serde_json`, dont il est le formateur par défaut ; `blake3`
(par `t3dd_collections`, voir `core.md`). Le `unsafe` de `toml_parser` n'existe que sous son option
`unsafe`, que ce design n'active pas.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Le monde d'édition **est** le document (on enregistre le monde) | une seule représentation, pas de projection | le monde ne sait pas garder ce qu'il ne connaît pas, ni la structure d'une instance (un objet du document, N entités), ni ce qui est « fixé » ; une simulation qui tourne écrirait le document (D11) |
| Garder le document dans le jeu en développement et dans le jeu livré | une seule façon d'ouvrir | mémoire payée pour rien : le jeu n'édite pas (§3.3) |
| `t3dd_scene` dans le socle (`core.md` §3.2) | toujours là, aucune question | un projet a monde, boucle et pilotage sans lui ; un jeu livré n'en a pas besoin (§3.2) ; DEC-101 |
| Deux crates, une qui charge, une qui édite | un jeu livré ne lierait que la première | un jeu livré lira des scènes cuites (P4), donc ni l'une ni l'autre ; les commandes `scene.*` vivraient dans deux domaines |
| N'écrire que ce qui diffère du défaut (Unreal, Godot, USD) | fichiers plus courts | un changement de défaut change le sens des documents en silence (`OBJ-F25`) |
| JSON, ou JSON Lines | rapide, universel, format de Trillion3D | aucun commentaire ; la virgule de fin d'un tableau JSON fait conflit dès que deux auteurs ajoutent en fin ; JSON Lines met un objet entier sur une ligne (deux champs du même objet = un conflit) ; reste seconde candidate si la vitesse l'impose (règle 2) |
| RON (anciennes scènes de Bevy) | proche des types Rust | perd les commentaires à l'écriture, pas d'analyseur en flux, propre à Rust |
| KDL | belle syntaxe d'arbre, garde la forme | la bibliothèque bâtit un arbre de toute la forme (mémoire pour 10⁶ objets), peu d'outils, une famille de format de plus que les réglages |
| YAML | répandu dans d'autres moteurs | typage implicite (« no » lu comme booléen), bibliothèques Rust déclarées obsolètes (`reglages.md`) |
| Une grammaire à nous, hors de TOML | la plus compacte, la plus rapide à lire | perd tous les outils de l'auteur ; le gain de vitesse s'obtient aussi par un lecteur à nous de la forme canonique, qui reste du TOML (règle 1) |
| Un format source binaire | lecture la plus rapide | illisible, incomparable ligne à ligne ; la lecture rapide est celle du cuit (P4) |
| Un fichier par objet | aucun conflit entre objets | un million de fichiers : système de fichiers et git écrasés ; les tranches par identifiant ont les mêmes avantages pour la fusion |
| Objets rangés dans l'ordre de la hiérarchie | plus lisible à l'œil | deux auteurs qui ajoutent sous le même parent écrivent au même endroit ; tranché par la mesure (Q-SC5, règle 5) |
| Liste des enfants dans le parent | ordre explicite | deux ajouts d'enfants touchent la même ligne ; la clé d'ordre par enfant ne le fait pas |
| Une table des versions des types dans l'en-tête | une ligne par type au lieu d'une par bloc | fausse après une fusion partielle ; ligne que tout le monde touche |
| Migration écrite dans la lecture de chaque type (Unreal) | simple à écrire | branches oubliées, rien de testé, rien de lisible (`OBJ-F26`) |
| Refuser tout le document si un bloc est trop récent (Unreal) | simple | une équipe aux versions mêlées ne peut plus échanger (`OBJ-F27`) |
| Graine d'identifiants rangée dans le document | identifiants plus courts, compteur continu | deux auteurs partis du même commit tirent les mêmes identifiants |
| Identifiants à base d'heure (UUID version 7) ou de hasard pur | standards | l'horloge est interdite (`core.md`) et rend le rejeu impossible ; le hasard pur aussi |
| Identifiant tiré du contenu | pas de source à tenir | change quand le contenu change |
| Identité par chemin de noms (USD, Godot avant 4.6) | lisible | casse au renommage (`OBJ-F29`) |
| Annulation par instantané du document ou de l'objet | simple | O(document) ou O(objet) par pas (`OBJ-F36`) ; le partage de structure de Trillion3D demanderait des `Arc` dans le document |
| Une seule pile d'annulation par session | simple | un agent défait le travail d'une personne ; un document fermé emporte l'historique des autres |
| Annulation linéaire seulement | plus simple | un agent ne peut défaire son pas qu'en défaisant ce qu'une personne a fait après |
| Structures répliquées sans conflit (Automerge, Loro) comme modèle du document | fusion automatique, collaboration en direct | fichier illisible ligne à ligne ; inutile pour des clients d'un même hôte ; reconsidéré en P8 |
| Projection par comparaison complète du document et du monde (Trillion3D) | simple, robuste | O(document) à chaque édition (D16) |
| Chargement découpé par nombre d'objets (Unreal) | simple | un objet lourd dépasse l'échéance (CL-34) ; ici, durée |
| Application au fil du décodage (sans attendre la fin) | premier objet visible plus tôt | une erreur tardive laisserait un monde à moitié chargé ; l'application après décodage permet `on_error = fail` sans rien défaire |
| Le document partagé avec les tâches d'enregistrement par `Arc` (copie à l'écriture) | instantané gratuit | des `Arc` dans le document ; la copie avant écriture par page, bornée par budget, donne le même résultat en Rust simple |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | frame sans commande `scene.*`, documents ouverts ; édition d'un champ en régime établi | tests `idle_scene_allocates_nothing`, `field_edit_allocates_nothing` | 0 |
| C-5 scène immobile | `p1-simulation` avec une scène ouverte en édition et une chargée en jeu, aucune commande | `bench/scene-immobile-cpu` (`frame.md`), scénario « scène ouverte » | écart à la scène sans document dans le bruit du banc |
| C-8 couverture de commande | parité de `commandes.md` | test de parité | 100 % |
| C-9 couverture des réglages | test de `reglages.md` | test de couverture | 100 % |
| B1 ouverture | `scene.open` d'un document de 10⁴, 10⁵, 10⁶ objets (quatre composants en moyenne), en édition et en jeu, à 1, 2, 4, 8 workers de service | `bench/scene-document` (banc annoncé) | proposés : 10⁵ objets en jeu ≤ 0,5 s, en édition ≤ 1 s ; 10⁶ en jeu ≤ 3 s, en édition ≤ 6 s, sur la machine de référence `[à mesurer : bench/scene-document, B1]` |
| B2 la frame pendant un chargement | part de chaque frame prise par les tranches d'application, en mode `progressive` | `bench/scene-document` | p99 ≤ `ecs.apply.batch_budget_us` + coût d'un groupe ; aucune frame sans retour du conducteur au-delà |
| B3 compositions | 1 000 instances d'une source de 100 objets ; profondeur 4 ; mémoire du document et temps de projection | `bench/scene-document` | mémoire du document O(source + surcharges) : ≤ 1,1 fois celle d'un document sans instance de même source |
| B4 mémoire par objet | objet placé avec une référence de maillage et un nom : document, carte, entité | `bench/scene-document` | ≤ 600 octets en édition (≥ 5 fois moins que 3 168) ; ≤ 300 en jeu |
| B5 un pas d'annulation | octets d'un pas : un champ ; une création ; un retrait de 10⁴ objets ; un glisser de 1 200 frames | `bench/scene-document` | champ : ≤ 64 octets + deux fois la taille du champ ; glisser : la même chose qu'un champ |
| B6 une édition | latence frontière : plan + application + pas + projection, pour 1, 100, 10⁴ objets | `bench/scene-document` | 1 champ ≤ 5 µs hors transport `[à mesurer]` ; 10⁴ champs ≤ 10 ms |
| B7 enregistrement | scène de 10⁶ objets en 256 tranches, un objet changé ; tout changé ; part prise à la frontière | `bench/scene-document` | un objet : une tranche écrite, ≤ 50 ms de bout en bout, frontière ≤ `scene.save.snapshot_budget_us` |
| B8 rien ne change | compteurs du module sur 10⁴ frames | `bench/scene-document`, test | 0 tâche, 0 allocation, 0 lecture du disque |

**Tests unitaires et d'intégration** (dans la crate) :

- format : aller-retour octet pour octet d'un fichier canonique ; lecture d'un TOML valide non
  canonique, puis réécriture canonique ; chaque erreur rend fichier, ligne, colonne ; marqueur de
  conflit reconnu ; flottants `f32` et `f64` au bit près (dont `-0.0`, sous-normaux, infinis) ;
  commentaires remis à leur place ; un bloc lu seul égale le même bloc lu dans le fichier ;
- migration : `every_migration_step_has_a_fixture` ; chaîne complète rejouée ; bloc trop récent
  gardé ; format trop récent refusé proprement ; alias de type, de champ et de variante ;
- inconnues : `unknown_blocks_round_trip_bytes` (sans le module, ouvrir, éditer un autre objet,
  enregistrer : le bloc est identique) ; retour du module ; champ inconnu gardé ;
- identités : `derived_ids_same_on_all_machines` ; `replay_gives_same_file` ; doublons et
  références pendantes signalés et gardés ; copie qui remappe les références internes ;
  `order_keys_total_and_stable` ;
- compositions : `nested_override_any_depth`, `pinned_value_survives_base_change`,
  `orphan_overrides_survive_base_change`, cycle refusé, détachement annulable,
  `base_edit_reprojects_only_touched` ;
- projection : `reproject_gives_same_content` (empreinte `content` de `ecs.md`), `simulation_changes_not_saved`,
  `drag_is_one_step_document_leads`, `unload_touches_only_its_entities`,
  `load_same_document_1_and_n_workers` ;
- annulation et clients : `two_calls_same_objects_two_steps`, `selective_undo_refuses_on_overlap`,
  `history_trim_is_announced`, `undo_to_saved_is_clean`, `stale_edit_is_refused`,
  `agent_waits_for_gesture_on_same_objects` ;
- réflexion : `new_component_round_trips_without_scene_code` ;
- un test de propriété : une suite aléatoire de commandes d'édition, puis toutes défaites, redonne
  le document de départ octet pour octet ; refaites, le document d'arrivée.

**Exemple exécutable** : `examples/p1-simulation` part d'une scène (`scenes/demo.scene.toml`) ; son
script de démonstration l'ouvre en édition, crée et modifie des objets par `scene.*`, annule,
enregistre, ferme, la recharge en jeu, et compare l'empreinte du monde (critère de fin de P1 :
« une scène s'enregistre, se recharge et redonne le même monde, test à l'appui »).

**Module au choix (DEC-101)** : un test démarre l'exemple sans le module `scene` et vérifie que
`scene.open` rend `module_absent` et que le reste tourne ; un test l'éteint et vérifie qu'il n'a ni
tâche, ni mémoire (étiquette `scene` à zéro). Son poids dans l'exécutable se publie avec et sans lui
(`p1-simulation` en P1, `bench/build-application` en P7).

**Banc préparatoire demandé** : `bench/prep-scene-formats` (Q-SC1 à Q-SC7, règles de décision écrites
d'avance), demande remise à l'agent qui conduit le chantier. **Banc annoncé** : `bench/scene-document`
(B1 à B8), lot L9.

## 13. Écarts, risques, questions ouvertes

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| `t3dd_scene` n'est pas dans le socle mais un **module** (`scene`), contre `core.md` §3.2 et le domaine `scene` rangé au socle par `commandes.md` §9.3 | deux amendements ; un `ObjectRef` en chemin rend `module_absent` dans un projet sans le module | DEC-101 : un projet a monde, boucle et pilotage sans lui ; un jeu livré lira des scènes cuites (§3.2) |
| La pile d'historique proposée **dans le socle** (`t3dd_command`), générique, et non dans `t3dd_scene` | un lot qui écrit dans une crate de `commandes.md` (§14, L5) | toutes les sortes de documents auront un historique (DEC-072 : un besoin commun vit au socle) |
| Deux verbes de plus pour la grammaire des commandes : `undo`, `redo` | amendement de `commandes.md` §9.3 | aucun verbe admis ne dit « défaire » ni « refaire » |
| Une dépendance directe : `toml_parser` | aucune crate de plus dans le graphe (déjà sous `toml`) | lecture en flux d'un format standard |

### Risques

- **La vitesse de lecture de `toml_parser`** sur une grosse scène. Moyen de le lever : le banc
  préparatoire Q-SC1 avant la porte ; l'issue est écrite (règles 1 et 2) ; au pire, un lecteur de la
  forme canonique écrit chez nous, qui reste du TOML.
- **Les conflits de fusion réels** : deux auteurs qui changent deux champs voisins du même composant
  peuvent avoir un conflit textuel (lignes voisines). Q-SC5 le mesure ; l'outil de fusion par champ
  est à P8.
- **Une scène d'un seul fichier très gros** (centaines de Mio) : lent à comparer pour git et pour un
  éditeur de texte. Moyen : l'avertissement de `scene.file.shard_warn_bytes` et la commande
  `scene.layout.set`.
- **La mémoire de pointe du chargement en jeu** (deux fois les valeurs). Moyen : B2 la publie ; si
  elle gêne, l'application par archétype au fil de la préparation se conçoit par amendement (elle
  libère les lots plus tôt).
- **Le coût des identités dérivées** pour des instances très nombreuses (une empreinte par objet à
  chaque projection). Moyen : B3 ; si elle pèse, un cache des identités dérivées par instance
  (16 octets par objet dérivé).
- **Six designs écrits en même temps** : les points `[à accorder avec …]` se règlent par l'agent qui
  conduit le chantier, avant la conformité.

### Attendu de `ecs.md`

1. **Une colonne typée par type de composant, hors archétype**, pour le document : créée depuis la
   déclaration du composant (comme `erased` crée un magasin), avec pousser une valeur depuis
   `&dyn Reflect`, lire et écrire une ligne par la réflexion, retirer par échange, copier des lignes
   vers une autre colonne et **vers les colonnes d'un `SpawnBatch`**. C'est ce qui évite une allocation
   par valeur dans le document et une conversion par valeur à la projection.
2. **`SpawnBatch`** : accepter des **handles déjà réservés** (réservation en bloc de N handles), et
   des **groupes** qui ne se coupent pas (un objet et son sous-arbre), en plus de l'entité.
3. Une **référence pendante** : un `EntityRef` sentinelle qui rend toujours `Stale`, pour un champ
   `entity_ref` non optionnel dont la cible manque.
4. Des **alias sur les variantes d'énumération** dans la réflexion, comme sur les champs et les types.
5. Un type du socle **`ObjectLink { document: StableId, object: StableId }`** (genre de valeur décrit
   par la réflexion), pour qu'un composant de jeu désigne un objet d'un autre document sans dépendre du
   module `scene`.
6. L'**index des identités stables** rend une erreur quand une identité est déjà présente, au lieu de
   la remplacer (§3.8).
7. Les composants de rôle `authored` se **copient** (une ligne vers une autre colonne, pour
   l'instantané d'enregistrement et la projection) : `Clone` exigé par la dérivation pour ce rôle, ou
   une copie par la réflexion.
8. Confirmer : `insert_reflected` marque la ligne changée pour la détection de changement ; le **nom
   stable** d'un type commence par le nom de son module (`physics.rigid_body`), ce que §3.6 utilise
   pour nommer un module absent sans autre table.

### Ce que ce design fournit à `ecs.md`

La politique des défauts (gravés), le format, les versions, la migration, ce qui est fait des
données inconnues, les compositions, la source des identités d'un document, les liens entre
documents, l'annulation, la projection, le calendrier de chargement au-delà de `SpawnBatch`, le
chemin lisible (calculé), la fusion : tout ce que son §3.15 lui laisse.

### Attendu de `core.md`

1. **Forme textuelle de `StableId`** : 16 chiffres hexadécimaux minuscules, un tiret, 16 chiffres
   (§3.8), stable entre versions (déjà demandée par `commandes.md`).
2. Le **bit de poids fort de la part de session** vaut 0 pour toute graine tirée ou fixée, pour que
   les identités dérivées (bit à 1) ne puissent jamais égaler une identité tirée.
3. **`t3dd_scene` sort du socle** (§3.2 de `core.md`) : `kind = "module"`, nom `scene`, hôtes
   `editor`, `tool`, `game`, actif par défaut ; et un moyen pour un module d'être pris en
   développement et absent d'un jeu livré `[avec application-native.md]`.
4. Pour `project.module.suggest` : une fonction de `t3dd_scene`, `scan_types(path) -> TypesUsed`, lit
   les seuls en-têtes de blocs d'un fichier (sans décoder les valeurs) et rend les types et modules
   utilisés ; l'outil `t3dd` la lie.
5. `ContentHash` sur une suite d'octets donnée par morceaux (pour dériver une identité d'une chaîne
   d'identifiants sans allocation).

### Ce que ce design fournit à `core.md`

L'état restaurable de la source d'identifiants (aucune source propre : celle du contexte de
commande ; les pas gardent leurs identifiants tirés) ; ce qui est gardé d'un composant d'un module
absent (§3.6) ; l'événement `scene.module_missing`.

### Attendu de `commandes.md`

1. **`StepSink` et `UndoEntry`** sous la forme du §4 ; la **pile par document générique** et les
   commandes `history.*` dans `t3dd_command` (§3.14), ou dans `t3dd_scene` à défaut.
2. Le **domaine `scene`** passe du socle au module `scene` (§9.3 de `commandes.md`).
3. Les verbes **`undo`** et **`redo`**.
4. **`EditCtx`** donne : la source d'identifiants du contexte (`&mut IdSource` : celle de la session ou
   celle du script rejoué) ; l'état de la session de scène du module (comment une commande atteint
   l'état de son module) ; le monde de la piste visée ; le geste ouvert sur un document, s'il y en a
   un.
5. Une commande `background` dont la fin passe par la frontière (et par le point de service) avant
   de rendre son résultat (`scene.open` : le décodage en fond, l'application en frames).
6. Un `StepSink` vide quand aucun module ne fournit de documents, pour que `BoundaryInput` se
   construise toujours.
7. Les arguments communs d'édition `expect_revision` et `expect_objects` : propres à `scene.*`, ou
   généraux pour toute commande `edit` (proposé : généraux).

### Ce que ce design fournit à `commandes.md`

`UndoEntry` et la pile par document ; l'édition pure qui sert le plan d'un essai à blanc ; les formes
textuelles d'`ObjectRef` ; la règle de la source d'identifiants ; les commandes `scene.*` et
`history.*`.

### Attendu de `frame.md`

1. Un **crochet de service** pour la scène (par la façade, comme `ServiceHooks`) : au point de service
   d'une piste, appeler `SceneSession::apply_pending(track, &mut World, budget)` quand la scène a
   annoncé du travail (une lecture atomique sinon).
2. **Créer une piste** avec un monde neuf à l'ouverture d'un document (`into: new_track`), et la
   retirer à sa fermeture si elle a été créée pour lui.
3. Confirmer : la frontière de commandes donne `&mut World` de la piste à `EditCtx` ; une édition faite
   au pas k est visible des systèmes du pas k.

### Ce que ce design fournit à `frame.md`

La place du chargement (tâches de service, application au point de service), sa part dans C-5 (nulle
quand rien ne change), le document de départ d'un rejeu.

### Attendu de `ordonnanceur.md`

1. Des tâches de service `'static` qui possèdent leurs tampons et rendent leurs résultats par une
   file de fin ; des tâches déclarées bloquantes (lecture et écriture de fichiers).
2. L'**annulation** d'un travail de fond : un drapeau lu entre deux blocs.
3. Le nombre de workers de service lisible (pour `scene.load.max_concurrent = auto`) et l'événement
   qui dit qu'il change.

### Ce que ce design fournit à `ordonnanceur.md`

Une charge de service réaliste (décodage, sérialisation) pour ses bancs.

### Attendu de `reglages.md`

1. Valider une table de réglages venue d'un document (`[settings.values]`, `[settings.select]`) et
   rendre, par entrée, une erreur avec sa provenance (document, ligne) ; garder les entrées d'un module
   absent.
2. Échanger la source « scène » à la frontière quand le document racine d'une piste change.
3. Déclarer les réglages de §9 (`scene.*`, `history.*`).

### Ce que ce design fournit à `reglages.md`

La source « scène » (§3.16), les commandes `scene.setting.*`, la règle des documents inclus.

### Attendu des designs à venir

- `assets.md` (P4) : consommer la forme résolue (§3.17) ; remplacer l'index des documents par le
  registre d'assets derrière `DocumentResolver` ; le chargeur cuit ne dépend que du monde.
- `io-et-streaming.md` (P4) : lectures asynchrones derrière la même interface de lecture.
- `monde.md` (P6) : lecture sélective, tranches, document partiel (§3.10).
- `editeur.md` (P3b) : panneaux sur les commandes de §9.
- `application-native.md` (P7) : un jeu livré sans le module `scene`.
- `editeur-complet.md` (P8) : outil de fusion par champ, pilote de fusion pour git.
- `export-web.md` (P8b) : conversion depuis la forme résolue.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

1. **Le document de scène : une partie du moteur que chaque projet choisit, ou une partie toujours
   présente ?**
   (a) **recommandé** — une partie au choix, prise par défaut dans chaque nouveau projet : l'éditeur
   et le jeu en développement l'ont ; un jeu livré, qui lira ses scènes déjà préparées, peut s'en
   passer ; (b) toujours présente.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pendant qu'il développe, et son jeu livré est
   plus léger ; avec (b), le jeu livré emporte de quoi éditer des scènes sans jamais s'en servir.
2. **Une valeur égale à la valeur par défaut : l'écrire dans le fichier, ou la laisser suivre le
   code ?**
   (a) **recommandé** — l'écrire : le fichier dit exactement ce qu'il y a ; si le moteur change un
   défaut, ses scènes ne bougent pas ; ce qui doit être partagé passe par une scène réutilisée ;
   (b) ne pas l'écrire : fichiers plus courts, mais un changement de défaut change toutes ses scènes
   sans qu'il le voie.
   *Pour l'auteur d'un jeu :* avec (a), une scène ouverte dans un an est celle qu'il a laissée.
3. **Quand le jeu charge une grande scène, par défaut :**
   (a) **recommandé** — les objets apparaissent petit à petit, sans à-coup ; (b) tout d'un coup, avec
   une image figée le temps de l'installer (adapté à un écran de chargement).
   *Pour l'auteur d'un jeu :* il peut choisir l'autre par un réglage ; la question porte sur le
   défaut d'un nouveau projet.
4. **Annuler quand une personne et une IA travaillent sur la même scène :**
   (a) **recommandé** — chacun peut annuler une action précise ; si quelqu'un a modifié les mêmes
   choses depuis, l'annulation est refusée avec la liste de ce qui gêne ; (b) une seule pile : le
   dernier changement, quel qu'en soit l'auteur.
   *Pour l'auteur d'un jeu :* avec (a), son assistant IA ne peut pas défaire son travail en défaisant
   le sien.
5. **Deux personnes ou agents qui modifient en même temps :**
   (a) **recommandé** — la dernière modification d'un même champ l'emporte, et celui qui veut être
   sûr de partir du bon état le demande (la commande est alors refusée si la scène a changé entre-
   temps) ; (b) exiger ce contrôle de toute IA.
   *Pour l'auteur d'un jeu :* avec (a), les outils restent simples ; (b) protège plus mais oblige
   chaque IA à relire avant chaque modification.
6. **Les très grandes scènes :**
   (a) **recommandé** — un seul fichier tant que l'auteur ne demande pas de les répartir en plusieurs
   fichiers ; le moteur le lui propose au-delà d'une taille ; (b) répartir automatiquement au-delà
   d'une taille.
   *Pour l'auteur d'un jeu :* avec (a), rien ne bouge dans son dépôt sans qu'il l'ait demandé ; avec
   (b), il n'a rien à faire, mais un enregistrement peut un jour réécrire toute la scène en
   centaines de fichiers.

### Ce qui n'a pas pu être vérifié

- **Aucune vitesse** : ni lecture, ni écriture, ni projection ; tout chiffre de vitesse est une
  proposition ou un seuil, en attente du banc préparatoire et du banc annoncé.
- **La fusion par git** de la forme canonique n'est pas essayée : Q-SC5 la mesure.
- **Ce que garantit une synchronisation de fichier sur le volume de la machine** (si
  `File::sync_all` sur macOS vide le cache du disque, et ce qu'une synchronisation fait des écritures
  d'autres fichiers) : la documentation de la bibliothèque standard ne le dit pas `[à vérifier : dans
  le source de la bibliothèque standard et la documentation d'Apple]` ; Q-SC6 en mesure le coût.
- **Le décodage des valeurs scalaires** par `toml_parser` (son décodeur de chaînes et de nombres) n'a
  été lu que par sa documentation ; l'essai n'a relevé que les événements et leurs empans.
- **Unity** : la perte de surcharges quand la cible est renommée ou déplacée dans la source n'est
  rapportée que par une source tierce ; le design n'en dépend pas.
- **Les tailles d'un objet de jeu dans un jeu Unreal cuit** (spec, `[à vérifier]`) : la comparaison de
  B4 porte sur l'éditeur, comme le relevé de la spec.

## 14. Découpage en lots

Avant le premier lot, l'agent qui conduit le chantier ajoute à `[workspace.dependencies]` du
`Cargo.toml` racine `toml_parser` (1.1.5, sans défaut, `std`) et, si Q-SC4 le retient, `zmij`
(1.0.23) ; `Cargo.lock` se raccorde à la fusion (DEC-082).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 format et migration | `lib.rs` (déclare tous les modules de la crate, un `mod.rs` vide pour ceux des lots suivants), manifeste ; lecteur (événements, découpage en blocs, commentaires, erreurs situées), écrivain canonique, nombres, `RecordSink`, `BlockValue`, pas de migration et leur registre, exemples, `scan_types` | `crates/t3dd_scene/Cargo.toml`, `crates/t3dd_scene/src/lib.rs`, `src/format/**`, `src/migrate/**` | design validé ; lots L1 et L2 de `ecs.md` (réflexion) fusionnés | tests « format » et « migration » de §12 ; banc préparatoire mesuré |
| L2 document et identités | `ObjectRecord`, colonnes typées, blocs gardés, commentaires, révisions ; identités tirées et dérivées, `ObjectRef`, noms et chemins, clés d'ordre ; index des documents | `src/document/**`, `src/identity/**`, `src/index/**` | L1 ; lot L3 de `ecs.md` (colonnes, `insert_reflected`) | tests « identités » et « inconnues » |
| L3 compositions | instances, surcharges, variantes, inclusions, cycles, résolution, forme résolue | `src/compose/**` | L2 | tests « compositions » |
| L4 projection et chargement | cibles, cartes, projection initiale et incrémentale, groupes, travail de fond, tranches au point de service, annulation d'un chargement, mode jeu, retrait | `src/project/**`, `src/load/**` | L2 (L3 pour les instances) ; lot L5 de `ecs.md` (`SpawnBatch`) ; tâches de service de `ordonnanceur.md` ; crochet de service de `frame.md` | tests « projection » ; C-2 au repos |
| L5 éditions et historique | `Edit`, `plan`, `ChangeSet`, inverses, `UndoEntry` de scène, révisions et attentes, gestes, annulation précise ; la pile générique si elle va dans `t3dd_command` | `src/edit/**` ; et `crates/t3dd_command/src/history/**` si l'accord le prévoit (ce dossier n'appartient alors à aucun lot de `commandes.md`, dont le lot qui possède `lib.rs` crée le `mod.rs` vide) | L2 ; lots de `commandes.md` qui livrent `StepSink` | tests « annulation et clients », test de propriété |
| L6 enregistrement | instantanés par page, sérialisation en tâches, écriture sûre, tranches, `save_as`, fichier changé sur le disque | `src/save/**` | L1, L2 | B7 ; tests d'aller-retour |
| L7 commandes, réglages, module, exemple | commandes de §9, sujets, codes, réglages déclarés, descripteur de module, crochet de service, scène de l'exemple et son script | `src/commands/**`, `src/settings/**`, `src/module.rs`, `examples/p1-simulation/scenes/**`, `examples/p1-simulation/src/scene_demo/**`, `docs/manual/scene-format.md` (référence du format, en anglais) | L3, L4, L5, L6 ; `reglages.md` et `commandes.md` livrés ; l'exemple créé par le design qui le porte | parité (C-8), couverture (C-9), critère de fin de P1 « une scène s'enregistre, se recharge et redonne le même monde » |
| L8 comparaison | `scene.diff`, `scene.projection.diff`, `scene.validate` | `src/diff/**` | L2, L3 | tests de diff |
| L9 banc annoncé | `bench/scene-document` (fiche, commande, résultats), par un agent de mesures | `bench/scene-document/**` | L7 | B1 à B8 publiés |

L2, L6 et L8 peuvent partir en parallèle après L1 (L6 et L8 après L2) ; L3 et L5 après L2 ; L4 après
L2 et L3 ; L7 attend L3 à L6. Aucun fichier n'appartient à deux lots : `lib.rs` est à L1, qui y
déclare tous les modules et crée leurs `mod.rs` vides ; chacun appartient ensuite au lot qui possède
son dossier. Le banc préparatoire `bench/prep-scene-formats` est écrit et mesuré **avant la porte**,
hors de ces lots.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
