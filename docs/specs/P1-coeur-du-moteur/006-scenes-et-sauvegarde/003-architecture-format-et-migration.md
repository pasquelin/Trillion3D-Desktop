# scene — 3. Architecture … 3.10 Plusieurs documents (partie 1/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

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
sept designs l'écrivent ainsi ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 l'avait accepté sous cette réserve, `1d68a3f`).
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
| Pris mais éteint | aucun document ouvert, aucune tâche, aucune mémoire hors du code ; ses commandes rendent `module_off`. L'éteindre est refusé tant qu'un document a des changements non enregistrés (`command.unavailable`, avec la commande qui enregistre) : le refus est tenu par l'hôte des modules, qui lit `unsaved_work` du module puis, à l'acte, `close_edits` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 271 et 274 ; `004-monde-entites-et-composants` 22.11), y compris pour un document ouvert dans une autre piste ; de même une `cascade` qui l'éteindrait et `module.reopen` ; les entités déjà projetées restent dans le monde : elles appartiennent au monde |
| Pris, allumé, sans commande | **rien** : aucun système dans le graphe de frame, aucune tâche, aucune lecture à chaque frame. Le module ne travaille qu'à la réception d'une commande, dans le lot de service d'une piste quand une projection attend (§3.15), et dans ses travaux de chargement et d'enregistrement |

**Un jeu livré.** À partir de P4, ses scènes sont cuites : il n'a pas besoin du module, et le
profil de livraison de P7 ne devrait pas le lier. Le moyen est celui de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 :
`project.module.add {"name": "scene", "only_in": "development"}` le range dans l'option
`t3dd-development` du jeu, qu'une livraison n'active jamais (la commande de livraison est à
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`, P7) ; ce design n'en dépend pas en P1.
Un jeu qui charge des niveaux écrits par ses joueurs en source (mods) le prend dans son profil de
livraison. Avant P4, aucun jeu n'est livré.

**Précision A3.3.** module `scene` : `initial-state = { development = "on", shipped = "on" }` (un jeu livré qui garde le module, un jeu à mods, s'en sert) ; ni `default-only-in`, ni `provides`, ni `platforms`

**Précision A10.4.** tant que `StorageBackend` n'est pas à `t3dd_command`, l'index lit les fichiers par un trait `DocumentFiles` que l'hôte fournit ; il passe à `StorageBackend` au lot qui le branche

### 3.3 Le document est la vérité : ce qui vit où

**Le contrat.** Le document est ce que l'auteur a écrit ; le monde de l'ECS en est une
**projection**, qu'on peut jeter et refaire. Quatre garanties en découlent, chacune avec son
test :

| Garantie | Ce qui la tient | Test |
|----------|-----------------|------|
| Le monde se refait à l'identique depuis le document | la projection est une fonction du document (§3.11) | `reproject_gives_same_content` : projeter, vider le monde, reprojeter ; empreintes `content` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` égales |
| La simulation n'écrit jamais le document | le document n'a qu'un chemin d'écriture : les commandes `scene.*` (§3.14) ; aucun système n'y a accès | lecture de code ; test `systems_cannot_reach_document` : le document est rangé dans le monde de sa piste d'édition comme une ressource **privée** du module (§3.15) ; son type n'est pas exporté, donc aucun système d'un autre module ne peut déclarer d'accès à lui, et le module `scene` ne déclare aucun système |
| Tout l'état écrit par l'auteur se lit sans faire tourner le monde | les lectures `scene.*` lisent le document | `scene_reads_without_world` (hôte outil, aucune piste) |
| Enregistrer écrit le document, pas le monde | `scene.save` sérialise le document ; ce qui vient du monde y entre seulement par `scene.world.import` (§3.11) | `simulation_changes_not_saved` |

**Ce qui vit où, selon ce qu'on fait.** Le choix structurant (point 1 du brief) : seul celui qui
édite paie le document.

| Situation | Ouverture | Ce qui vit en mémoire | Ce qui n'y vit pas |
|-----------|-----------|------------------------|--------------------|
| L'éditeur, un outil, un agent qui édite | `scene.open {mode: "edit"}` | le **document** (enregistrements, colonnes typées, blocs inconnus, surcharges, commentaires) et son historique, dans le monde de sa **piste d'édition** (§3.15) ; une carte de projection dans chaque monde cible (8 octets par objet et par monde) ; les mondes projetés | le texte du fichier |
| Un jeu en développement (l'exemple, une partie lancée par l'outil) | `scene.open {mode: "play"}` | **rien du document** une fois chargé : le décodage remplit directement les lots de création de l'ECS ; il reste un petit état de scène chargée (identifiant, nombre d'entités, réglages de scène, erreurs) | le document, l'historique, les blocs inconnus (signalés, puis oubliés : rien ne sera réécrit) |
| Un jeu livré (P7, scènes cuites de P4) | chargeur de `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` | le monde seul | le module `scene` |

**Ce que cela coûte, et comment on le saura** (`bench/scene-document`, banc annoncé, §12) :

| Coût | En édition | En jeu | Mesure |
|------|-----------|--------|--------|
| mémoire par objet | document (≈ 84 octets d'enregistrement + 32 d'index + la taille des valeurs, §6) **plus** la projection dans le monde | la projection seule ; `StableIdentity` (16 octets) et son entrée d'index gardés par défaut (`scene.play.stable_ids`) | B4 |
| une édition d'un champ | changer la valeur dans le document, calculer et garder l'inverse, projeter une valeur : O(taille du champ) | sans objet | B5, B6 |
| une ouverture | décoder, bâtir le document, projeter : environ deux copies des valeurs, la seconde par colonnes | décoder, projeter : une copie | B1, B2 |
| un enregistrement | sérialiser les tranches modifiées seulement, hors de la frame | sans objet | B7 |
| rien ne change | **zéro** | zéro | B8 ; test `idle_scene_costs_nothing` |

**Précision A10.7.** un objet sans nom apparaît dans un chemin lisible par son identité ; le chemin stable d'un élément d'écran s'écrit « identité du document/identité/… » ; quand aucune clé d'ordre ne tient entre deux frères, la nouvelle est égale à la suivante et l'identité départage

### 3.4 Le format source

**Choix : du TOML (lu en 1.1, écrit en 1.0 depuis la seconde passe), sous une forme canonique
que le moteur écrit toujours de la même façon.** Le choix est pesé sur les trois critères de DEC-102 au §10 ; la mesure le confirme
(banc préparatoire `prep-scene-formats`, règles 1 et 2, §12) : `toml_parser` lit la forme du
moteur à 163 Mo/s sur un thread, en ne prenant que 1,04 fois la taille du fichier en mémoire,
texte compris ; JSON Lines, 2,8 fois plus rapide en débit (3,1 en temps), ne couvre pas ce que la scène demande (commentaires, fichier écrit à la main, fusion ligne à ligne : règle 2, DEC-102), et la lecture TOML tient son budget absolu. Il **partage** le choix de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§3.11 de ce design-là) : même famille de fichiers
pour tout ce que l'auteur écrit, mêmes outils (coloration, validation), et la table des réglages
de scène a la forme d'un fichier de réglages (§3.16). Il y ajoute ce qu'une grosse scène exige :
lecture en flux sans arbre, découpage en blocs lus en parallèle, écriture canonique.

**Écrire du TOML 1.0, lire le 1.1** (seconde passe, DEC-154, T-DOC-6). TOML 1.1 est neuf (publié en
décembre 2025) et tous les outils ne le lisent pas encore : nous n'avons
rien trouvé pour Taplo, l'affichage de GitHub ni certains analyseurs. Le **lecteur**
accepte tout TOML 1.1 valide ; l'**écrivain** n'écrit que du TOML **1.0** valide : aucune table en
ligne sur plusieurs lignes, aucune virgule finale dans une table en ligne, aucun des deux nouveaux
échappements (`\e`, `\xHH` : l'écrivain écrit `\u001B`), aucune heure sans secondes. Une scène que
le moteur a écrite s'ouvre donc dans tout outil TOML. Deux preuves, de deux joueurs différents :
- **dans `cargo test`, sans Python** (scene-L1) : `writer_emits_no_toml_1_1_construct` (la grammaire
  de sortie de l'écrivain, éprouvée sur des valeurs tirées au hasard de chaque genre) et
  `golden_files_are_writer_output` (chaque fichier d'or, relu puis réécrit, redonne les mêmes octets :
  les fichiers d'or **sont** des sorties de l'écrivain) ; le test de la crate ne dépend d'aucun outil
  hors de Rust ;
- **dans l'étape `toml-1-0` de `tools/check.sh` et de la CI** (lot `core-LT7`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14),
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
| **Une directive `#:schema` en première ligne** (seconde passe, T-REG-4), chemin relatif au fichier vers le schéma des composants écrit dans le projet (`scene.schema.generate`, §3.19) ; réglage `scene.file.schema_directive` | coloration, complétion et erreurs dans tout éditeur de TOML qui lit la directive (Tombi : https://tombi-toml.github.io/tombi/docs/json-schema) ; un commentaire pour les autres |
| **Le temps d'une courbe ou d'une piste en entiers** (ticks) d'une cadence rationnelle écrite à côté (`rate = "24000/1001"`, forme textuelle de `Rate`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), jamais en flottant (seconde passe, DEC-181, §3.20) | aucune dérive ; 23,976 et 29,97 images par seconde exacts |
| **Une référence d'asset est une identité** de 32 chiffres hexadécimaux minuscules (`AssetId(u128)` de `t3dd_base`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.3 ; genre `asset_ref`, `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.3), **jamais un chemin** (DEC-145, §3.9) | renommer ou déplacer un asset ne casse aucune scène |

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
hiérarchie ou dans le monde ne change pas son fichier (contraire de `OBJ-R30`, CL-29). Une scène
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
| lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14), un lecteur à événements **sans `serde`** : le même que celui des réglages (nourri par l'arbre de `toml_edit`) et des commandes (nourri par `serde_json` au travers d'un adaptateur) | construit la valeur depuis le défaut du type, la remplit champ par champ en une passe, vérifie genres et bornes, rend les erreurs avec le chemin du champ, la plage et l'empan ; un champ inconnu est rendu au **réceptacle** de la scène (mode « garder ») avec son chemin et l'empan de toute sa valeur (§3.6) |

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
le remet à l'identique (accepté par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §13, `5734fe3`).

**Les blocs anciens** passent d'abord par un arbre de valeurs (`BlockValue`, §3.5), y subissent
leurs pas de migration, puis sont présentés au même `ReflectReader` par un parcours de cet arbre qui
émet les mêmes événements (les empans d'origine sont gardés pour les erreurs). Seuls les blocs à
migrer paient cet arbre.

**Pourquoi des événements et pas `serde`.** `toml_parser` pousse des événements avec leurs empans,
sans arbre ni `serde` ; les donner directement à `ReflectReader` évite une couche de traduction et
toute dépendance de la scène à `serde` (tranché par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14 après le tour d'accord).

**En parallèle, et toujours bloc par bloc.** Le fichier est d'abord découpé en blocs (les lignes
qui commencent par `[[object]]`, avec les commentaires qui les précèdent), par une recherche
vectorisée (`memchr::memmem`, retenue par la règle 7, §12),
puis les blocs sont lus en travaux de fond découpés en pas (§3.12), par tranches de
`scene.load.chunk_bytes`. **Un document n'est jamais lexé d'un seul coup**, même petit ou sur un
seul thread : `toml_parser` lexe tout ce qu'on lui donne avant de l'analyser, et la mesure montre
ce que cela coûte (10,0 fois la taille du fichier, contre 1,04 fois bloc par bloc). `toml_parser`,
avec son option `simd` (règle 7), est le seul lecteur : il tient le seuil de la règle 1 (163 Mo/s
dans la forme du moteur, seuil 150), aucun lecteur à nous n'est écrit.

**Le découpage suit les textes.** Une ligne `[[object]]` ouvre un bloc, sauf à l'intérieur d'un
texte sur plusieurs lignes (`"""` ou `'''`). Le découpage suit ces textes en une seule marche vers
l'avant. Les lignes d'un tel texte ne sont jamais des commentaires du bloc suivant. Un texte qu'aucun
délimiteur ne ferme ne cache rien : le fichier se découpe comme s'il n'était pas là, et seul son bloc
est illisible. Quand un texte plus bas porte le même délimiteur, le texte oublié se ferme là, comme
le veut TOML : les objets entre les deux font partie de son bloc. Ce bloc illisible est signalé avec
sa ligne et gardé octet pour octet ; l'enregistrement le réécrit tel quel. Un bloc gardé qui laisse
un texte ouvert s'écrit à la fin de son fichier : un texte écrit plus tard ne peut pas le fermer.

Dans une scène en tranches, chaque fichier se découpe seul. Un texte oublié dans une tranche
n'atteint jamais la tranche suivante. Ce qu'une tranche porte hors de tout objet (blocs illisibles,
commentaires de la fin) reste dans cette tranche. Un bloc illisible est signalé avec le rang de sa
tranche et sa ligne dans ce fichier. Un texte écrit avant le premier objet d'une tranche (une marque
de fusion, une ligne cassée) est gardé et signalé de la même façon.

Une personne peut écrire un objet dans un autre fichier que sa tranche. L'objet se lit, et le
prochain enregistrement écrit les deux tranches : l'objet est une seule fois sur le disque. Les tables
qui finissent une tranche passent alors dans le fichier du document, une seule fois. Un bloc
illisible placé après un objet du fichier du document part avec lui dans la tranche de l'objet. Après
un objet d'une autre tranche, il reste dans la tranche où il a été lu.
Un bloc qui laisse un texte ouvert reste dans son fichier tant que le nombre de tranches ne change
pas : ailleurs, il fermerait le texte ouvert d'un autre bloc, ou l'inverse. Quand la scène passe en un
seul fichier ou en moins de tranches, deux de ces blocs peuvent se retrouver dans un même fichier. Si
l'un ferme le texte de l'autre, l'enregistrement est refusé avant le premier octet
(`scene.value_unwritable`). L'erreur donne la tranche et la ligne des deux blocs.

Un bloc illisible suit son objet, jamais un autre. Quand son objet a disparu, il ne suit personne,
même si un autre objet prend l'identité du disparu : nouvelle identité d'un objet ou de tout le
document, enregistrement sous un autre nom. L'annulation rend l'état d'avant. Les commentaires qui
finissent un fichier, sous une ligne vide, sont au fichier et non à son dernier bloc illisible.

Un commentaire collé sous un bloc illisible reste au bloc quand une ligne vide, ou la fin du fichier,
le sépare de la suite. Sans ligne vide, il est à l'objet ou à la table du dessous. L'enregistrement met toujours une ligne
vide entre deux blocs : il n'ajoute rien à un fichier que personne n'a changé.

Un bloc illisible s'arrête avant les tables qui finissent le fichier, même dans un fichier écrit avant
cette règle. Ce que l'enregistrement peut écrire sous un bloc illisible :

| Ce qui suit le bloc | Ce que fait la lecture |
|---------------------|------------------------|
| `[[merge_conflict]]` | Elle lit le conflit et le garde à la fin du fichier du document. |
| un autre bloc illisible | Elle le garde à part : il ouvre toujours par `[[object]]`. |
| un objet | Elle le lit : il ouvre par `[[object]]`. |
| les commentaires de la fin | Ils sont au fichier. |
| les tables de l'en-tête (`[settings.<nom>]`, `[[include]]`, `[[variant]]`, `[[override]]`, `[[removed]]`, une table inconnue) | L'enregistrement les écrit avant les objets, jamais sous un bloc. |

Une personne peut ouvrir un objet autrement que l'enregistrement : ligne en retrait, espaces entre les
crochets, nom entre guillemets. Une seule coupe reconnaît toutes ces formes (`object_line`). Elle
sépare cet objet de ses voisins partout : dans l'en-tête, après un autre objet, sous un bloc illisible,
au début d'une tranche. Il suit alors les mêmes règles que les autres. Dans un texte de plusieurs
lignes, une telle ligne n'ouvre aucun objet. Dans un tableau, `[["object"]]` est une valeur : une
virgule ou la fin du tableau la suit, et elle n'ouvre aucun objet.

Une personne peut écrire une table de l'en-tête après un objet. La lecture la signale avec sa ligne et
garde son texte sous un `[[object]]` illisible ; elle ne s'applique pas. Sous un bloc illisible, elle
reste dans le texte de ce bloc.

« Revenir au fichier » compare ce que les fichiers portent hors de tout objet, dans l'ordre où
l'enregistrement l'écrit. Un document enregistré n'annonce donc aucune différence, même quand les
objets suivis ont changé de place. Un bloc illisible changé ne marque pas l'objet qu'il suit.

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

**Précision A5.3.** `RecordSink` a des méthodes par défaut `header`, `unknown_field`, `field_filled`, `comment` ; `ObjectHead.syntax: &SourceTree` (surcharges, pistes, `meta`, commentaires des clés) ; `KeptReason::MigrationFailed`

**Précision A5.4.** `inf` et `-inf` d'un champ flottant de composant sont gardés et relus (pas seulement au niveau de la syntaxe) : le lecteur de valeurs de la réflexion les accepte (`004-monde-entites-et-composants` 17.1) ; `nan` reste refusé

**Précision A5.7.** choix d'écriture : les changements d'un delta de cellule s'écrivent en tables `[[override]]` ; les références d'entités passent par un crochet `EntityIds` (L4 fournit les poignées ; `NoEntities` les refuse) ; une table d'en-tête après les objets, ou un objet après `[[merge_conflict]]`, est une erreur de grammaire ; un commentaire dans une valeur sur plusieurs lignes passe au champ suivant, ou reste au champ de cette valeur quand c'est le dernier de sa table ; un commentaire dans la valeur d'un champ inconnu reste dans le texte gardé de cette valeur, écrit une seule fois ; si ce champ inconnu est à l'intérieur d'un champ connu, ses commentaires vont à ce champ connu ou au suivant, comme ceux de toute valeur ; un commentaire de fin de ligne placé après une valeur reste au bout de la ligne de son champ, et celui de l'intérieur de cette valeur passe sur les lignes d'avant ce champ ; une table ouverte par une clé pointée ou par une ligne d'en-tête, puis écrite sur une ligne, garde tous ses commentaires : le premier de fin de ligne reste au bout de cette ligne, les autres passent avant ; un texte dont une ligne commence par `[` ou par `#` (espaces de tête compris) s'écrit sur une ligne ; un commentaire de fin a une espace avant `#` ; dans le chemin lent (blocs de forme rare), un bloc gardé en plusieurs tables garde ses tables et tous ses commentaires ; un bloc qu'un pas de migration a changé s'écrit en texte canonique

**Précision A6.2.** une table du format écrite sous une autre forme que la sienne est refusée par une erreur de grammaire (`[include]` au lieu de `[[include]]`, de même `override`, `removed`, `variant.override` ; `[[settings]]`) ; les formes en ligne (`object = [{…}]`, `include = [{…}]`, `settings = {…}`) sont lues comme les tables

**Précision A6.6.** `TreeWriter::write_objects(tree, out)` écrit tout ; `write_shards(tree, outs: &mut [String])` calcule l'ordre une fois et répartit les objets par tranche ; `SyntaxEvent::DottedTable` (une clé pointée rouvre sa table) ; `MigrationError::NotAnInteger` et `ChainMissing` (code `scene.migration_failed`) ; un second bloc du même type est gardé en `KeptReason::ParseFailed` ; `[object.override]` et `[object.track]` en table simple sont refusés comme les autres tables du format

**Précision A6.7.** `RecordReader::read_head(text, blocks, context, sink, report)` lit aussi les objets écrits en ligne dans l'en-tête et les passe à `sink.object` ; `write_shards` rend `Result<(), SceneError>` et refuse un nombre de tranches hors des puissances de deux de 2 à 65 536 (`Unwritable::ShardCount`), bornes de `scene.file.default_shard_count`, les mêmes à la lecture ; un champ mis de côté par une migration garde son chemin ; un double de type n'est jamais migré ; les deux chemins de lecture placent un commentaire au même endroit

**Précision A7.1.** un commentaire placé dans la dernière valeur d'un bloc suivi d'un bloc gardé va au dernier champ du composant précédent, sur les deux chemins de lecture ; le commentaire d'un champ d'une sous-table ou d'une clé pointée va au champ du haut

**Précision A7.3.** un objet écrit en ligne dans l'en-tête et gardé (invalide) l'est sous la forme d'un bloc `[[object]]` en texte canonique

**Précision A8.5.** les commentaires dans la valeur d'un champ inconnu, et ceux autour d'une liste de tables d'un composant, sont gardés sur les deux chemins de lecture ; un objet en ligne gardé dont les commentaires ne peuvent pas suivre le signale

**Précision A9.1.** un champ inconnu n'est rendu par le texte du fichier que si sa valeur est écrite sur place (ni table ouverte par un en-tête, ni table faite de clés pointées) ; sinon, texte canonique

**Précision A9.2.** « un pas a pu changer le texte » se juge par bloc : une étape de bloc ne marque que son bloc ; seule une étape d'objet marque tout l'objet

**Précision A9.4.** le signal d'un objet en ligne gardé (A8.5) couvre ses commentaires depuis la fin de l'objet précédent (ou l'ouverture de la liste) jusqu'au début du suivant (ou la fin de la liste) ; le message dit d'écrire l'objet en bloc `[[object]]` pour les garder

**Précision A11.2.** un champ inconnu imbriqué est remis dans sa valeur par l'arbre de valeurs de L1 (`ValueTree`), sans second lecteur de texte

**Précision A11.7.** un bloc libre (objet aux clés illisibles) est réécrit à sa place, après l'objet qui le précédait : ouvrir puis enregistrer sans changement rend les mêmes octets

**Un nom qui n'est pas un texte** (`name = 5`) se réécrit tel quel ; il ne nomme pas l'objet.

**Précision A26.2.** **`Document::set_component` refuse une valeur trop profonde**, avant tout changement (`reflect.path_too_long`, `DocumentError::Ecs`) : elle lit une fois les références de la valeur reçue (`read_named`), puis verse dans l'index des référents les identités que cette lecture a rencontrées (`put_component`), sans second parcours. Toute valeur d'un document y est ainsi entrée par une marche qui l'a prise : lue d'un texte par chemins, ou contrôlée ici ; et le gel refuse un type dont une référence est hors d'atteinte d'un chemin par la seule forme de ses types (`004-monde-entites-et-composants` (g)). Essai : `set_component_refuses_a_value_deeper_than_a_path`

**Précision A26.3.** (**corrige** `005-projection-chargement-et-enregistrement.md` A25.3, « `References::renumber` et l'aide `renumber` ne rendent plus de `Result` ») **l'aide `renumber` rend de nouveau un `Result`**, le refus de profondeur de l'ECS ; `References::renumber` n'en rend pas : elle passe par `renumber_held`. **Les marches internes sur les valeurs que tient un document** (l'index des référents, les références pendantes, la suppression et sa restauration, la compaction des identités, la copie d'un composant, la compaction des valeurs décodées) passent par `walk::each_held_handle` et `walk::renumber_held` : leur refus ne peut venir (A26.2) ; s'il venait, `walk::unexpected_refusal` l'écrit au journal comme un défaut interne, ligne d'erreur `scene.internal_fault` sur le canal `scene`, dans tout build, et `debug_assert!` l'arrête dans les builds avec assertions. Le canal `scene` n'est pas encore déclaré par le module : il prend le niveau des canaux inconnus (noté pour `scene-L7`)

**Précision A26.4.** **`Document::retarget_references` est de nouveau « tout ou rien » avec le refus** (ce que `005-projection-chargement-et-enregistrement.md` A25.3 annonçait) : avant d'écrire, elle lit, avec des verdicts neufs, chaque valeur qu'elle changerait (`read_references_of`) ; le premier refus rend l'erreur, rien n'est écrit, son tampon rendu sur toute sortie ; ensuite, chaque écriture passe par `unexpected_refusal`, son refus ne pouvant venir. Essai : `a_retargeting_reads_every_value_before_it_writes_one` (une valeur trop profonde posée entre deux valeurs qui nomment la même cible : refusée, les deux autres inchangées)

**Précision A28.13.** **Les tranches** (`src/save/shards.rs`) : le nombre de tranches est lu dans la clé `shards` de l'en-tête ; le fichier d'une tranche est `objects/<xx>.toml` à côté de `scene.toml`, en chiffres hexadécimaux minuscules, deux au moins, plus si le nombre l'exige. Une tranche est sale sans rien sérialiser : un objet changé depuis la révision enregistrée y porte une révision plus récente, et l'empreinte des identités de ses objets (dans l'ordre des enregistrements) dit qu'un objet y est entré ou en est sorti ; `SavedState::opened_in_shards` les garde à l'ouverture, `record` après chaque enregistrement. La tranche de chaque objet est calculée une fois par enregistrement (`ShardLayout` : la tranche de chaque enregistrement et l'empreinte des identités de chaque tranche), pour les tranches sales et pour l'écrivain ; l'écrivain reçoit un filtre par enregistrement (`DocumentWriter::write_tree_of(document, Some(filtre), arbre)`) et ne construit l'arbre que pour les objets des tranches sales — un bloc gardé hors objet qui suit un objet laissé de côté reste avec lui dans sa tranche, jamais déplacé vers l'en-tête — puis `TreeWriter::write_shards_of_part` écrit leurs textes ; le refus d'un tableau trop long ne marche que ces objets-là, et saute une colonne dont le type ne peut porter aucun tableau au-delà de la borne. L'en-tête est **toujours lu** sur le disque, à part des tranches et nommé comme tel (`header_file`, en dernier dans le lot) : un en-tête qu'un autre outil a changé refuse l'enregistrement comme une tranche, sauf `overwrite` ; il est écrit sauf quand le disque porte déjà son texte — son texte a changé, il a disparu, ou l'écrasement passe sur un en-tête différent —, si bien que l'empreinte gardée (`FileStamp`) dit toujours le disque (`files::on_disk` : absent, déjà écrit, autre, changé). Un objet dont l'indication de chemin a été rafraîchie salit sa tranche. Essais `save_writes_only_dirty_shards` (premier enregistrement : toutes les tranches et l'en-tête, l'en-tête en dernier ; un objet changé : sa tranche seule, identique à ce que l'écrivain donne pour le document entier ; propre : rien), `a_shard_written_alone_keeps_the_order_of_the_whole_document` (l'ordre d'une tranche compte les parents laissés dans une tranche propre : `TreeWriter::write_shards_of_part`, le seul chemin d'un enregistrement). Quand un parent change de place dans une autre tranche, une tranche propre garde son ordre d'avant jusqu'à son prochain enregistrement ; la relecture donne le même document, car l'ordre vient des clés des objets et non de leur place dans le fichier. Autre essai : `a_block_that_changes_place_alone_is_written` (un bloc illisible qui change d'objet suivi, ou lu dans aucune tranche, salit la tranche où il s'écrit), `a_loose_block_stays_in_its_clean_shard`, `a_header_changed_on_disk_refuses_a_save_in_shards`, `an_overwrite_writes_again_a_header_another_tool_changed`, `a_header_gone_is_written_again`

**Précision A28.18.** **Les réglages `scene.file.*`, l'avertissement de taille et la lecture d'un document en tranches.** `SceneFileSettings` (`src/settings/save.rs`, domaine `scene.file`) : `default_shard_count` (256, bornes `SHARD_COUNT_MIN..=SHARD_COUNT_MAX` du format, nommées dans l'attribut comme le veut `004-identites-compositions-et-documents.md` A19.2 ; lecteur `SceneFileSettings::shard_count(requested)`, qui refuse ce qui n'est pas une puissance de deux du format, `scene.value_unwritable`, et que `scene.layout.set` de `scene-L7` emploie) et `shard_warn_bytes` (8 Mio, 64 Kio à 1 Gio ; lu par `SaveLimits::warn_bytes`, et dit par `Saved::oversized` : chaque fichier écrit au-delà, et sa taille, le fichier écrit quand même). Montrés dans l'éditeur : `passed_sets` les prend par `SceneSaveSettingSets::SETS` ; `declared-names.txt` gagne les deux noms. Lecture : `shard_count_in(header)` trouve la fin de l'en-tête sur les octets (la ligne du premier objet), ne vérifie l'UTF-8 que de ce préfixe et le lit seul par le lecteur de syntaxe (la même réponse que `shard_count_of(document)` : `1_024` vaut `1024`) : un fichier d'un seul document coûte son en-tête, pas sa taille ; `read_shards` met bout à bout l'en-tête et chaque tranche, dans leur ordre, en lisant, et garde où chaque tranche commence (`SceneText`) ; chaque tranche se découpe et se lit seule, la lecture revérifiant la clé ; la place dite d'une erreur porte la tranche (`SourceSpot::shard`) et la ligne dans son fichier ; `SavedState::opened_in_shards` et `ShardStamp::of_files` gardent ce qui dit ensuite une tranche sale, y compris quand seuls ses textes hors de tout objet changent. **Reste** : la lecture par tranche en travaux de fond découpés en pas (§3.12) ; aujourd'hui, la borne de lecture de 4 Gio vaut pour le document entier. Exception de fichier : `src/format/syntax/mod.rs`, la ligne qui rend `is_shard_count`, `SHARD_COUNT_MIN` et `SHARD_COUNT_MAX` visibles dans la crate (sous l'option `engine`). `default_shard_count` est refusé dès qu'il est posé s'il n'est pas une puissance de deux (contrôle de l'ensemble, `file_settings_valid`). Essais `a_document_in_shards_reads_back`, `a_file_past_the_warning_size_is_said`, `a_count_of_shards_is_a_power_of_two_of_the_format`, `the_default_count_of_shards_is_a_power_of_two`, `the_count_of_shards_is_read_as_toml`, `a_text_left_open_in_a_shard_takes_no_object_of_the_next`, `a_broken_block_first_in_its_shard_stays_there`, `a_broken_block_of_a_shard_is_said_at_its_line_of_its_file`, `a_block_that_leaves_a_text_open_ends_its_file`, `a_text_before_the_first_object_of_a_shard_stays_in_it`, `a_shard_of_comments_alone_keeps_them`, `an_object_written_in_another_file_is_never_lost`, `the_tables_that_end_a_shard_file_are_written_once`, `a_text_outside_any_object_changed_alone_makes_its_shard_dirty`, `whatever_a_shard_file_holds_is_on_the_disk_once`, `what_the_header_of_a_document_in_shards_holds_is_saved_once`, `a_block_whose_object_is_gone_stays_in_its_shard`, `blocks_whose_objects_changed_place_are_said_as_their_files_hold_them`, `blocks_of_one_file_whose_objects_changed_place_are_said_as_the_file_holds_them`, `the_comment_that_ends_a_file_is_not_its_last_block_s`, `a_block_whose_object_is_gone_follows_none_of_the_whole_document_renamed`, `a_block_whose_object_is_gone_follows_none_of_a_copy_renewed`, `the_tables_that_end_a_file_are_read_after_an_unreadable_block`, `the_comment_under_an_unreadable_block_stays_with_it`, `a_table_of_the_header_after_an_object_is_kept`, `a_return_to_a_file_without_objects_holds_its_last_comments_once`, `an_unreadable_object_of_a_block_of_several_keeps_its_comments`, `objects_opened_by_hand_lose_nothing_beside_an_unreadable_one`, `an_object_opened_by_hand_is_read_under_a_block_that_is_not_toml`, `a_line_inside_a_list_opens_no_object`, `two_texts_left_open_are_refused_in_one_file`, `a_comment_inside_the_last_list_stays_to_its_field`, `a_last_line_under_a_blank_one_is_no_comment`, `a_kept_block_of_several_tables_keeps_its_comments`, `every_comment_is_kept_whatever_the_form_of_the_file`, `whatever_a_scene_mixes_is_saved_then_read_the_same` (6 000 scènes tirées, toujours les mêmes : plusieurs enregistrements, annuler et rétablir, fins de ligne de Windows, passage d'un fichier à des tranches, retour, autre nombre de tranches, tableaux de tableaux, commentaires dans un tableau, textes ouverts du même délimiteur)

### 3.5 Versions et migration

**Deux niveaux de version.**

| Version | Où | Qui la pose | Ce qu'elle couvre |
|---------|----|-------------|-------------------|
| du **format** | `format = "t3dd.scene.v1"` en tête | ce design | la grammaire du fichier : clés de l'en-tête, forme des blocs, des surcharges, des inclusions |
| du **type** | `@N` sur chaque bloc de composant | l'auteur du type (`#[reflect(version = N)]`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) | le **sens** des champs d'un type et le **genre** des champs existants ; un champ ajouté ou retiré ne la change pas (ci-dessous, « Ce qui demande une version ») |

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
l'ancien type, et sans branche dans la lecture du type actuel (contraire de `OBJ-R26`).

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

Règle : un domaine plus récent ne fait pas refuser le document entier (`OBJ-R27`) ; seul le
bloc est refusé, et il n'est jamais détruit.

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

**Ce que cela demande à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, et sa réponse.** Son contrôle de compilation (« une empreinte de forme qui
change sans que la version change est refusée », son §3.14) se resserre sur ce qui est dangereux :
il refuse un champ **existant** (par son nom ou un alias) dont le **genre** change sans que la
version change ; un champ ajouté ou retiré passe sans version. **Accepté** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14 et §13,
`5734fe3`).

Pourquoi pas les deux autres formes proposées : un pas **écrit par l'outil** à partir de la
différence de forme écrirait du Rust dans le code de l'auteur et monterait une version à chaque
champ (des centaines de versions et de pas par type en un projet) ; un état « en mise au point »
pendant lequel le défaut est pris, refusé à la livraison, ne fait que **reporter** les quatre
gestes au moment de livrer, où ils s'accumulent. Les deux sont en §11.

**Précision A6.3.** un objet dont l'en-tête est invalide (`id`, `parent`, `instance_of`) est gardé en entier, composants compris, et signalé

**Précision A6.4.** une faute dans `load` est signalée (pas `Eager` en silence) ; deux blocs du même type dans un objet (ancien et nouveau nom) : le second est gardé et signalé ; un bloc qu'un pas d'objet ne migre pas est gardé (`MigrationMissing`)

**Précision A6.5.** `ScaleNumber` garde un entier quand le champ en était un, et refuse un résultat non entier

**Précision A7.2.** un champ mis de côté dont une étape suivante remplace, retire, copie ou renomme la table qui le contient est rattaché au bloc (jamais perdu, jamais copié comme un vrai champ) ; une étape qui crée ou renomme un champ vers le nom d'un champ mis de côté échoue (le bloc est gardé, `MigrationFailed`)

**Précision A7.4.** `MigrationError::NameSetAside` (code `scene.migration_failed`) : le refus d'un nom mis de côté est noté dans l'arbre et fait échouer le pas qui l'a demandé (les `set_*` ne rendent rien)

**Précision A8.4.** un champ mis de côté rattrapé à la racine d'un bloc dont la racine porte déjà ce nom fait échouer le pas (`NameSetAside`, bloc gardé `MigrationFailed`)

**Précision A9.3.** le contrôle de nom d'un champ mis de côté rattrapé (A8.4) ignore la table qu'on retire et le champ qui part sous un autre nom (`rename` vers un champ existant), et se refait après chaque opération qui crée ou renomme un champ de la racine (`rename`, `slot`, `set_value`, `copy`) : deux champs ne partagent jamais un nom après le pas

**Précision A21.12.** (même conformité ; **tranche** la contradiction entre A11.1 et le §3.5) **Un bloc gardé en lecture seule n'est jamais remplacé en silence : l'édition est refusée.** L'A11.1 (remplacer par commande la valeur d'un composant retire les blocs gardés du même nom) vaut pour un bloc gardé à cause d'une valeur invalide (`scene.value_invalid`) et pour les champs inconnus rangés dans l'ancienne valeur. Un bloc gardé **en lecture seule** (§3.5 : plus récent que le code, ou plus ancien sans pas de migration) fait refuser `scene.component.set`, `scene.component.add` et `scene.component.remove` sur ce type de cet objet : `scene.component_read_only`, avec la raison, la version lue et celle du code. Refuser plutôt que dire et garder : écrire notre valeur laisserait deux versions d'un même composant sur l'objet, et l'enregistrement suivant perdrait sans un mot la donnée d'un coéquipier qui a un moteur plus récent ; le §3.5 promet ce bloc « en lecture seule ». Retirer l'objet entier (`scene.object.destroy`) reste permis, explicite et annulable : son plan nomme les blocs en lecture seule qui partent avec lui. **Essais** `edit_refused_on_newer_block`, `edit_refused_on_block_without_migration`, `destroy_lists_read_only_blocks`. **Lot** : **`scene-L5`** (le plan des éditions) ; le code d'erreur, déclaré par `scene-L7`

### 3.6 Ce que le code ne connaît pas

| Donnée | Gardée | Projetée | Éditable | Signalée |
|--------|--------|----------|----------|----------|
| composant d'un **module absent** (le préfixe `module.` du nom stable désigne un module de l'annuaire que le projet ne prend pas) | le bloc, **octet pour octet**, commentaires compris | non : le monde ne stocke pas ce qu'il ne connaît pas (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.2) | non (lecture seule) ; supprimer l'objet le supprime avec lui | `scene.module_missing {document, module, types, count}`, une fois par document et par module (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.10) ; `project.module.suggest` le liste |
| composant d'un module **inconnu de l'annuaire** (moteur plus récent, module d'un tiers) | idem | non | non | `scene.type_unknown` |
| type **retiré** par un module présent (déclaré retiré, ou simplement absent) | idem | non | non, sauf le retirer (`scene.component.remove`) | `scene.type_retired`, avec la raison si le module l'a déclarée ; dans un document ouvert, `scene.component.remove` le retire comme un pas annulable ; sur des fichiers, `scene.migrate {drop_retired}` le retire (`persist` : l'ancien fichier reste dans les copies de secours, §3.13) |
| **champ inconnu** d'un type connu | la ligne, rattachée au bloc, réécrite après les champs connus dans son ordre d'origine | le reste du composant oui | le reste oui | `scene.field_unknown` |
| **valeur invalide** (hors bornes, mauvais genre ; un champ absent, lui, est rempli par son défaut, §3.5) | le bloc tel quel | non (le composant n'est pas projeté, l'objet l'est) | en remplaçant la valeur par commande | `scene.value_invalid` (fichier, ligne, champ, plage admise) |
| réglage de scène d'un module absent | la ligne de la table | non | non | `scene.setting_unknown` (§3.16) |

**Quand le module revient** (le projet le reprend et reconstruit) : à la prochaine ouverture,
les blocs gardés sont relus avec leur type, les migrations s'appliquent, et ils sont projetés
comme les autres. Rien n'a été perdu entre-temps, même si le document a été édité et enregistré
plusieurs fois sans le module. Un module pris mais éteint, lui, a ses types déclarés : ses
composants sont connus, gardés dans le document et dans le monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.2, rôle
`authored`).

**En mode jeu**, rien n'est gardé (rien ne sera réécrit) : les mêmes signalements partent, une
fois par scène chargée.

**Précision A11.1.** remplacer par commande la valeur d'un composant retire les blocs gardés du même nom stable (une valeur invalide corrigée ne revient pas à la réouverture) et les champs inconnus rangés à l'intérieur de l'ancienne valeur ; le pas d'annulation les rend

**Précision A13.2.** rien de ce que le document retire ne se perd : `remove_subtree` rend un `Removed` qui porte tout (valeurs, blocs gardés, champs inconnus, commentaires, pistes, `meta`, clé de source, parent écrit, place dans l'ordre) ; `set_component` rend aussi les blocs gardés et champs inconnus qu'il retire ; L2 livre `restore_subtree(Removed)` et `restore_component(Replaced)`, que l'annulation de L5 appelle (`src/document/**` reste à L2), le retrait d'un bloc gardé par son nom (§3.6) et la liste des références laissées pendantes par un retrait (§9) ; propriété : retirer puis remettre redonne le document octet pour octet

**Précision A14.1.** le document lit et écrit les clés de composition d'un objet : lectures publiques de `instance_of`, `variant`, `load` et des surcharges ; `Document::set_instance`, `set_override`, `remove_override`, qui rendent ce qu'ils retirent dans un tampon de l'appelant (forme de `Replaced`) et ont leur remise ; écrits par `scene-L3` dans `src/document/**` (exception à la propriété de L2, déjà fusionné) ; le détachement s'applique et s'annule dans L3 (critère « annulable » tenu)

**Précision A14.4.** forme d'une surcharge : `value` (un champ), `add` (la table du composant entier), `remove = true` (un composant ou un objet) ; `parent` déplace un objet de la composition sous un autre objet de la même instance (`004-identites-compositions-et-documents.md` A21.1, DEC-264) ; un objet ajouté sous un objet d'une composition est un objet du document de l'instance dont le parent est l'identité dérivée ; le chemin d'un champ surchargé ne traverse que structures et tuples (sinon la surcharge est orpheline)

**Précision A14.6.** sous une instance, les racines de la composition passent d'abord, puis les enfants propres de l'instance ; une référence vers un objet d'un document inclus garde son identité d'origine

**Précision A28.14.** **Le tableau de 17 textes lu en `ValueInvalid`** (relevé au premier tour) : non reproduit, la cause n'est pas dans la lecture. Relu dans le texte d'essai, un tableau de 2, 16, 17 et 40 textes se lit en composant (aucun bloc gardé), et l'enregistrement le refuse au-delà de la borne comme la même valeur posée par une édition : le refus du premier tour venait du texte d'essai d'alors, pas de `scene-L1` ni de `scene-L2` ; rien n'y est corrigé. Essai `a_long_list_read_from_text_is_a_component`

### 3.7 Les valeurs sont gravées, pas héritées

**Règle.** Le fichier écrit **tous** les champs enregistrés (`saved`) des composants de rôle
`authored`, même ceux qui valent le défaut du type. Le défaut d'un type ne sert qu'à **créer**
un composant (`scene.component.add` sans valeur) ; ensuite la valeur est celle du document.

| Ce qui change | Effet sur les documents existants | Ce que voit l'auteur |
|---------------|-----------------------------------|----------------------|
| le défaut d'un champ dans le code | **aucun** : la valeur écrite reste | rien à voir : le sens n'a pas changé (EX-24) |
| un champ ajouté au type | les documents anciens reçoivent le défaut à la lecture, puis il est écrit au prochain enregistrement : gravé dès lors (§3.5, « Ce qui demande une version ») | `scene.field_filled` à chaque ouverture tant que le document n'est pas réenregistré ; le diff de l'enregistrement suivant montre le champ ajouté |
| un champ retiré | l'ancienne valeur est gardée comme champ inconnu, réécrite telle quelle | `scene.field_unknown` |

Pourquoi : certains formats, comme USD, n'écrivent que ce qui diffère d'un défaut ou d'une valeur de
repli ; un changement de défaut change alors en silence tous les documents où la valeur n'était
pas écrite, et un choix de l'auteur égal au défaut n'est pas gardé (`OBJ-R25`, CL-21). Une valeur
qui doit suivre une source commune passe par une **composition** (§3.9), où ce qui suit la
source et ce que l'auteur a fixé sont explicites.

Le prix : un fichier plus long (chaque champ écrit). Le banc préparatoire a mesuré la taille de la
forme entière (Q-SC7 : 602,6 Mo pour 10⁶ objets, 9,8 % de plus que le même contenu en JSON Lines),
pas la part des valeurs égales au défaut, que son jeu de données ne distingue pas : elle se lira
sur `bench/scene-document` (B4). Il est stable, puisque l'écrivain est canonique : écrire tous les
champs n'ajoute aucune ligne de diff aux enregistrements suivants.

**Précision A17.1.** les sortes d'entrées du diff sont vingt : celles du §3 (`override_*` et `track_*` lus comme `added`, `removed`, `changed`), plus `object_key_changed`, `header_changed`, `comment_changed`, `table_changed`, pour que deux fichiers ne diffèrent jamais sans que ce soit dit

**Précision A17.6.** tant que L4 n'est pas fusionné, la comparaison d'une projection trouve l'entité par `World::find_stable` ; les composants que la projection tire des clés de l'objet (`StableIdentity`, `Name`, puis `ParentLink`) ne comptent pas comme en trop ; elle passera par les cartes de L4 quand elles existeront

**Précision A17.7.** `check_canonical` passe par l'écrivain des documents (le chemin d'un enregistrement) : jusqu'à `scene.save.migrate = touched` (L6), un fichier qui garde un bloc de version ancienne est dit non canonique

