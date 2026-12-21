# registre et cuisson — 3.8 à 3.17 : identité, index unique, balayage, surveillance, collections
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

### 3.8 L'identité d'un asset (EX-1, EX-17, Q-1, DEC-145, DEC-328, T-IO-3)

**Règle.** Un asset a **un numéro de 128 bits aléatoire, invisible, qui ne change jamais**
(`AssetId`, `t3dd_base`, forme textuelle de 32 chiffres hexadécimaux minuscules) et **un nom lisible
à part**. Les références (`AssetRef` des scènes, liens entre paquets, collections) portent le numéro,
jamais un chemin ni le nom. Le numéro vit à un seul endroit :

| Sorte de source | Où vit l'identité |
|-----------------|-------------------|
| fichier d'un outil de création (image, modèle, son, police, fichier de langue) | le **fichier d'identité** `<source>.t3dd`, à côté de la source (`rocher.png` → `rocher.png.t3dd`) |
| document du moteur (scène, matière, interface…) | l'en-tête du document : son `DocumentKey` (128 bits, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8) **est** son `AssetId` ; aucun second champ ; conversion par les 128 bits : `DocumentKey(StableId)` → `StableId::to_bits` → `AssetId::from_bits`, et l'inverse par `StableId::from_bits` (fonctions `asset_id_of_document` et `document_key_of_asset` de `t3dd_asset`, partie 015) (demande au §2.8 de la partie 009) |
| produit d'une source à plusieurs produits (un glTF qui porte trois maillages et deux matières) | une entrée `[[product]]` du fichier d'identité de la source, une identité par produit |
| paquet généré (cellule d'un monde, découpage) | dérivée : `AssetPackageId` = 128 bits lus en petit-boutiste dans les 16 premiers octets de `ContentHasher` sur (`"t3dd.generated.v1"`, puis l'identité du paquet parent en 16 octets petit-boutistes, puis la longueur de la clé du générateur en `u32` petit-boutiste et la clé) ; un résultat nul est refusé (`cook.generated_id_zero`) (même formule qu'au §3.29 de la partie 013) ; jamais écrite dans le projet |

**Le fichier d'identité** est un texte TOML canonique (même écrivain que les documents du moteur :
clés triées, un champ par ligne, flottants écrits sans perte), lisible dans un diff, fusionné par le
pilote du moteur (DEC-145) :

```toml
format = 1                                  # version du format du fichier d'identité
[asset]
id = "9f3c0d2e4b7a41c88e0f5a6b7c8d9e01"     # AssetId, tiré une fois, jamais changé
name = "Rocher moussu"                      # nom lisible ; vide = nom du fichier sans extension
kind = "texture"                            # sorte (KindId) du produit primaire
[source]
hash = "<64 chiffres hexadécimaux>"         # BLAKE3 du contenu à l'import
bytes = 4194304                             # taille à l'import
[recipe]                                    # recette : réglages de l'importeur et des étapes (partie 014)
importer = "image"
values = { color_space = "srgb", usage = "albedo", max_size = 4096 }
reimport = "keep_manual"                    # stratégie de réimport (partie 014, §3.41)
[[product]]                                 # seulement pour une source à plusieurs produits
node = "<16 chiffres hexadécimaux>"         # identité stable du nœud dans le graphe neutre
id = "<32 chiffres hexadécimaux>"
name = "Tronc"
kind = "mesh"
manual = { lod_count = 3 }                  # valeurs changées à la main par la personne
[graph]
hash = "<64 chiffres hexadécimaux>"         # empreinte du graphe neutre gardé : <source>.t3dd-graph
```

- **Tirage** : à la création (import, `asset.create`, copie), par la source d'identifiants du contexte
  de commande (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 : rejouable), jamais dans une image.
- **Collision (EX-17)** : le numéro tiré est cherché dans l'index ; présent, il est retiré de nouveau
  (et c'est compté : `asset.id_redrawn`) ; la CI joue `asset.ids.check`, qui relit tous les fichiers
  d'identité et tous les en-têtes de documents et refuse un doublon avec ses deux chemins
  (`asset.id_duplicate`). Une copie de fichier faite hors du moteur (deux fichiers d'identité au même
  numéro) est vue au balayage : le plus récent est marqué `duplicate`, rien n'est cuit pour lui tant que
  `asset.identity.renew {asset}` ne lui a pas donné un numéro neuf (comme `scene.identity.set`).
- **Ce qu'il ne porte pas** : aucune date, aucun chemin absolu, aucun nom de personne (la clé d'une
  action ne doit dépendre ni de la machine ni de l'auteur, partie 012).

### 3.9 Le nom lisible, le renommage, le déplacement (EX-1, AST-F6)

- **Nom lisible** : champ `name` du fichier d'identité ; vide, c'est le nom du fichier sans extension.
  Changer le nom (`asset.rename {asset, name}`) n'écrit que ce champ.
- **Déplacer ou renommer le fichier** par le moteur (`asset.move {asset, to}`, classe `persist`) :
  déplace la source et son fichier d'identité ensemble (deux renommages sur le même volume ; si le
  second échoue, le premier est défait), met à jour le chemin dans l'index. **Aucun référent n'est
  ouvert ni réécrit** : il porte l'identité. Coût : deux renommages et une entrée de journal.
- **Déplacé hors du moteur** (Finder, git, script) : le balayage ou la surveillance voit « source sans
  fichier d'identité » et « fichier d'identité sans source » ; ils sont **réunis** si l'identifiant de
  fichier de la source est celui que l'index gardait, ou, à défaut, si taille et empreinte sont celles du
  fichier d'identité. Réunis, le fichier d'identité est déplacé à côté de la source
  (`registry.reattach.auto`, défaut vrai), journalisé (`asset.reattached`). Non réunis : la source est
  « non importée », le fichier d'identité « orphelin » ; les deux se voient dans `asset.orphans.list`.
- **Aucun redirecteur** n'existe : rien n'est laissé à l'ancien emplacement.

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Essai ou banc |
|--------------------------------|--------------|--------------|---------------|
| identité = chemin lisible ; renommer laisse un redirecteur ou réécrit les référents en les chargeant (`AST-F6`, `CL-2`) | identité dans le fichier d'identité ; renommer = deux renommages | coût constant, quel que soit le nombre de référents | `rename_touches_no_referrer` (10⁴ référents : aucun fichier de référent ouvert) |
| identifiant d'exécution = empreinte de 64 bits du nom, collision vue à la livraison (`AST-F8`, `CL-16`) | 128 bits aléatoires, collision vue à la création | aucune livraison qui échoue pour un conflit rare | `duplicate_id_refused_at_creation` |
| résolution d'un chemin inconnu par balayage synchrone sous verrou (`CL-1`) | résolution par l'index en mémoire ; inconnue = état `orphan`, jamais un balayage | aucun blocage | `unknown_reference_is_orphan_state` |

### 3.10 L'index unique (EX-2, EX-3, EX-6, Q-2, Q-10, DEC-328)

**Un seul index**, tenu par le programme de cuisson. L'éditeur, l'outil et la CI en lisent des
**vues** ; aucune copie n'est écrite ailleurs.

**Une entrée** (`AssetEntry`, 160 octets à disposition fixe, alignée sur 8, plus des chaînes partagées) :

| Décalage | Taille | Champ | Contenu |
|---------:|-------:|-------|---------|
| 0 | 8 + 8 | `id_lo`, `id_hi` | `AssetId` (poids faible d'abord) |
| 16 | 4 | `kind` | rang de la sorte dans la table des sortes gelée |
| 20 | 4 | `flags` | bits : `orphan`, `duplicate`, `unimported`, `protected_root`, `network_root`, `generated`, `editor_only`, `failed` |
| 24 | 4 | `path` | rang du chemin relatif à la racine du projet dans la réserve de chaînes (séparateur `/`, forme Unicode composée) |
| 28 | 4 | `name` | rang du nom lisible |
| 32 | 32 | `source_hash` | empreinte BLAKE3 de la source (ou du document) |
| 64 | 8 | `source_bytes` | taille |
| 72 | 8 | `mtime_ns` | date de modification du dernier relevé (nanosecondes ; résolution réelle du volume dans la racine) |
| 80 | 8 | `ctime_ns` | date de changement d'état du dernier relevé |
| 88 | 8 | `file_volume` | identifiant du volume |
| 96 | 8 | `file_number` | numéro de fichier |
| 104 | 8 | `seen_at` | rang du relevé (règle de la même seconde, §3.14) |
| 112 | 8 + 8 | `parent_lo`, `parent_hi` | `AssetId` de la source d'un produit, 0 sinon |
| 128 | 4 | `tags_start` | début dans la réserve d'étiquettes |
| 132 | 4 | `tags_count` | compte |
| 136 | 4 | `deps_start` | début dans la liste des liens sortants |
| 140 | 4 | `deps_count` | compte |
| 144 | 16 | `last_output` | 128 premiers bits de l'empreinte de sortie du paquet, pour la plateforme de l'éditeur (navigateur, vignettes) ; les autres plateformes sont dans la carte d'actions |

**Les liens** (`DepEdge` : vers, nature) sont ceux que les cuiseurs **lisent** (traces) et ceux que
les documents **déclarent** (`AssetRef`). Natures (`DepNature`, EX-6) : `hard` (chargé avec le paquet,
entre dans la clôture), `soft` (référence imprévue, chargée en fond par 017), `editor_only` (jamais
cuite), `build` (lue à la cuisson, absente du jeu : une source de normales qui sert à cuire une texture),
`managed` (rangement voulu par une règle de livraison). Les **référents** (liens entrants) sont un index
inverse tenu à jour avec les liens.

**Les étiquettes** : paires (clé `NameKey`, valeur) écrites par les cuiseurs et les recettes ; valeurs
dédupliquées dans une réserve.

**Persistance** (`IndexStore`, trait objet) : deux réalisations au banc `bench/index-assets`, la plus
rapide au-delà du bruit gagne (DEC-130) ; défaut avant le banc : la première.

1. **Instantané + journal, à nous** : `<cache>/t3dd/cook/<projet>/index/snapshot.t3ix` et
   `journal.t3ij`.
   - **En-tête de l'instantané** (128 octets ; les sections suivent, chacune alignée sur 16 octets, lues
     en une lecture puis vues en place par `zerocopy`) :

     | Décalage | Taille | Champ | Contenu |
     |---------:|-------:|-------|---------|
     | 0 | 4 | `magic` | `T3IX` |
     | 4 | 2 | `format_version` | version ; inconnue = l'instantané est jeté et l'index reconstruit |
     | 6 | 2 | réservé | zéros |
     | 8 | 8 | `seen_rank` | rang du dernier relevé |
     | 16 | 8 | `journal_seq` | dernier numéro de journal intégré |
     | 24 | 4 | `entry_count` | entrées |
     | 28 | 4 | `edge_count` | liens |
     | 32 | 4 | `tag_count` | étiquettes |
     | 36 | 4 | `kind_count` | sortes de la table gelée |
     | 40 | 4 | `strings_bytes` | taille de la réserve de chaînes |
     | 44 | 4 | réservé | zéros |
     | 48 | 40 | `sections` | 5 couples (`offset: u32`, `bytes: u32`) relatifs à la fin de l'en-tête : 0 entrées (`AssetEntry`, triées par identité), 1 réserve de chaînes, 2 liens (`DepEdge`, 24 octets : `to_lo` u64, `to_hi` u64, `from` u32, `nature` u8, réservé 3), 3 étiquettes (16 octets : clé `name_head` u64, valeur u64 ou rang de chaîne), 4 table des sortes gelée (noms) |
     | 88 | 32 | `content_hash` | `ContentHash` des octets 0 à 87 et de toutes les sections |
     | 120 | 8 | réservé | zéros |

   - **Journal** : enregistrements à en-tête de 16 octets (`seq` u64 à 0, `payload_bytes` u32 à 8,
     `op` u8 à 12, réservé 3 octets), charge complétée de zéros jusqu'à un multiple de 8, puis 16 octets
     de fin (128 premiers bits du `ContentHash` de l'en-tête et de la charge) ; ajoutés et rendus durables
     (`sync_data`) avant toute réponse qui les cite ; un enregistrement à empreinte fausse en queue
     (coupure) est ignoré et dit.
   - Compaction : quand le journal dépasse `registry.journal.compact_bytes`, un instantané neuf s'écrit
     en fond (fichier temporaire, puis renommage), le journal repart à vide.
2. **`redb` 5.0.1** : une table par section, une transaction par lot de changements.

**Reconstruction** : l'index se reconstruit toujours depuis le projet (fichiers d'identité, en-têtes
des documents) ; le perdre coûte un balayage complet, jamais du contenu (INV-8 de la spec).

### 3.11 Les vues et les requêtes (EX-3, EX-5, EX-30, EX-44)

#### 3.11.1 Dans le programme de cuisson

Le fil `cook-plan` écrit ; à chaque lot de changements, il publie un **instantané immuable** (tables
partagées par structure, seules les pages changées recopiées) par `SequencedRing` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Une
requête lit l'instantané courant, sans verrou, jamais bloquée par un écrivain (`AST-F5`).

#### 3.11.2 Dans l'éditeur

L'éditeur lie la vue (`IndexView`, option `view`) :

1. à l'ouverture d'un projet, il demande `asset.snapshot.get` : le service rend le chemin de
   l'instantané courant et son numéro ; une tâche de fond de l'éditeur le lit (une lecture, puis vues en
   place) ; **le projet est utilisable avant** : le navigateur montre « index en lecture » et les
   dossiers du disque (T-EDI-10) ;
2. il s'abonne à `asset.changed` : chaque événement porte (numéro, opérations) ; la vue les applique en
   fond et publie un instantané à elle ;
3. un **trou** dans les numéros (événements perdus, service relancé) : la vue relit l'instantané en
   fond, sans jamais rendre un résultat faux entre-temps (elle garde l'ancien instantané publié).

Le fil principal de l'éditeur ne fait qu'échanger le pointeur publié : son coût ne dépend pas du nombre
d'assets (EX-5).

#### 3.11.3 La résolution des documents (`DocumentResolver`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.10)

`RegistryDocumentResolver` (option `view`) réalise l'interface de la scène : identité → chemin, par la
vue ; une identité inconnue rend `DocumentNotFound`, comme l'index des documents qu'elle remplace ; la
précision A21.9 de `scene.md` (un fichier renommé pendant la session) est tenue par la surveillance :
le chemin est à jour avant que la scène ne demande.

#### 3.11.4 Les requêtes

Toutes en lecture (`observe`), servies par la vue de l'éditeur (navigateur) ou par le service (outil,
CI).

| Requête | Forme | Coût visé |
|---------|-------|-----------|
| par identité | `asset.get {asset}` | O(1) (table de hachage sur `id`) |
| par chemin | `asset.get {path}` | O(1) (table sur le rang du chemin) |
| par dossier | `asset.list {folder, recursive?, after?, limit}` | O(résultat) ; arbre des dossiers tenu dans la vue |
| par sorte | `asset.list {kind}` | O(résultat) ; liste par sorte |
| recherche qualifiée | `asset.find {query, after?, limit}` | O(assets) au pire, en tâche de fond, résultats par lots de `asset.find.batch` (défaut 1 024) |
| dépendances, référents | `asset.deps {asset, nature?, depth?}`, `asset.referrers {asset, nature?}` | O(résultat) |
| orphelins, doublons, non importés | `asset.orphans.list` | O(résultat) (listes tenues) |

**La forme d'une requête qualifiée** (EX-31) : des termes séparés par des blancs, liés en ET ; un
terme est `mot` (nom lisible, sans casse, préfixe), `name:`, `path:`, `kind:`, `tag:clé=valeur`,
`tag:clé>nombre` (comparaison), `collection:`, `dep:<id>`, `ref:<id>`, `state:` (`failed`, `orphan`,
`preview`, `final`) ; `|` lie deux termes en OU ; `-` nie un terme. Le texte se compile une fois en un
filtre (`AssetQuery`), réutilisable.

### 3.12 Les événements (EX-3, AST-F13)

Sujets de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (abonnables par le terminal, MCP, UTCP) :

| Sujet | Charge | Quand |
|-------|--------|-------|
| `asset.changed` | numéro, liste d'opérations (`added`, `removed`, `moved`, `renamed`, `updated`, `tags`, `deps`) avec identités | à chaque lot appliqué à l'index, dans l'ordre des numéros |
| `asset.scan` | `started`, `progress {done, total}`, `finished {changed, duration_ms}` | balayage |
| `asset.problem` | `orphan`, `duplicate`, `unimported`, `reattached`, `protected_root`, `network_root` | quand l'état change |

Aucun événement ne part sous un verrou ni depuis le fil de `notify` (INV-5 de la spec, tenu).

### 3.13 Le balayage de rattrapage (EX-4, EX-27, EX-43, EX-46, DEC-295 (2), AST-F4)

**Quand** : au démarrage du programme de cuisson ; après un signal de perte de la surveillance
(§3.15) ; périodiquement sur une racine sans événements fiables (`scan.poll_s`, défaut 30 s, la valeur
du `PollWatcher` de `notify`, `006-…` §8.2) ; sur `asset.scan {folder?}`.

**Comment** :

1. parcours des dossiers des racines du projet (`registry.roots`, défaut : le dossier du projet entier,
   moins `registry.exclude` : `.git`, `target`, dossiers de sortie), en parallèle sur `scan.threads` ;
   par dossier : `read_dir`, puis métadonnées de chaque entrée (taille, dates, identifiant de fichier) ;
2. **aucun fichier n'est ouvert** ; seuls les fichiers jugés « changés » ou « douteux » (§3.14) passent
   au hachage, en tâche de fond, par parties (`ContentHash::part`, `ContentHash::join`), au plus
   `scan.hash_inflight_bytes` à la fois ;
3. les résultats partent par lots de `scan.batch` entrées vers `cook-plan` ;
4. un dossier illisible (`EACCES`, `EPERM`) est un **état visible** (`asset.problem protected_root`),
   jamais un dossier vide (le piège du « rien n'a changé » faux, `006-…` §8.1).

**Ce qui ne se fait pas** : l'historique de FSEvents et le journal NTFS ne sont pas lus dans la première
version (consultatif, ou réservé à l'administrateur, `006-…` §2) ; ils restent un accélérateur possible,
écrit après `bench/balayage-demarrage` si le balayage manque sa cible (§13 de la partie 016).

**Le programme vivant évite le balayage** : tant qu'il tourne et que la surveillance n'a rien perdu,
aucun balayage n'a lieu ; rouvrir l'éditeur ne coûte qu'une lecture d'instantané.

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| sous macOS, reparcours de tout l'arbre à chaque lancement ; cache de découverte seulement sous Windows (`AST-F4`, flux 1) | index persistant partout ; programme vivant ; balayage en fond seulement au démarrage du programme | ouverture de l'éditeur indépendante du nombre de fichiers | `bench/balayage-demarrage` : 10⁵ et 10⁶ fichiers, 1 à 16 fils ; cible 10⁵ fichiers ≤ 0,5 s sur la machine de mesure (bancs tiers : 0,1 à 0,3 s, `006-…` §4 ; à mesurer) |
| écriture du cache différée de cinq minutes et cent mille lectures, perdue en cas de plantage (`CL-4`) | journal durable avant chaque réponse ; instantané compacté en fond | aucune perte au plantage | essai `index_survives_kill` |
| validité par la date seule (`CL-3`) | date, taille, identifiant, règle de la même seconde | aucun faux « inchangé » | `bench/date-taille-meme-seconde` |

### 3.14 La règle de la même seconde (DEC-295 (3), DEC-332, EX-4)

DEC-332 : « un fichier modifié dans la même seconde que sa lecture est relu » (la règle de Git,
`006-…` §5). La règle, par ordre de coût :

| Cas | Test | Décision |
|-----|------|----------|
| taille ou date de modification différente de l'index | comparaison | **changé** : empreinte, puis action |
| tout égal, mais `mtime ≥ instant du relevé précédent − marge` | la date du fichier n'est pas strictement plus ancienne que le relevé qui l'a vue | **doute** : empreinte complète |
| tout égal, mais `ctime` ou identifiant de fichier différent | métadonnées de l'inode | **doute** : empreinte complète (un clone a un nouvel identifiant, `003-…` §10 : l'identifiant ne prouve jamais l'identité) |
| date dans le futur (au-delà de l'horloge du système plus la marge) | horloge fausse | **doute** : empreinte complète |
| volume réseau | `network_root` | **doute** toujours : empreinte complète (dates d'un partage non fiables, `CL-34`) |
| tout égal, date nettement plus ancienne que le relevé | — | **inchangé**, aucune lecture |

- **L'instant du relevé** (`seen_at`) est pris sur l'horloge du **système de fichiers**, pas sur celle
  de la machine : le service écrit un petit fichier-témoin dans son dossier de cache au début de chaque
  relevé et lit sa date ; c'est la protection proposée sur la liste de Git (« relever l'heure du système
  de fichiers avant de lire », `006-…` §5.3).
- **La marge** (`scan.same_second_margin_ms`, défaut `auto`) suit la résolution lue du volume : 0 sur
  APFS, ext4, btrfs, XFS, NTFS (nanosecondes ou 100 ns) ; 2 000 sur FAT et exFAT ; « toujours douteux »
  sur un volume réseau. `auto` lit le type par `statfs` (§3.6 de la partie 010).
- **Hachage d'un doute** : s'il redonne l'empreinte de l'index, l'entrée garde son état et prend le
  nouveau `seen_at` ; aucune action ne repart.
- Les dates à la nanoseconde servent à la comparaison mais ne prouvent rien seules (Git les déconseille,
  `006-…` §5.3) : la règle ci-dessus ne s'appuie jamais sur leur seule finesse.

### 3.15 La surveillance (EX-26, EX-42, DEC-295 (2), AST-F15, AST-F19)

**Une bibliothèque** : `notify` 9.0.0 (CC0-1.0), celle que le service des shaders emploie déjà
(`013-…/004-…` §3.12) ; le service des shaders peut s'abonner à la nôtre (`watch.subscribe`, demande au
§2.8 de la partie 009). **Une règle** : un événement est un **indice** ; la vérité est le relevé
(§3.13, §3.14).

**Ce que fait le fil de `notify`** : il dépose (chemin, drapeaux) dans une `BoundedQueue` de
`watch.queue_slots` places et réveille `cook-plan`. File pleine : il dépose une seule marque « perte »
pour la racine (`ChangeHint::Lost`), qui demande un balayage borné de cette racine : **aucun événement
n'est perdu en silence**.

**Ce que fait `cook-plan`** :

1. **compaction** : une entrée par chemin dans une table des chemins en attente (le dernier événement
   gagne ; « créé puis supprimé » se juge au relevé, jamais par un test du disque sur le fil de
   `notify`) ; une rafale de mille écritures d'un fichier donne une entrée ;
2. **accalmie** : une entrée n'est jugée que quand aucun événement ne l'a touchée depuis
   `watch.settle_ms` (heure de l'horloge monotone à la réception) ;
3. **relevé** de l'entrée (§3.14) et, si changé, empreinte puis actions.

#### 3.15.1 macOS (FSEvents, EX-42)

- Une racine récursive par point de surveillance (peu de grosses racines, `001-…` flux 8) ; nombre de
  racines borné par `watch.max_roots` (défaut 16) ; au-delà, les racines restantes sont sondées.
- Options : événements de fichiers, surveillance de la racine (`WatchRoot`), latence `watch.latency_ms`
  (défaut 50 ms ; la latence du système n'est pas documentée : à mesurer par `bench/surveillance-pertes`).
- **Événements spéciaux jamais filtrés** (`AST-F15`) : « relire le sous-arbre », « perdu côté noyau »,
  « perdu côté client », « compteur qui boucle », « racine changée », montage et démontage. Chacun
  devient `ChangeHint::Rescan {path}` ou `ChangeHint::Lost {root}` : un balayage **borné** du chemin
  (ou de la racine), étalé en tâches de fond. `notify` rend « relire » par l'attribut `Flag::Rescan` :
  **`[à vérifier par le lot registre-cuisson-surveillance : que les drapeaux de perte côté noyau et côté client arrivent bien par
  Flag::Rescan dans notify 9.0.0 ; essai sur la machine de mesure en saturant la file]`** ; s'ils ne
  passent pas, le lot `registre-cuisson-surveillance` le dit et ouvre un balayage borné à chaque
  débordement de notre file (déjà prévu) et à chaque erreur rendue par `notify`.
- **Racine renommée ou supprimée** : l'événement « racine changée » arrête la racine, la marque
  `watch.state root_lost`, et la relit par son chemin courant si elle existe encore.
- **Ses propres écritures** (fichiers d'identité, graphes gardés écrits par le service) : le service
  retient l'empreinte de ce qu'il vient d'écrire ; le relevé qui la retrouve ne déclenche rien.
- **Aucun fichier-jeton** pour prouver la fraîcheur : Watchman l'a vu échouer sous macOS (`001-…`
  flux 8) ; l'accalmie seule fait foi.

- **Passage périodique borné (DEC-295 (2) : « l'avertissement du système plus un passage régulier
  et borné qui rattrape les pertes »)** : chaque racine FSEvents est relue en fond toutes les
  `watch.macos_safety_scan_s` (défaut 600 s, `reasoning:` une perte que FSEvents ne signalerait pas
  reste visible au plus dix minutes, sans coût notable : le passage ne lit que des dates), au plus
  `watch.safety_scan_files_per_s` fichiers par seconde (défaut 20 000, `reasoning:` 10⁵ fichiers en
  5 s de fond, sous le dixième d'un cœur d'après les bancs tiers de `006-…` §4 ; à mesurer) ; le
  passage suit la règle du §3.13 (dates seulement, empreinte en cas de doute) et ne commence pas tant
  que la personne importe (il cède à toute action marquée).

#### 3.15.2 Linux (inotify)

- Une surveillance par dossier ; la limite par personne est **lue** au démarrage ; au-delà, les dossiers
  restants passent en balayage périodique, et c'est dit (`watch.limit_reached {watched, limit}`).
- `IN_Q_OVERFLOW` → `ChangeHint::Lost` pour toutes les racines.
- Un dossier créé est ajouté à la surveillance, puis relevé (ce qui y est né avant l'ajout est vu).
- Passage périodique borné : `watch.linux_safety_scan_s` (défaut 3 600 s), même budget
  `watch.safety_scan_files_per_s`.

#### 3.15.3 Windows (`ReadDirectoryChangesW`)

- Un tampon par racine de `watch.windows_buffer_bytes` (défaut 64 Kio : au-delà, un partage réseau
  échoue, `006-…` §2.2) ; un débordement (zéro octet ou `ERROR_NOTIFY_ENUM_DIR`) → `ChangeHint::Lost`.
- Les changements qui ne touchent pas l'entrée du dossier (écriture par projection mémoire, lien dur
  ailleurs) ne sont pas signalés : le balayage périodique les rattrape (`watch.windows_safety_scan_s`,
  défaut 600 s).

#### 3.15.4 Renommages appariés (EX-28, AST-F16)

Une suppression et un ajout dans la même fenêtre d'accalmie sont **appariés** quand l'identifiant de
fichier de l'ajout est celui de l'entrée supprimée **et** que taille et date de modification sont
égales : l'index change le chemin, aucune lecture du contenu. Sinon (identifiant absent, réemployé,
taille différente), on retombe sur l'empreinte : si elle est celle de l'entrée supprimée, c'est un
déplacement ; sinon, une suppression et un ajout.

#### 3.15.5 Une seule surveillance : le service des shaders s'y abonne

Le design validé des shaders promet que son service « passera par » la surveillance générale de P4
(`013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`, §3.12, fin). Ce design la
lui donne, sans doublon :

| Ce que le service des shaders avait à lui | Ce qu'il prend ici | Retiré de son côté |
|-------------------------------------------|---------------------|--------------------|
| un `notify` sur les dossiers parents de ses sources | `watch.subscribe {paths, topic: "shader_build.sources"}` : le programme de cuisson surveille ces dossiers avec les autres racines ; l'événement donne le chemin après accalmie et empreinte changée | sa dépendance `notify` sous l'option `service` |
| `shader_build.service.settle_ms` | `watch.settle_ms` | le réglage |
| repli `PollWatcher` à `shader_build.service.fallback_poll_ms` | le repli par balayage de ce design (`scan.poll_s`, §3.13) | les deux réglages |
| `shader_build.service.watch_fallback` | l'état `polling` de `watch.status` | le code d'état |

Le service des shaders ne relit plus l'empreinte d'une source lui-même : l'événement ne part que si
elle a changé (§3.14). Lot : `registre-cuisson-raccord-shaders` (partie 016, §14).

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|--------------------------------|--------------|--------------|---------------|
| liste brute non fusionnée, test d'existence synchrone par événement sur le fil principal (`AST-F15`) | compaction par chemin, aucun test sur le fil de `notify` | une rafale = une entrée ; aucun travail sur un fil de fenêtre | `bench/surveillance-pertes` (extraction de 10⁵ fichiers) |
| signaux de perte et de racine écartés (`AST-F15`, `AST-F19`) | relecture bornée sur chaque signal | aucune perte silencieuse | essai `rescan_flag_triggers_bounded_rescan` ; essai `root_moved_is_seen` |
| renommage = suppression + ajout, hachage du nouveau (`CL-21`) | appariement par identifiant de fichier | un déplacement ne lit rien | essai `move_reads_no_content` |
| abonnement qui échoue sans repli (flux 5) | repli : balayage périodique, état dit | jamais muet | essai `watch_failure_falls_back_to_poll` |

### 3.16 Fichier en cours d'écriture, dossiers protégés, volumes réseau

#### 3.16.1 Fin d'écriture (EX-29, DEC-295 (4), CL-22)

1. **Accalmie** : aucune notification depuis `watch.settle_ms` (défaut 500 ms, `to_measure:
   bench/surveillance-pertes` ; l'app de référence prend 3 s, `001-…` flux 5).
2. **Stabilité** : deux relevés à `watch.stable_probe_ms` d'écart (défaut 100 ms) donnent mêmes taille
   et date.
3. **Windows** : une ouverture sans partage réussit (un autre programme qui écrit la refuse).
4. **Contrôle après lecture** : l'importeur ou le hachage relève taille et date **avant** et **après**
   sa lecture ; si elles diffèrent, ou si la date tombe dans la fenêtre de la même seconde, le résultat
   est jeté et l'entrée revient en attente (`watch.reread {path}`), sans faire attendre personne
   (`006-…` §6).

#### 3.16.2 Dossiers protégés de macOS (DEC-332)

- **À la création et à l'ouverture d'un projet** (`project.create`, `editor.project.open`), un chemin
  sous Bureau, Documents, Téléchargements, iCloud Drive (`~/Library/Mobile Documents`), un volume
  amovible ou réseau (`/Volumes/…`, lu par `statfs`) est **refusé** avec un code nommé
  (`asset.project_in_protected_folder`) et la proposition d'un autre emplacement ; ces noms de dossiers
  sont fixés par le système (constantes, raison écrite au §9 de la partie 015).
- `registry.allow_protected_folders` (défaut faux, portée utilisateur) permet de forcer : la racine
  passe en **balayage périodique** et l'état `protected_root` reste affiché dans la barre d'état du
  navigateur, jamais un dossier vide.
- Que FSEvents livre ou non des événements pour un dossier protégé sans consentement :
  `[à vérifier par le lot registre-cuisson-surveillance : aucune source écrite ; essai sur une machine propre, programme signé, sans accès au
  disque entier, par bench/surveillance-pertes]` ; le design ne s'appuie pas sur la réponse.

#### 3.16.3 Volumes réseau

Un volume réseau (`smbfs`, `nfs`, `afpfs`, `webdav`, CIFS, FUSE réseau) est **sondé** (`scan.poll_s`),
jamais surveillé par événements (Watchman le refuse, `006-…` §8.2), et toute comparaison y passe par
l'empreinte (§3.14). L'état `network_root` est dit.

### 3.17 Les collections (EX-31, EX-33)

- **Statique** : une liste d'identités. **Dynamique** : une requête qualifiée (§3.11.4) gardée en texte.
- **Portées** : `shared` (fichier `<projet>/.t3dd/collections/<nom>.toml`, sous git, vue de tous) ;
  `local` (fichier sous le dossier de données de la personne, par projet, hors git). Une collection
  dynamique n'a pas d'enfant ; une collection ne contient que des collections de portée égale ou plus
  étroite.
- **Un seul écrivain du nom et du fichier** : le programme de cuisson. Le nom, la portée et le contenu
  vivent dans le fichier de la collection ; seules les commandes `asset.collection.create`, `.rename`,
  `.delete`, `.add`, `.remove`, `.set_query` (classe `persist`) l'écrivent. `editor.collection.create`
  (`009-editeur`) **appelle** `asset.collection.create` et ne garde, dans les données de l'éditeur, que
  la place de la collection dans la colonne (son rang d'affichage) ; précision demandée au texte de
  `009-editeur` (partie 009, §2.8), portée par le lot `registre-cuisson-editeur`.
- Un fichier de collection changé sur le disque (git) est vu par la surveillance et rechargé.
