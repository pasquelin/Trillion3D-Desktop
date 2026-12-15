# scene — 3. Architecture … 3.10 Plusieurs documents
Index : [scene.md](../scene.md)

## 3. Architecture

### 3.1 La crate et sa place

```text
couche 0  t3dd_base (StableId, IdSource), t3dd_alloc, t3dd_collections (FastMap, ContentHash, NameId),
          t3dd_journal
couche 1  t3dd_reflect (lecteur à événements ReflectReader et parcours d'écriture, sans serde),
          t3dd_ecs (World, CreationBatch, StableIdentity, Name, ParentLink, Placement),
          t3dd_tasks, t3dd_command (StepSink, gestes, historique générique), t3dd_settings,
          t3dd_frame, t3dd_module
          t3dd_scene   le document de scène, module « scene »
                       ← base, alloc, collections, journal, reflect (sans serde), ecs, tasks,
                         command, settings, frame, module ;
                         toml_parser (lecture), toml_writer (clés et textes),
                         ryu (f32 de scène) et zmij (f64), retenus par la règle 4
                         et DEC-221 ; memchr (memmem), retenu par la règle 7
```

Une seule crate, `t3dd_scene`, sans script de build (DEC-094), sans macro procédurale à elle :
les composants sont décrits par `t3dd_reflect`, lus par son lecteur à événements
(`ReflectReader`) et écrits par son parcours (`Reflect::visit`) ; point 6 du tour d'accord, §3.4.
`t3dd_scene` ne dépend pas de `serde` ; les migrations se déclarent par une macro déclarative (§3.5).
L'historique d'annulation n'est pas à elle : la pile générique vit dans `t3dd_command` (point
10), `t3dd_scene` en fournit les pas (§3.14). Ses modules internes suivent les lots (§14) : `state` (les deux
états du module, `EditedDocuments` et `SceneCatalog`, faits de champs dont chaque type vit dans le
module de son lot), `format` (lecture, écriture, forme canonique), `migrate`, `document`, `identity`,
`index` (index des documents du projet), `compose`, `project`, `load`, `save`, `edit`, `diff`,
`commands`, `settings`, et `module.rs` (le descripteur du module).

Une seconde crate n'est pas demandée : séparer « ce qui charge » de « ce qui édite » ne
retirerait rien d'un jeu livré, qui ne lira que des scènes cuites (§3.2), et obligerait les
commandes `scene.*` à vivre dans deux domaines.

### 3.2 Module au choix ou socle (DEC-101)

**Le document de scène est un module, pas le socle**, pris par défaut dans chaque nouveau
projet : décidé par le mainteneur (question 1 de §13, DEC-108 ; point 11 du tour d'accord : les
sept designs l'écrivent ainsi ; `core.md` §3.2 l'avait accepté sous cette réserve, `1d68a3f`).
La raison : le socle est
ce sans quoi « un projet n'a ni monde, ni boucle, ni pilotage ». Un projet sans document de
scène a tout cela : il crée ses entités par code ou par commandes `entity.*`, et, à partir de P4,
il charge des scènes **cuites** par le chargeur d'assets, qui ne dépend que du monde
(`CreationBatch`, index des identités stables). Le document, son format source, sa migration, son
annulation et ses commandes d'édition ne servent qu'à qui **édite** ou lit des sources.

| | |
|---|---|
| Identifiant du module | `scene` ; domaine possédé : `scene`. Le domaine `history` est au socle (`t3dd_command`, point 10 du tour d'accord) ; sans le module, il n'a simplement aucun document de scène à servir |
| Hôtes | `editor`, `tool`, `game`, et depuis DEC-136 `server` : un serveur de simulation (P9b) charge les mêmes niveaux que ses clients (§3.18) |
| Actif par défaut dans un nouveau projet | **oui** : chaque projet édite et charge ses scènes en développement ; l'exemple `p1-simulation` en dépend |
| État initial | allumé en développement ; dans un jeu livré, voir ci-dessous |
| Dépend de | le socle seul |
| Ce qui se passe quand le projet ne le prend pas | ses commandes n'existent pas (`module_absent` : « les commandes `scene.*` viennent du module `scene` ») ; un `ObjectRef` en forme de chemin rend `module_absent`, les deux autres formes marchent (index du monde) ; la source « scène » des réglages reste vide ; les scènes cuites (P4) se chargent quand même |
| Pris mais éteint | aucun document ouvert, aucune tâche, aucune mémoire hors du code ; ses commandes rendent `module_off`. L'éteindre est refusé tant qu'un document a des changements non enregistrés (`command.unavailable`, avec la commande qui enregistre) : le refus est tenu par l'hôte des modules, qui lit `unsaved_work` du module puis, à l'acte, `close_edits` (`core.md` amendement 25 points 271 et 274 ; amendement 22 point 11), y compris pour un document ouvert dans une autre piste ; de même une `cascade` qui l'éteindrait et `module.reopen` ; les entités déjà projetées restent dans le monde : elles appartiennent au monde |
| Pris, allumé, sans commande | **rien** : aucun système dans le graphe de frame, aucune tâche, aucune lecture à chaque frame. Le module ne travaille qu'à la réception d'une commande, dans le lot de service d'une piste quand une projection attend (§3.15), et dans ses travaux de chargement et d'enregistrement |

**Un jeu livré.** À partir de P4, ses scènes sont cuites : il n'a pas besoin du module, et le
profil de livraison de P7 ne devrait pas le lier. Le moyen est celui de `core.md` §3.2 :
`project.module.add {"name": "scene", "only_in": "development"}` le range dans l'option
`t3dd-development` du jeu, qu'une livraison n'active jamais (la commande de livraison est à
`application-native.md`, P7) ; ce design n'en dépend pas en P1.
Un jeu qui charge des niveaux écrits par ses joueurs en source (mods) le prend dans son profil de
livraison. Avant P4, aucun jeu n'est livré.

### 3.3 Le document est la vérité : ce qui vit où

**Le contrat.** Le document est ce que l'auteur a écrit ; le monde de l'ECS en est une
**projection**, qu'on peut jeter et refaire. Quatre garanties en découlent, chacune avec son
test :

| Garantie | Ce qui la tient | Test |
|----------|-----------------|------|
| Le monde se refait à l'identique depuis le document | la projection est une fonction du document (§3.11) | `reproject_gives_same_content` : projeter, vider le monde, reprojeter ; empreintes `content` de `ecs.md` égales |
| La simulation n'écrit jamais le document | le document n'a qu'un chemin d'écriture : les commandes `scene.*` (§3.14) ; aucun système n'y a accès | lecture de code ; test `systems_cannot_reach_document` : le document est rangé dans le monde de sa piste d'édition comme une ressource **privée** du module (§3.15) ; son type n'est pas exporté, donc aucun système d'un autre module ne peut déclarer d'accès à lui, et le module `scene` ne déclare aucun système |
| Tout l'état écrit par l'auteur se lit sans faire tourner le monde | les lectures `scene.*` lisent le document | `scene_reads_without_world` (hôte outil, aucune piste) |
| Enregistrer écrit le document, pas le monde | `scene.save` sérialise le document ; ce qui vient du monde y entre seulement par `scene.world.import` (§3.11) | `simulation_changes_not_saved` |

**Ce qui vit où, selon ce qu'on fait.** Le choix structurant (point 1 du brief) : seul celui qui
édite paie le document.

| Situation | Ouverture | Ce qui vit en mémoire | Ce qui n'y vit pas |
|-----------|-----------|------------------------|--------------------|
| L'éditeur, un outil, un agent qui édite | `scene.open {mode: "edit"}` | le **document** (enregistrements, colonnes typées, blocs inconnus, surcharges, commentaires) et son historique, dans le monde de sa **piste d'édition** (§3.15) ; une carte de projection dans chaque monde cible (8 octets par objet et par monde) ; les mondes projetés | le texte du fichier |
| Un jeu en développement (l'exemple, une partie lancée par l'outil) | `scene.open {mode: "play"}` | **rien du document** une fois chargé : le décodage remplit directement les lots de création de l'ECS ; il reste un petit état de scène chargée (identifiant, nombre d'entités, réglages de scène, erreurs) | le document, l'historique, les blocs inconnus (signalés, puis oubliés : rien ne sera réécrit) |
| Un jeu livré (P7, scènes cuites de P4) | chargeur de `assets.md` | le monde seul | le module `scene` |

**Ce que cela coûte, et comment on le saura** (`bench/scene-document`, banc annoncé, §12) :

| Coût | En édition | En jeu | Mesure |
|------|-----------|--------|--------|
| mémoire par objet | document (≈ 84 octets d'enregistrement + 32 d'index + la taille des valeurs, §6) **plus** la projection dans le monde | la projection seule ; `StableIdentity` (16 octets) et son entrée d'index gardés par défaut (`scene.play.stable_ids`) | B4 |
| une édition d'un champ | changer la valeur dans le document, calculer et garder l'inverse, projeter une valeur : O(taille du champ) | sans objet | B5, B6 |
| une ouverture | décoder, bâtir le document, projeter : environ deux copies des valeurs, la seconde par colonnes | décoder, projeter : une copie | B1, B2 |
| un enregistrement | sérialiser les tranches modifiées seulement, hors de la frame | sans objet | B7 |
| rien ne change | **zéro** | zéro | B8 ; test `idle_scene_costs_nothing` |

### 3.4 Le format source

**Choix : du TOML (lu en 1.1, écrit en 1.0 depuis la seconde passe), sous une forme canonique
que le moteur écrit toujours de la même façon.** Le choix est pesé sur les trois critères de DEC-102 au §10 ; la mesure le confirme
(banc préparatoire `prep-scene-formats`, règles 1 et 2, §12) : `toml_parser` lit la forme du
moteur à 163 Mo/s sur un thread, en ne prenant que 1,04 fois la taille du fichier en mémoire,
texte compris ; JSON Lines, 2,8 fois plus rapide en débit (3,1 en temps), ne couvre pas ce que la scène demande (commentaires, fichier écrit à la main, fusion ligne à ligne : règle 2, DEC-102), et la lecture TOML tient son budget absolu. Il **partage** le choix de `reglages.md` (§3.11 de ce design-là) : même famille de fichiers
pour tout ce que l'auteur écrit, mêmes outils (coloration, validation), et la table des réglages
de scène a la forme d'un fichier de réglages (§3.16). Il y ajoute ce qu'une grosse scène exige :
lecture en flux sans arbre, découpage en blocs lus en parallèle, écriture canonique.

**Écrire du TOML 1.0, lire le 1.1** (seconde passe, DEC-154, T-DOC-6). TOML 1.1 est neuf (publié en
décembre 2025) et tous les outils ne le lisent pas encore ; `etude-p1-commandes-reglages-scene.md`
§2.7 n'a rien trouvé pour Taplo, l'affichage de GitHub ni certains analyseurs. Le **lecteur**
accepte tout TOML 1.1 valide ; l'**écrivain** n'écrit que du TOML **1.0** valide : aucune table en
ligne sur plusieurs lignes, aucune virgule finale dans une table en ligne, aucun des deux nouveaux
échappements (`\e`, `\xHH` : l'écrivain écrit `\u001B`), aucune heure sans secondes. Une scène que
le moteur a écrite s'ouvre donc dans tout outil TOML. Deux preuves, de deux joueurs différents :
- **dans `cargo test`, sans Python** (scene-L1) : `writer_emits_no_toml_1_1_construct` (la grammaire
  de sortie de l'écrivain, éprouvée sur des valeurs tirées au hasard de chaque genre) et
  `golden_files_are_writer_output` (chaque fichier d'or, relu puis réécrit, redonne les mêmes octets :
  les fichiers d'or **sont** des sorties de l'écrivain) ; le test de la crate ne dépend d'aucun outil
  hors de Rust ;
- **dans l'étape `toml-1-0` de `tools/check.sh` et de la CI** (lot `core-LT7`, `workspace.md` §14),
  hors de `cargo test` : les fichiers d'or et tout fichier TOML écrit par le moteur dans le dépôt sont
  lus par un **lecteur indépendant**, le module `tomllib` de Python 3.11 à 3.14, qui lit le TOML 1.0.0
  selon sa documentation (à partir de 3.15, il lit le 1.1.0 : la version est épinglée dans l'étape,
  qui échoue en le disant si elle ne la trouve pas). Comme le test Rust prouve que les fichiers d'or
  sont des sorties de l'écrivain, l'étape couvre l'écrivain. Python n'est qu'un outil de contrôle,
  jamais lié (DEC-189 : `tomllib` retenu comme lecteur de contrôle, avec notre propre contrôle de
  l'écrivain).

**Un fichier, en entier :**

```toml
#:schema ../.t3dd/schema/scene.schema.json
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[include]]
document = "77aa00bb11cc22dd-0000000000000003"
path = "scenes/terrain.scene.toml"

# A crate on the floor
[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25]   # metres
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[object."anim.curve@3"]
rate = "24000/1001"             # time in whole ticks of this rate, never a float
kind = "hermite"
keys = [
  { t = 0, v = 1.0 },
  { t = 24024, v = 0.1 },
]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Tower A"
instance_of = { document = "291f00000000beef-0000000000000001", path = "scenes/props/tower.scene.toml" }
variant = "ruined"

[[object.override]]
target = "291f00000000beef-0000000000000003"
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
| **Objets dans l'ordre de la hiérarchie** : un parent avant ses enfants, les frères dans l'ordre de leur clé `order` (à clé égale, par identifiant), les racines de même ; un objet dont le parent n'est pas dans le document se range comme une racine ; dans une disposition en tranches, chaque tranche garde ce même ordre, restreint à ses objets. Composants triés par nom stable de type ; champs dans l'ordre de déclaration du type ; surcharges triées par (cible, type, champ) | l'ordre ne dépend que du contenu, pas de l'ordre des éditions : un objet inchangé s'écrit à l'identique ; deux auteurs qui ajoutent des objets sous des parents différents écrivent à des endroits différents (§3.8). **Mesuré** (Q-SC5, règle 5, §12) : 50 essais en conflit sur 1 000 (5,0 %, intervalle à 95 % : 3,8 à 6,5 %) dans cet ordre, contre 194 (19,4 %) triés par identifiant et 1 000 dans l'ordre de création. Un parent écrit avant ses enfants est aussi l'ordre où le chargement les crée. Déplacer un objet dans la hiérarchie déplace son bloc dans le fichier : un retrait et un ajout dans le diff |
| **Un champ par ligne** ; une liste de valeurs composées : un élément par ligne, virgule finale | un changement de champ est un changement d'une ligne ; ajouter un élément en fin de liste ne touche pas la ligne d'avant |
| **L'ordre des frères est une clé par enfant** (`order`), pas une liste d'enfants dans le parent | deux auteurs qui ajoutent chacun un enfant au même parent ne touchent pas la même ligne (indexation fractionnaire, §3.8) |
| **La version du type est sur chaque bloc** (`@N`), pas dans une table d'en-tête | un document fusionné dont une moitié a été migrée et l'autre non reste exact : chaque bloc dit sa version ; aucune ligne que tous les auteurs touchent |
| Nombres flottants : l'écriture la plus courte qui se relit **au bit près dans le type du champ** (un `f32` s'écrit comme un `f32`), toujours avec une partie décimale ou un exposant ; `inf`, `-inf`, `-0.0` gardés ; un NaN s'écrit `nan` et perd sa charge (signalé à l'écriture) | sans perte, stable d'une écriture à l'autre, d'une machine à l'autre. **Formateurs, un par type, chacun là où il est le plus rapide** (règle 4, §12 ; DEC-221, qui combine les deux, DEC-130) : **`ryu` pour les `f32`** (25,3 contre 27,6 ns pour `zmij` et 55,9 pour la bibliothèque standard, au-delà du bruit), **`zmij` pour les `f64`** (25,2 contre 28,9 ns pour `ryu` et 68,9 pour la bibliothèque standard) ; 10⁷ valeurs par type relues au bit près par les deux ; fichier de 10⁶ objets écrit en 0,82 s avec `zmij` seul (0,81 s avec `ryu` seul, dans le bruit) au lieu de 1,30 s avec la bibliothèque standard. Les deux donnent les mêmes chiffres (l'écriture la plus courte est unique) ; l'écrivain canonique fixe lui-même la **forme** (partie décimale, seuil de l'exposant, `e` minuscule), pour que le texte d'un nombre ne dépende pas du formateur (test `float_text_shape_same_for_both_formatters`, L1). Comme tous les formateurs mesurés, ils écrivent un NaN `NaN`, qui n'est pas du TOML : l'écrivain écrit lui-même `nan` |
| Entiers en décimal ; un `u64` au-delà de `i64::MAX` en texte décimal (TOML n'a que des entiers signés de 64 bits) | sans perte ; le type du champ est connu de la réflexion |
| Textes : chaînes TOML échappées ; un texte qui contient des fins de ligne en chaîne multiligne | lisible, comparable ligne à ligne |
| Identifiants, références d'entité : texte `"<16 hex>-<16 hex>"` (§3.8) ; lien vers un objet d'un autre document : `{ document = "…", object = "…" }` | lisible, cherchable, trié |
| Énumérations : une variante sans donnée en texte (`"dynamic"`) ; avec données, en table en ligne (`{ capsule = { radius = 0.4, height = 1.8 } }`) | un nom, pas un rang : réordonner les variantes ne change pas le sens |
| `Option` : la clé absente signifie « aucune valeur » ; toute autre clé est écrite, même égale au défaut (§3.7) | TOML n'a pas de valeur nulle ; l'absence d'un champ non optionnel reçoit le défaut **en le disant** (`scene.field_filled`, §3.5), puis la valeur est écrite au prochain enregistrement |
| Extension `.scene.toml` ; encodage UTF-8, fins de ligne `\n` | un seul format sur les trois systèmes |
| **TOML 1.0 à l'écriture** (seconde passe) : rien de ce que 1.1 ajoute | tout outil TOML ouvre le fichier (ci-dessus) |
| **Une directive `#:schema` en première ligne** (seconde passe, T-REG-4), chemin relatif au fichier vers le schéma des composants écrit dans le projet (`scene.schema.generate`, §3.19) ; réglage `scene.file.schema_directive` | coloration, complétion et erreurs dans tout éditeur de TOML qui lit la directive (Tombi : https://tombi-toml.github.io/tombi/docs/json-schema, lu par l'étude) ; un commentaire pour les autres |
| **Le temps d'une courbe ou d'une piste en entiers** (ticks) d'une cadence rationnelle écrite à côté (`rate = "24000/1001"`, forme textuelle de `Rate`, `core.md`), jamais en flottant (seconde passe, DEC-181, §3.20) | aucune dérive ; 23,976 et 29,97 images par seconde exacts |
| **Une référence d'asset est une identité** de 32 chiffres hexadécimaux minuscules (`AssetId(u128)` de `t3dd_base`, `core.md` §3.3 ; genre `asset_ref`, `ecs.md` §3.3), **jamais un chemin** (DEC-145, §3.9) | renommer ou déplacer un asset ne casse aucune scène |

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
d'un million d'objets en 256 tranches fait des fichiers de l'ordre du mégaoctet (mesuré, Q-SC7 :
602,6 Mo pour 10⁶ objets du jeu du banc, soit environ 2,4 Mo par tranche, calculé), que git et un éditeur
de texte supportent ;
un enregistrement ne réécrit que les tranches modifiées. Un fichier par objet (un million de
fichiers) est écarté (§11). Changer le nombre de tranches réécrit toutes les tranches : c'est une
commande explicite, jamais un effet de bord.

**La lecture : un seul lecteur de valeurs, une couche de syntaxe à elle** (§3.12 ; point 6 du
tour d'accord). Trois étages, dont un seul est propre à la scène :

| Étage | Qui le fournit | Ce qu'il fait |
|-------|----------------|---------------|
| analyseur de base | `toml_parser` 1.1.5, **le même** que celui sur lequel `toml_edit` 0.25.19 est construit (vérifié par la résolution de ses dépendances le 2026-11-17) : la scène et les réglages lisent donc le TOML avec un seul analyseur, aux mêmes règles et aux mêmes positions d'erreur | événements (ouverture de table, clé, valeur, commentaire), chacun avec son empan, sans arbre |
| couche de syntaxe | **la scène** : un lecteur de blocs (`[[object]]`, `[object."<type>@<version>"]`, surcharges) qui traduit les événements de `toml_parser` en **événements de valeur** de `t3dd_reflect` (`ValueEvent` : table, clé, liste, scalaire avec son genre et son empan), **une table de composant** à la fois | découpe en blocs, rattache les commentaires, reconnaît les en-têtes, décode les scalaires (`toml_parser` les décode), pousse les événements de chaque table de composant au lecteur de valeurs |
| lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect` (`ecs.md` §3.14), un lecteur à événements **sans `serde`** : le même que celui des réglages (nourri par l'arbre de `toml_edit`) et des commandes (nourri par `serde_json` au travers d'un adaptateur) | construit la valeur depuis le défaut du type, la remplit champ par champ en une passe, vérifie genres et bornes, rend les erreurs avec le chemin du champ, la plage et l'empan ; un champ inconnu est rendu au **réceptacle** de la scène (mode « garder ») avec son chemin et l'empan de toute sa valeur (§3.6) |

**Pourquoi la scène ne lit pas par `toml_edit` comme les réglages.** `toml_edit` bâtit un
document qui garde toute la forme : c'est ce qu'il faut pour un fichier de réglages, petit, écrit à
la main, où une écriture ne doit changer qu'une ligne. Pour une scène, ce document coûterait
plusieurs fois la taille du fichier en mémoire, et la scène n'en a pas besoin (mesuré, Q-SC3, sur
un fichier de 10⁶ objets de 602,6 Mo : l'arbre de `toml` prend 35,7 fois la taille du fichier ;
`toml_parser` qui lexe tout le document d'un coup, 10,0 fois ; `toml_parser` bloc par bloc,
1,04 fois, texte du fichier compris) : son
écrivain est canonique, il réécrit, il ne retouche pas. Deux couches au-dessus du même
analyseur, donc, chacune à la taille de son fichier.

**Les champs inconnus gardés tels quels.** Quand `ReflectReader` rencontre un champ inconnu en mode
« garder », il saute sa valeur et rend au réceptacle de la scène (`UnknownSink`) le chemin du champ
et l'**empan de toute la valeur** ; la scène découpe ce texte dans son tampon et le garde, l'écrivain
le remet à l'identique (accepté par `ecs.md` §13, `5734fe3`).

**Les blocs anciens** passent d'abord par un arbre de valeurs (`BlockValue`, §3.5), y subissent
leurs pas de migration, puis sont présentés au même `ReflectReader` par un parcours de cet arbre qui
émet les mêmes événements (les empans d'origine sont gardés pour les erreurs). Seuls les blocs à
migrer paient cet arbre.

**Pourquoi des événements et pas `serde`.** `toml_parser` pousse des événements avec leurs empans,
sans arbre ni `serde` ; les donner directement à `ReflectReader` évite une couche de traduction et
toute dépendance de la scène à `serde` (tranché par `ecs.md` §3.14 après le tour d'accord).

**En parallèle, et toujours bloc par bloc.** Le fichier est d'abord découpé en blocs (les lignes
qui commencent par `[[object]]`, avec les commentaires qui les précèdent), par une recherche
vectorisée (`memchr::memmem`, retenue par la règle 7 : 34,6 ms au lieu de 283 ms pour 10⁶ objets),
puis les blocs sont lus en travaux de fond découpés en pas (§3.12), par tranches de
`scene.load.chunk_bytes`. **Un document n'est jamais lexé d'un seul coup**, même petit ou sur un
seul thread : `toml_parser` lexe tout ce qu'on lui donne avant de l'analyser, et la mesure montre
ce que cela coûte (10,0 fois la taille du fichier, contre 1,04 fois bloc par bloc). `toml_parser`,
avec son option `simd` (règle 7), est le seul lecteur : il tient le seuil de la règle 1 (163 Mo/s
dans la forme du moteur, seuil 150), aucun lecteur à nous n'est écrit.

**Une erreur se lit** : fichier, ligne, colonne (calculées depuis l'empan, seulement quand il y a
une erreur), identifiant de l'objet s'il est connu, type et champ, code stable et raison ; un
marqueur de conflit de fusion laissé dans le fichier (`<<<<<<<`) a son propre message. Une erreur
dans un bloc n'empêche pas les autres de se lire (§3.12).

**L'écriture** est canonique et déterministe : mêmes données, mêmes octets, quel que soit l'ordre
des éditions, la machine ou le nombre de workers. Les valeurs passent par **le parcours de la
réflexion** de `t3dd_reflect` (`Reflect::visit`, champ par champ dans l'ordre de déclaration, avec
les noms stables), vers un visiteur de la scène (`ValueVisitor`) qui pose la forme canonique (un champ par ligne, un élément de liste composée par ligne,
nombres de §3.4) ; les clés et les textes sont échappés par `toml_writer` 1.2.0, celui que
`toml` et `toml_edit` emploient (même échappement que les réglages). Elle se fait en travaux de
fond sur un instantané (§3.13).

### 3.5 Versions et migration

**Deux niveaux de version.**

| Version | Où | Qui la pose | Ce qu'elle couvre |
|---------|----|-------------|-------------------|
| du **format** | `format = "t3dd.scene.v1"` en tête | ce design | la grammaire du fichier : clés de l'en-tête, forme des blocs, des surcharges, des inclusions |
| du **type** | `@N` sur chaque bloc de composant | l'auteur du type (`#[reflect(version = N)]`, `ecs.md` §3.14) | le **sens** des champs d'un type et le **genre** des champs existants ; un champ ajouté ou retiré ne la change pas (ci-dessous, « Ce qui demande une version ») |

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

**Ce qui demande une version, et ce qui n'en demande pas.** L'auteur d'un jeu ajoute des champs à
ses composants plusieurs fois par jour en mettant son jeu au point. Lui demander à chaque fois une
version, un pas et son exemple serait le prix de la règle des valeurs gravées (§3.7) ; ce design
le retire, sans retirer la règle : **seul ce que la lecture ne peut pas deviner demande une
version**.

| Changement d'un type | Version et pas ? | Ce que fait la lecture d'un bloc ancien | Signalé | Gestes de l'auteur (première passe → maintenant) |
|----------------------|:---:|------------------------------------------|---------|-------------------------------|
| **ajouter un champ** (avec son défaut, comme tout champ) | non | le champ absent reçoit le **défaut actuel du type**, le bloc est noté « rempli » ; l'enregistrement suivant **écrit** la valeur : elle est alors gravée | `scene.field_filled` (type, champ, valeur prise, nombre de blocs), une fois par document ; `scene.describe` le liste tant que le document n'est pas enregistré | 4 (champ, version, pas, exemple) → **1** (le champ) |
| ajouter un champ `Option` | non | absent = aucune valeur, comme toujours | — | 4 → **1** |
| **retirer un champ** | non | l'ancienne valeur devient un champ inconnu, gardé tel quel et réécrit (§3.6) ; elle ne se perd que par `scene.migrate {drop_unknown_fields}`, l'ancien fichier restant dans les copies de secours (§3.13) | `scene.field_unknown` | 3 → **1** (plus 1, facultatif, pour effacer) |
| ajouter une variante d'énumération | non | rien | — | 4 → **1** |
| renommer un champ, un type, une variante | non | l'alias (`#[reflect(alias)]`) le résout | renommage en attente (`scene.describe`) | 3 → **2** (le nom, l'alias) |
| changer le **genre** d'un champ existant (`f32` devient une énumération), son **unité**, son **sens** ; répartir un composant | **oui** : version et pas, avec son exemple | les pas de migration | pas en attente | 4 → **4**, et c'est voulu : le moteur ne peut pas deviner la conversion |

**Ce que cela garantit encore.** Une valeur que le document a écrite ne change jamais par un
défaut (EX-24 tient). La seule fenêtre où un défaut agit encore sur un document est celle qui va
de l'ajout du champ au premier enregistrement du document par un moteur qui le connaît : si
l'auteur change le défaut **pendant** cette fenêtre, un document pas encore réenregistré prend le
nouveau défaut. Ce n'est jamais silencieux : chaque ouverture le dit (`scene.field_filled`, avec la
valeur prise). Et la fenêtre se ferme par un geste : `scene.migrate {grave_filled: true}` sur le
projet écrit toutes les valeurs remplies ; `scene.validate {deny: ["filled"]}` la fait exiger par
la vérification du projet avant une livraison, et le cook de P4 grave de toute façon (le format cuit
porte toutes les valeurs, §3.17).

**Ce que cela demande à `ecs.md`, et sa réponse.** Son contrôle de compilation (« une empreinte de forme qui
change sans que la version change est refusée », son §3.14) se resserre sur ce qui est dangereux :
il refuse un champ **existant** (par son nom ou un alias) dont le **genre** change sans que la
version change ; un champ ajouté ou retiré passe sans version. **Accepté** (`ecs.md` §3.14 et §13,
`5734fe3`).

Pourquoi pas les deux autres formes proposées : un pas **écrit par l'outil** à partir de la
différence de forme écrirait du Rust dans le code de l'auteur et monterait une version à chaque
champ (des centaines de versions et de pas par type en un projet) ; un état « en mise au point »
pendant lequel le défaut est pris, refusé à la livraison, ne fait que **reporter** les quatre
gestes au moment de livrer, où ils s'accumulent. Les deux sont en §11.

### 3.6 Ce que le code ne connaît pas

| Donnée | Gardée | Projetée | Éditable | Signalée |
|--------|--------|----------|----------|----------|
| composant d'un **module absent** (le préfixe `module.` du nom stable désigne un module de l'annuaire que le projet ne prend pas) | le bloc, **octet pour octet**, commentaires compris | non : le monde ne stocke pas ce qu'il ne connaît pas (`ecs.md` §3.2) | non (lecture seule) ; supprimer l'objet le supprime avec lui | `scene.module_missing {document, module, types, count}`, une fois par document et par module (`core.md` §3.10) ; `project.module.suggest` le liste |
| composant d'un module **inconnu de l'annuaire** (moteur plus récent, module d'un tiers) | idem | non | non | `scene.type_unknown` |
| type **retiré** par un module présent (déclaré retiré, ou simplement absent) | idem | non | non, sauf le retirer (`scene.component.remove`) | `scene.type_retired`, avec la raison si le module l'a déclarée ; dans un document ouvert, `scene.component.remove` le retire comme un pas annulable ; sur des fichiers, `scene.migrate {drop_retired}` le retire (`persist` : l'ancien fichier reste dans les copies de secours, §3.13) |
| **champ inconnu** d'un type connu | la ligne, rattachée au bloc, réécrite après les champs connus dans son ordre d'origine | le reste du composant oui | le reste oui | `scene.field_unknown` |
| **valeur invalide** (hors bornes, mauvais genre ; un champ absent, lui, est rempli par son défaut, §3.5) | le bloc tel quel | non (le composant n'est pas projeté, l'objet l'est) | en remplaçant la valeur par commande | `scene.value_invalid` (fichier, ligne, champ, plage admise) |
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
| un champ ajouté au type | les documents anciens reçoivent le défaut à la lecture, puis il est écrit au prochain enregistrement : gravé dès lors (§3.5, « Ce qui demande une version ») | `scene.field_filled` à chaque ouverture tant que le document n'est pas réenregistré ; le diff de l'enregistrement suivant montre le champ ajouté |
| un champ retiré | l'ancienne valeur est gardée comme champ inconnu, réécrite telle quelle | `scene.field_unknown` |

Pourquoi : Unreal, Godot et USD n'écrivent que ce qui diffère d'un défaut ou d'une valeur de
repli ; un changement de défaut change alors en silence tous les documents où la valeur n'était
pas écrite, et un choix de l'auteur égal au défaut n'est pas gardé (`OBJ-F25`, CL-21). Une valeur
qui doit suivre une source commune passe par une **composition** (§3.9), où ce qui suit la
source et ce que l'auteur a fixé sont explicites.

Le prix : un fichier plus long (chaque champ écrit). Le banc préparatoire a mesuré la taille de la
forme entière (Q-SC7 : 602,6 Mo pour 10⁶ objets, 9,8 % de plus que le même contenu en JSON Lines),
pas la part des valeurs égales au défaut, que son jeu de données ne distingue pas : elle se lira
sur `bench/scene-document` (B4). Il est stable, puisque l'écrivain est canonique : écrire tous les
champs n'ajoute aucune ligne de diff aux enregistrements suivants.

### 3.8 Les identités

**L'identité d'un objet est un `StableId` de 128 bits** (`core.md` §3.3), écrite dans son bloc.
Elle ne dépend ni du nom, ni du parent, ni du fichier, ni de la tranche. Deux familles, que l'on
distingue par un bit (le bit de poids fort de la part de session vaut 0 pour une graine tirée ;
tranché au point 13 du tour d'accord, `core.md` l'écrit) :

| Famille | Forme | Qui la crée | Quand |
|---------|-------|-------------|-------|
| **tirée** | 64 bits de graine de session, 64 bits de rang | la source d'identifiants du **contexte de commande** (`commandes.md` §3.8.3) : celle de la session, ou celle du script en cours de rejeu | à la création d'un objet par commande (`scene.object.create`, copie, détachement d'une instance) ; jamais à la lecture, jamais dans une frame |
| **dérivée** | empreinte de 128 bits (BLAKE3 de `core.md`, `ContentHash`) de la chaîne des identifiants d'instance et de l'identifiant d'origine, bit de poids fort à 1 | la projection et la résolution d'une composition (§3.9) | à chaque projection ; jamais écrite dans un fichier source ; même valeur sur toutes les machines, sans échange |

**Pourquoi la graine est celle de la session, pas celle du document.** Deux personnes qui
partent du même commit et créent chacune des objets dans le même document doivent obtenir des
identifiants différents : une graine et un compteur rangés dans le document leur donneraient les
mêmes. La graine de session est tirée par la façade au démarrage (`core.md` ; 63 bits d'entropie
une fois le bit de famille réservé), ou fixée par `id.session_seed` ; deux sessions données ont
une chance sur 2⁶³ de tirer la même graine (et une collision serait détectée, ci-dessous). Rien ne
passe par l'horloge.

**État restaurable, rejeu identique.** Le module ne garde aucune source à lui : il prend
celle que le contexte de commande lui donne (`EditCtx`, accepté par `commandes.md` §3.8.1). Un pas d'annulation garde les identifiants qu'il a tirés ; **refaire** les
réutilise au lieu d'en tirer de neufs. Rejouer un script depuis le même document, avec sa graine
et son rang de départ, redonne les mêmes identifiants (`frame.md` §3.11).

**Formes textuelles** (pour le fichier, les commandes et `ObjectRef`, que `commandes.md` attend) :

| Forme | Exemple | Sens |
|-------|---------|------|
| identifiant stable | `1f2c4a1b7e3d5f60-000000000000002a` | 16 chiffres hexadécimaux minuscules, un tiret, 16 chiffres : 33 caractères, triables comme du texte (point 13 du tour d'accord) |
| chemin | `/Level/Props/Crate` | depuis la racine du document visé (argument `document` ; à défaut, le seul document ouvert en édition sur la piste de l'enveloppe, sinon `scene.document_required`, §9) ; segments séparés par `/` ; `\/` et `\\` échappent un `/` et un `\` dans un nom |
| poignée de session | `17v3` | `EntityHandle` de `ecs.md` ; valable le temps du processus ; périmée, rend `stale_reference` |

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
| deux auteurs ont créé des objets en même temps | git | rien : graines différentes, identifiants différents ; leurs blocs tombent sous leur parent, dans l'ordre de la hiérarchie, en général à des endroits différents du fichier, mais deux objets neufs qui s'insèrent au même endroit (même parent, clés voisines) donnent à git un conflit d'insertion (deux blocs entiers, sans perte, à garder tous les deux) | le plus souvent une fusion propre : mesuré (Q-SC5, règle 5, §12), 950 essais sur 1 000 propres et exacts, 50 en conflit, aucune fusion propre mais fausse ; sinon un conflit d'insertion, que l'ouverture nomme (`scene.parse_failed`) |
| deux auteurs ont changé le même champ du même objet | git, puis le pilote (§3.19) | conflit réel : avec le pilote, le fichier reste **valide**, garde la valeur de « notre » côté et range le conflit dans une table `[[merge_conflict]]` du document (base, nôtre, leur) ; git voit le fichier en conflit tant qu'on ne l'a pas réglé | `scene.conflicts_present` à l'ouverture ; `scene.conflict.list`, `scene.conflict.set` ; sans le pilote, le marqueur de git |
| deux auteurs ont changé **deux champs voisins** du même composant (la position et la rotation d'un même objet) | git, puis **le pilote de fusion du moteur** (DEC-143, §3.19) | git seul voit deux lignes voisines changées et rend un conflit dans 1 000 essais sur 1 000 (Q-SC5, règle 5, §12), bien que les deux changements ne se gênent pas ; le pilote, que `project.vcs.generate` branche dans git, fusionne par identité, composant et champ : les deux changements passent, sans marque | une fusion propre ; sans le pilote (un clone sans le moteur), git retombe sur sa fusion de texte : le marqueur, que `scene.parse_failed` nomme à l'ouverture |
| un même identifiant apparaît deux fois dans un document (copie de texte, fusion mal faite) | à l'ouverture | les deux blocs sont gardés ; le premier est projeté ; les deux sont en lecture seule | `scene.object_id_duplicate` avec les deux lignes ; `scene.identity.set {object, occurrence: 2, new: "draw"}` donne une identité neuve à l'un, comme un pas annulable |
| une référence (parent, champ de genre `entity_ref`, lien vers un autre document, cible de surcharge) désigne un objet absent | à l'ouverture et après chaque édition qui retire un objet | la valeur (l'identifiant) est **gardée** telle quelle ; projetée comme une référence pendante (`EntityHandle` sentinelle qui rend toujours `Stale`, ou `None` pour une `Option`) ; un objet dont le parent manque est projeté à la racine | `scene.reference_dangling` (objet, type, champ, identifiant visé) ; une restauration ou une fusion qui ramène la cible répare le lien sans rien faire |
| un fichier de scène copié à la main (deux documents de même identité, mêmes objets) | index des documents (§3.10) | les deux s'ouvrent ; aucune projection commune ne mélange leurs entités (ci-dessous) | `scene.document_id_duplicate` avec les deux chemins ; `scene.identity.set {document, scope: "document"}` donne au document et à tous ses objets des identités neuves, références internes remappées |
| copie d'objets dans l'éditeur | — | identités neuves tirées ; les références **internes** à la copie sont remappées vers les copies, les références vers l'extérieur restent | EX-28 |

**Identité dans le monde.** Une entité projetée porte `StableIdentity` (`ecs.md` §3.3) : l'identité
de l'objet pour un objet propre au document, l'identité dérivée pour un objet d'instance. Si un
monde reçoit une identité déjà présente (deux copies d'un document chargées ensemble),
la projection ne remplace rien : elle donne à la seconde entité l'identité dérivée de
(chargement, objet) et le signale (`scene.identity_collision`) : l'index rend une erreur au lieu de
remplacer (`IdentityTaken`, `ecs.md` §3.3). L'identité réseau (P9) dérive de `StableIdentity`, donc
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
autres (ouverts en lecture, sans projection propre, comptés) : un niveau qui instancie mille
compositions différentes tient mille documents ouverts. Le catalogue n'a donc **pas de plafond
fixe** : `scene.documents.capacity` est la place réservée à l'allumage du module (aucune
allocation tant qu'elle suffit) ; au-delà, la table **double**, au nœud S2, hors de toute étape, et
c'est dit (`scene.catalog_grown`, avec la nouvelle capacité). La seule limite est
`scene.documents.limit`, une borne de sûreté contre une composition qui s'ouvrirait sans fin : au-delà,
`scene.open` (ou la résolution qui ouvre une source) rend `scene.too_many_documents` avec le compte
et la chaîne qui y mène, et rien n'est ouvert à moitié.

**Trouver un document par son identité.** Un lien (`instance_of`, `[[include]]`, champ de lien vers
un objet d'un autre document) porte l'identité du document **et** un chemin, qui n'est qu'une
indication. La résolution passe par l'**index des documents** du projet (identité → chemin),
bâti par une tâche de service qui lit l'en-tête de chaque fichier `*.scene.toml` sous les dossiers
de `scene.index.roots`, sans lire les objets. Si l'index ne connaît pas l'identité, l'indication
est essayée, et l'en-tête du fichier doit porter la bonne identité. Renommer ou déplacer un
fichier ne casse donc aucun lien (EX-29) et ne laisse aucun objet de redirection (contraire de
`OBJ-F29`, `AST-F6`) ; les indications périmées sont rafraîchies au prochain enregistrement du
document qui les porte. En P4, le registre d'assets remplace cet index derrière la même interface
(`DocumentResolver`) : une exigence transmise à `assets.md` (P4, §13 « Attendu des designs à
venir »), qui n'existe pas encore.

**Trois sortes de liens.**

| Lien | Sens | Projection |
|------|------|------------|
| `[[include]]` | le document en **inclut** un autre : ses objets font partie du même monde, sans transformation ni surcharge ; chacun garde son fichier, son historique, ses auteurs | les objets des deux documents dans le même monde ; les réglages de scène sont ceux du document racine seul (§3.16) |
| `instance_of` | composition (§3.9) | expansion avec identités dérivées |
| champ de lien vers un objet d'un autre document | une donnée de jeu (une porte qui mène au point d'arrivée d'une autre scène) : `ObjectLink { document, object }`, valeur de 32 octets, type de `t3dd_ecs` (module `identity`, genre de réflexion `object_link`, `ecs.md` §3.3) | résolu quand le document visé est chargé (`world.find_stable`) ; sinon état « non chargé » explicite (EX-9 de `core-modele-objet`) |
| **champ de lien vers un asset** (seconde passe, DEC-145, T-IO-3) | un maillage, une matière, un clip : `AssetRef(AssetId)`, 16 octets, genre `asset_ref` (`ecs.md` §3.3) ; le fichier écrit **l'identité de 128 bits, jamais un chemin** ; un chemin trouvé à la place (un fichier écrit à la main) est refusé à l'ouverture (`scene.asset_path_refused`, avec la ligne), gardé tel quel et non projeté ; l'identité vient du fichier d'accompagnement de l'asset, dont la forme est arrêtée avec l'architecte de P4 (`assets.md`, demande écrite au §13 « Attendu des designs à venir ») | la valeur est projetée telle quelle ; la poignée de session (`AssetHandle`) est posée par P4 ; sans registre d'assets (P1), l'asset est « non chargé », dit, jamais une erreur |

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

**Découper par zone avant de découper par hachage** (seconde passe, `etude-equipe.md` §3.5, §4
point 3). Les tranches éparpillent des objets voisins dans 256 fichiers : bon pour la taille et la
vitesse, mauvais pour savoir qui possède quoi (aucune règle de revue par dossier, aucun verrou par
zone). La règle d'usage, écrite dans la page du format (`docs/manual/scene-format.md`) et dans le
message de `scene.file.shard_warn_bytes` : **une scène par zone de travail** (la ville, le donjon,
l'éclairage, les PNJ), assemblées par `[[include]]`, pour le travail humain ; **les tranches pour
les données denses générées**. Deux zones incluses n'ont pas de conflit d'identités : chaque objet
garde son identité tirée, et deux documents de même identité sont signalés (§3.8).

**Pas d'index de cases dans le document** (seconde passe, `etude-pnj-navigation.md` §8). La
perception, l'évitement, la pertinence du réseau et la physique lisent **un seul** index de cases,
qui vit dans le monde : les groupes d'un composant de case que P6 déclare (`ecs.md` §3.19). Le
document n'en écrit aucun : une case se calcule de la position, et la mettre dans le fichier ferait
changer un objet de bloc chaque fois qu'il bouge.

