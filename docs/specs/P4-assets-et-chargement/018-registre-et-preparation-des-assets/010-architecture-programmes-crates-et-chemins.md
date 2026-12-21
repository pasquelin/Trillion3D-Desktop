# registre et cuisson — 3. Architecture : programmes, crates, données, machines, chemins
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Trois programmes, une bibliothèque, un module de raccord. Chaque donnée a un seul écrivain.

```text
  clients : éditeur (t3dd-editor) · outil t3dd · CI · jeu lancé par l'éditeur (développement)
      │  commandes cook.* asset.* import.* watch.* thumb.*   (transport commun, ChildTransport)
      │  ▲ événements : asset.changed, cook.package_written, cook.progress, watch.state …
      ▼  │
 ┌──────────────────── programme de cuisson : t3dd-cook (un par projet et par machine) ─────────────┐
 │  AssetRegistry : index unique (identités, chemins, sortes, étiquettes, dépendances), journal   │
 │  SourceWatcher : notify 9.0.0 → file bornée → compaction ; balayage de rattrapage borné         │
 │  Planner       : actions, traces, révisions, durabilité, coupure précoce (fil cook-plan)        │
 │  ContentStore  : magasin local par contenu ; carte d'actions ; éviction ; table de développement│
 │  TeamCache     : client HTTP du cache d'équipe (lecture ; écriture par la CI seule)              │
 │  Packager      : conteneurs livrés, clôtures, ordre, chiffrement, signature, manifeste           │
 └───────┬──────────────────────────────┬─────────────────────────────────────┬────────────────────┘
         │ actions (empreintes)         │ traductions (empreintes)            │ tables, sorties
         ▼                              ▼                                     ▼
  travailleurs t3dd-cook --worker   importeurs t3dd-import              magasin sur disque
  (cuiseurs, encodeurs natifs,     (PNG, JPEG, EXR, KTX2, DDS, glTF,   lu en place par :
   aperçu N0 sur la carte)          FBX, OBJ, USD, WAV, FLAC, polices)   · éditeur (vue de l'index, vignettes)
                                                                         · 017 (table de développement)
```

- **`t3dd_asset`** (bibliothèque, couche 3) ne connaît ni fichiers sources ni processus : il définit les
  identités de paquet (`AssetPackageId`), réexporte la poignée `AssetHandle` de `t3dd_ecs`, définit le format des paquets et des conteneurs (lecture ; écriture sous
  l'option `write`), le format de préparation des textures, le registre embarqué, les fichiers de
  langue, et la table des sortes (`KindTable`) où chaque domaine enregistre son contrat.
- **`t3dd_cook`** (outil, couche 5) porte le programme `t3dd-cook` (service et travailleurs, même
  exécutable), le serveur du cache d'équipe `t3dd-cook-cache`, les cuiseurs des sortes de P4
  (`src/kinds/**`), le module `cook_link` des hôtes de développement (option `link`), et la vue de
  l'index que l'éditeur lie (option `view`).
- **`t3dd_import`** (outil, couche 5) porte le programme `t3dd-import` et ses traducteurs.
- **Aucun programme n'attend un autre** : les demandes partent en commandes, les fins reviennent en
  événements ou en états lus par numéro.

### 3.1.1 Le programme de cuisson (DEC-332)

| Point | Règle |
|-------|-------|
| Combien | **un par projet et par machine** : un verrou de fichier `<cache>/t3dd/cook/<empreinte du projet>/service.lock` (ouverture exclusive, relâchée par le système à la mort du processus) ; un second lancement lit le verrou et se relie au premier |
| Qui le lance | le premier client qui appelle une commande `cook.*`, `asset.*`, `import.*`, `watch.*` ou `thumb.*` : le transport commun le lance s'il manque, comme le service des shaders (`013-…/004-…` §3.11) |
| Combien de temps il vit | tant qu'un client est relié ; puis `cook.service.idle_exit_s` (défaut 1 800 s, `reasoning:` le premier appel d'un démon froid coûte autant qu'un parcours complet, 17,9 s contre 1,06 s pour Git, `006-…` §3 ; DEC-344 : actif 30 minutes après la fermeture de l'éditeur, réglable) |
| Ce qu'il garde | l'index, la carte d'actions, les révisions, la surveillance vivante ; à l'arrêt, il écrit l'instantané et vide le journal |
| Empreinte du projet | `ContentHash` du chemin absolu canonique de la racine du projet : propre à la machine, comme l'index (EX-44) |
| Priorité | ses fils et ses travailleurs prennent la classe `cook.thread_class` (défaut `Economy`, `ordonnanceur.md` §3.4) ; une action demandée par l'éditeur pour ce qu'il montre passe en tête de file, sans changer de classe de fil |
| Arrêt | `cook.service.stop` (classe `control`) ; arrêt propre : travaux en cours annulés au pas suivant, instantané écrit |
| Panne | un client qui voit le transport tomber le dit (`cook.service_lost`) et relance au prochain appel ; aucune donnée perdue : le journal est écrit avant chaque réponse qui le cite |

### 3.1.2 Les travailleurs

Un travailleur est le même exécutable lancé avec `--worker`. Il sert une commande interne
`cook.worker.run {action}` par le transport commun. Il reçoit :

- la **description de l'action** (sorte, plateforme, niveau, réglages canoniques en octets, empreintes
  des entrées) ;
- un **accès en lecture** aux entrées : chaque entrée est un fichier du magasin désigné par son
  empreinte (`ContentStore::path_of(hash)` côté service ; le travailleur reçoit la liste des chemins et
  ne peut ouvrir qu'eux, par la poignée `InputFiles`) ;
- un **dossier de dépôt** propre à l'action, où il écrit ses sorties.

Il rend la liste des sorties (nom, empreinte, taille), la **trace** des entrées lues (y compris celles
qu'il a demandées en route, §3.20 de la partie 012), ses messages typés, sa durée. Le service vérifie
chaque empreinte en relisant la sortie (hachage parallèle, `ContentHash::part`), puis déplace la sortie
dans le magasin (renommage sur le même volume). Un travailleur qui plante rend l'action en échec
`cook.worker_crashed` avec son code de sortie ; le service en relance un autre.

### 3.1.3 Les importeurs

Même forme que les travailleurs, exécutable `t3dd-import`, commandes internes
`import.worker.scan_dependencies` et `import.worker.translate`, `import.worker.extract_payload`
(partie 014, §3.39). Les lecteurs de formats sont tous en Rust (le FBX par `fbx-rs`) ; un importeur
reste à part pour qu'un fichier corrompu ou un lecteur jeune n'emporte que lui. Il ne reçoit que les octets de la source et les entrées qu'il a demandées.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Nature | Actif par défaut ? | Pourquoi |
|--------|--------|:---:|----------|
| `t3dd_asset` | bibliothèque, ni module ni socle | — | lue par `t3dd_streaming` (017) et par la cuisson ; présente dans un jeu dès que `streaming` l'est |
| programme `t3dd-cook`, programme `t3dd-import`, serveur `t3dd-cook-cache` | outils (`kind = "tool"`), jamais liés dans un jeu (contrôle `tool-in-game` existant) | — | ils tournent sur la machine de création et dans la CI |
| module `cook_link` (option `link` de `t3dd_cook`) | module au choix, `only_in = development`, hôtes `editor` et `game` | **oui** dans un projet neuf, en développement | rechargement à chaud et cuisson à la volée ; **absent d'un jeu livré** (comme le rechargeur de code, T-JEU-1, T-NON-42) |
| vue de l'index (option `view` de `t3dd_cook`) | bibliothèque liée par l'éditeur | — | navigateur, résolution des documents, vignettes |

**Ce qui se passe quand le projet ne prend pas `cook_link`** : ses événements ne sont pas écoutés ;
un paquet réécrit ne se recharge pas à chaud ; un paquet manquant reste en échec
`stream.dependency_missing` (017). La cuisson elle-même marche : elle est un programme, pas un module.
**Pris mais éteint** (`cook_link.enabled = false`) : aucune lecture de file au lot de service ; coût :
une lecture atomique par point de service ; essai `disabled_cook_link_costs_nothing`.

### 3.3 Crates, types et propriété des données

**`t3dd_asset`** (couche 3).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `AssetPackageId(u128)` | identité d'un paquet ; égale à l'`AssetId` de son asset primaire, ou dérivée pour un paquet généré | — |
| `AssetHandle` (réexport) | poignée de session (F-12) : le type de `t3dd_ecs` (`crates/t3dd_ecs/src/identity/mod.rs`), réexporté, jamais redéfini (DEC-338, DEC-342) ; rien derrière elle hors de la table des résidents de 017 | `t3dd_ecs` |
| `KindId(NameKey)`, `KindTable` | la table des sortes ; une entrée porte la moitié « cuisson » (`&'static dyn CookKind`) et la moitié « runtime » (`&'static dyn RuntimeKindSlot`, que 017 relit en `RuntimeKindRef(&'static dyn RuntimeKind)`, partie 015 §4.1) | remplie au démarrage par les modules et les outils ; lue ensuite sans verrou |
| `ContainerTable<'a>`, `AssetPackageView<'a>`, `ExtentEntry` | lecture en place de la table d'un conteneur et d'un paquet (F-1 à F-17) | aucune copie : vues sur des octets possédés par l'appelant |
| `ContainerWriter`, `PackageWriter` (option `write`) | écriture déterministe | la cuisson |
| `condition`, `uncondition` (le type d'étiquette `Conditioning` est repris de `t3dd_io`, 017 partie 014 : un seul type) | format de préparation des textures et sa transformation à la cuisson (DEC-331) ; l'inversion de référence sert aux essais, l'inversion rapide est à 017 | — |
| `EmbeddedRegistryView` | registre embarqué, lu en place | le jeu |
| `TextTableView` | fichier de langue, lu en place | `t3dd_ui` |
| `FormatVersion` | versions des formats de ce design | — |
| `CookKind`, `CookInputs`, `CookOutputs`, `StepName`, `NeedInput`, `PlatformProfile`, `DepNature`, `QualityLevel` et les autres types du contrat | le contrat « cuisson » d'une sorte : tous dans `t3dd_asset` (couche 3), aucun type de `t3dd_cook` (partie 015, §4.2) | — |

**`t3dd_cook`** (couche 5).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `CookService` | le service : index, surveillance, planification, magasin, cache, livraison | le programme `t3dd-cook` ; fil `cook-plan` seul écrivain |
| `AssetRegistry`, `RegistrySnapshot`, `AssetEntry`, `DepEdge` (la nature d'un lien, `DepNature`, vient de `t3dd_asset`) | l'index et ses instantanés publiés | `cook-plan` écrit ; tout fil lit un instantané |
| `IndexStore` (trait objet) | persistance de l'index : instantané + journal à nous, ou `redb` (au banc) | le service |
| `SourceWatcher`, `WatchRoot`, `WatchState`, `ChangeHint` | surveillance et compaction | fil de `notify` (dépôt seulement), `cook-plan` (traitement) |
| `Scanner`, `ScanReport` | balayage de rattrapage | tâches de fond ; résultats à `cook-plan` |
| `Planner`, `ActionKey`, `ActionDesc`, `ActionTrace`, `ActionResult`, `CookRevision`, `Durability` | actions et leur mémoire | `cook-plan` |
| `ContentStore` (trait objet), `LocalStore` | magasin par contenu et carte d'actions | le service |
| `TeamCacheClient`, `CachePolicy` | cache d'équipe | le service |
| `WorkerPool`, `ImporterPool` | travailleurs et importeurs | le service |
| `CookKindImpl` des sortes de P4 (`texture`, `mesh`, `scene`, `sound`, `font`, `text_table`, `request_trace`) | cuiseurs de ce chantier | `src/kinds/**`, exécutés dans les travailleurs |
| `Packager`, `ReleaseManifest`, `DevTable` | livraison et table de développement | le service |
| `CookLink` (option `link`) | module des hôtes de développement | la piste de l'hôte, au lot de service |
| `IndexView`, `RegistryDocumentResolver`, `AssetBrowserSource` (option `view`) | vue de l'index dans l'éditeur | l'éditeur |

**`t3dd_import`** (couche 5).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `Translator` (trait objet), une réalisation par format | lecture d'une source vers le graphe neutre | le programme `t3dd-import` |
| `NeutralGraph`, `ImportNodeId`, `ImportNodeKind`, `ImportAttribute` | graphe neutre, sans gros volumes | écrit par l'importeur, gardé à côté de la source |
| `PayloadRef` | désignation d'une charge (sommets, pixels, échantillons) à extraire à la demande | le graphe |
| `ImportRecipeStep` (trait objet), `ImportRecipe` | étapes de recette : quels produits naissent, avec quels réglages | enregistrées par les modules ; exécutées dans le service (pures) |

**Règles de propriété.**

1. L'index, la carte d'actions et le magasin n'ont qu'un écrivain : le fil `cook-plan` du service.
2. Un travailleur ou un importeur ne possède que son dossier de dépôt, jusqu'à la fin de l'action.
3. Les fichiers du projet (fichiers d'identité, graphes gardés, collections) ne s'écrivent que par
   des commandes de classe `persist` du service, en fichier temporaire puis renommage, avec copie
   gardée de l'ancien (`keep_copies`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).
4. L'éditeur ne possède que sa vue ; il ne l'écrit qu'en appliquant le journal reçu.
5. Aucune donnée de jeu n'est en `Rc` ou `Arc` (D1).

### 3.4 Une modification de bout en bout

Exemple : la personne enregistre `rocher.png` dans son outil de dessin ; une scène ouverte l'emploie.

| Instant | Où | Ce qui se passe | Coût |
|---------|----|-----------------|------|
| t₀ | système | l'outil écrit `rocher.png` (troncature puis écriture) | — |
| t₀ + latence du système | fil de `notify` | un ou plusieurs événements ; le chemin est déposé dans la file bornée, `cook-plan` réveillé | quelques µs |
| t₀ + … | `cook-plan` | compaction : un chemin, une entrée de travail ; minuterie d'accalmie `watch.settle_ms` | O(1) |
| accalmie passée | `cook-plan` | `stat` : taille et date stables depuis `watch.settle_ms` ; date ≠ index → **changé** ; empreinte BLAKE3 de la source en tâche de fond (hachage parallèle par parties) | ≈ taille ÷ débit de BLAKE3 |
| empreinte différente | `cook-plan` | révision de niveau `source` +1 ; marque « sale » des actions dont la trace cite cette source (index inverse) | O(actions qui la citent) |
| aussitôt | `cook-plan` | l'éditeur montre la texture : action `texture` de niveau N0 (carte) en tête ; puis N1 ; N2 si `cook.texture.background_final` | — |
| N0 fait | travailleur avec carte | encodage à mode fixe sur la carte (partie 014, §3.42), mips compris | millisecondes à dizaines de ms (à mesurer) |
| sortie rangée | `cook-plan` | empreinte de sortie différente de l'ancienne → l'action « paquet » de l'asset se refait (assemblage seul) → `cook.package_written {asset, platform, level, output}` | ms |
| événement | `cook_link` de l'éditeur | `stream.replace(handle)` (017) ; permutation au lot de service | budget de 017 |
| N1, N2 | travailleurs | même chemin ; chaque niveau remplace le précédent ; le navigateur affiche le niveau | secondes |
| aval | `cook-plan` | les paquets qui citent la texture par **identité** ne changent pas (leur clé cite l'identité et la sortie de la texture n'entre que dans la clôture) : **zéro action en aval** ; la clôture se recalcule seulement à la livraison | 0 |

### 3.5 Très petite et très grosse machine (DEC-105, DEC-141)

Tout se lit au démarrage (DEC-148) : cœurs et niveaux (`t3dd_topology`), mémoire permise
(`MachineMemoryFacts`), présence d'une carte et de sa file de calcul (`t3dd_gpu`), type du système de
fichiers de chaque racine (`statfs`), limite des surveillances inotify (`/proc/sys/fs/inotify/max_user_watches`).

| Trait lu | Très petite machine (1 à 4 cœurs, 4 à 8 Gio, disque lent, sans carte de calcul) | Très grosse machine (64 cœurs et plus, plusieurs nœuds mémoire, 256 Gio, plusieurs cartes) | Comment le système monte |
|-----------|-----------|-----------|--------------------------|
| travailleurs | `cook.workers.count` `auto` = max(1, cœurs − 1 − cœurs gardés pour l'éditeur) ; sur un cœur : un travailleur, en classe `Idle` quand l'éditeur a la main | jusqu'à `cook.workers.max` (défaut 64) ; borne mémoire : un travailleur par `cook.workers.memory_min_bytes` de mémoire permise | règle : nombre de cœurs lu, mémoire permise lue ; aucun nombre de la machine de mesure n'est une règle |
| importeurs | `import.workers.count` `auto` = max(1, cœurs ÷ 4) (25 %, la part que prend Unity, `004-…` §2 ; à mesurer) | idem, borné par `import.workers.max` | idem |
| cœurs gardés pour l'éditeur | `cook.editor_reserved_cores` `auto` = 1 si cœurs ≤ 4, 2 au-delà | idem | l'éditeur ne voit jamais tous ses cœurs pris |
| balayage | `scan.threads` `auto` = min(8, cœurs) ; au-delà de 8 le noyau de macOS cesse de passer à l'échelle (`006-…` §4, bancs tiers) | 8 sous macOS, cœurs ÷ 2 ailleurs, au plus 32 | le banc `bench/balayage-demarrage` fixe la règle par système |
| aperçu sur la carte | sans carte de calcul : N0 **bloqué et dit** (`cook.texture.preview_gpu_unavailable`), N1 d'abord | une carte prend les aperçus ; les autres restent au rendu | la carte est lue par `t3dd_gpu` ; un appareil choisi par `cook.texture.preview_adapter` |
| mémoire d'une action | une texture 16K en N2 : la réserve dit si elle tient ; sinon l'action attend et c'est dit (`cook.action_waits_memory`) | plusieurs grosses actions à la fois | réserve en octets, jamais en nombre d'actions |
| index | 10⁵ assets ≈ 20 Mio ; tout en mémoire | 10⁶ et plus ; au-delà de `registry.memory_max_bytes`, étiquettes rares relues du disque | règle en fraction de la mémoire permise |
| surveillance | inotify : une surveillance par dossier ; au-delà de la limite lue, dossiers restants en balayage périodique, dit (`watch.limit_reached`) | idem | limite lue, jamais supposée |
| magasin | `cook.store.max_bytes` `auto` = min(64 Gio, 10 % du volume) (à mesurer) | idem | règle sur la taille du volume lue |

**Exemple sur la machine de mesure (M2 Max, à mesurer)** : 12 cœurs (8 rapides, 4 lents), 32 Gio ou
plus. La règle y donne 9 travailleurs, 3 importeurs, 8 fils de balayage, aperçu sur la carte Metal. Ce
chiffre ne vaut que pour elle.

### 3.6 Table des chemins (DEC-142, DEC-148)

Chaque chemin est choisi au démarrage du programme de cuisson par les capacités lues, se relit par
`cook.paths.get` et se force par `cook.path.force`. Un chemin absent est **bloqué et dit**, jamais
retiré. Le repli est toujours compilé et testé. Le programme de cuisson tourne sur les systèmes de
bureau (Windows, Linux, macOS) ; sur les consoles et les mobiles, seule la lecture du cuit existe (017),
et les colonnes le disent.

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| surveillance des fichiers | `ReadDirectoryChangesW` par `notify` ; tampon débordé = relecture du sous-arbre ; Xbox : pas de création de contenu | inotify par `notify`, une surveillance par dossier, limite lue ; Android : pas de création de contenu | FSEvents par `notify`, une racine récursive par point de surveillance, événements spéciaux traités, **plus un passage périodique borné** (`watch.macos_safety_scan_s`, DEC-295 (2)) ; iOS : pas de création | pas de création de contenu (kit) | web : aucune | balayage périodique (`PollWatcher` de `notify`, comparaison des dates) | macOS : mesuré ici ; Windows, Linux : conçus |
| balayage de rattrapage | `read_dir` + métadonnées (`FindFirstFileW` sous la bibliothèque standard, attributs rendus avec le nom) | `read_dir` + `statx` (bibliothèque standard) | `read_dir` + `stat` ; `getattrlistbulk` **plus tard**, par crate-frontière, si `bench/balayage-demarrage` montre un gain au-delà du bruit | — | — | `read_dir` + métadonnées partout | macOS : mesuré ici |
| identifiant de fichier (renommage) | `file-id` (index NTFS, numéro de volume) | `ino`, `dev` (`MetadataExt`) | `ino`, `dev` | — | — | empreinte du contenu | macOS : mesuré ici |
| accès exclusif (fin d'écriture) | ouverture sans partage (`OpenOptionsExt::share_mode(0)`, API sûre) : refusée tant qu'un autre l'écrit | sans objet : contrôle avant et après lecture | idem Linux | — | — | contrôle avant et après lecture (partout) | conçu ; macOS : mesuré ici |
| type de volume (local, réseau) | chemin UNC ou lettre réseau (lu au lot) `[à vérifier par le lot registre-cuisson-surveillance : interface sûre de la bibliothèque standard]` | `statfs` (`rustix`, API sûre) : NFS, CIFS, SMB, FUSE | `statfs` (`rustix`) : `smbfs`, `nfs`, `afpfs`, `webdav` | — | — | volume traité comme réseau si inconnu | macOS : mesurable ici |
| clonage de fichiers (export, paquetage) | ReFS, Dev Drive par `reflink-copy` (« non testé » par son auteur, option éteinte par défaut sous Windows) | btrfs, XFS (`FICLONE`) | APFS (`clonefile`) | — | — | copie | macOS : mesurable ici |
| aperçu de texture sur la carte (N0) | D3D12, file de calcul | Vulkan, file de calcul | Metal, file de calcul | — | — | N1 sur le processeur, dit | Metal : mesurable ici ; autres : conçus |
| encodeurs natifs (BC, ASTC) | x86-64 : astcenc invariant, `bc7enc_rdo`, `intel_tex_2` ; ARM64 Windows : `intel_tex_2` `[à vérifier par le lot registre-cuisson-encodeurs-natifs : objets ISPC précompilés pour aarch64-pc-windows]` | x86-64 et ARM64 | ARM64 (Apple) | — | — | l'encodeur sans objet précompilé est **bloqué et dit** ; la CI d'une autre architecture cuit pour elle | macOS : mesurable ici |
| protection de la vie privée (dossiers protégés) | sans objet | sans objet | Bureau, Documents, Téléchargements, iCloud Drive, volumes amovibles et réseau : refus du projet par défaut (DEC-332), état visible si forcé | — | — | balayage périodique et état « protégé » | macOS : mesurable ici (essai sur machine propre) |
| cuisson des plateformes cibles | toutes depuis toute machine de bureau | idem | idem | profil de plateforme dans le dépôt du constructeur (DEC-148, point 4) | web : profil réservé (P8) | — | conçu |

### 3.7 « Elle fait, nous faisons » : l'architecture

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|--------------------------------|--------------|--------------|---------------|
| un planificateur unique sur le fil de jeu, qui charge des objets d'éditeur (`AST-F1`, §6 de la spec) | un fil de planification sans objet chargé ; travailleurs à part | débit qui suit les cœurs ; aucune collecte | `bench/cmp-cuisson` |
| multi-processus qui recopie tout le chargement par processus, coûts constants 3 et 1 (§6) | une action = des empreintes ; un travailleur ne lit que ses entrées ; pas de « chargement » | aucun travail répété entre travailleurs | `bench/cmp-cuisson` |
| un service local externe lancé par l'éditeur, mort avec lui (§6) | programme de cuisson qui garde son index après la fermeture (DEC-332) | rouvrir l'éditeur ne coûte rien | `bench/balayage-demarrage` |
| importeur dans l'éditeur (`AST-F22`) | importeurs à part | panne isolée | essai `translator_crash_leaves_editor_running` |
| cuisson à la volée par messages propres (§16 de la spec) | la même commande `cook.request` pour tous | un seul chemin | essai `cook_request_moves_to_front` |
| verrou de cache local à la machine, cache sur un partage sans exclusion (`CL-34`) | index par machine, hors du dépôt | aucun cache corrompu entre machines | essai `index_lives_in_user_cache` |

### 3.7.1 Le protocole entre le service et un travailleur

Les messages passent par le transport commun (`ChildTransport` : un appel, une enveloppe de réponse) ;
aucun protocole à nous de plus. Les octets lourds ne voyagent jamais dans l'enveloppe : ils sont dans le
magasin (entrées) ou dans le dossier de dépôt (sorties).

| Message | Sens | Contenu | Réponse |
|---------|------|---------|---------|
| `cook.worker.hello` | service → travailleur, au lancement | version du programme, empreintes des cuiseurs attendues | empreintes des cuiseurs du travailleur ; une différence arrête le travailleur (`cook.worker_mismatch`) |
| `cook.worker.run` | service → travailleur | `ActionDesc`, octets canoniques de la recette, liste des entrées (empreinte, chemin en lecture dans le magasin), dossier de dépôt, réserve mémoire | `Done { outputs, trace, messages, duration_us }`, `Need { input }`, `Failed { code, data }` |
| `cook.worker.provide` | service → travailleur, après un `Need` | l'entrée demandée (empreinte, chemin) | la suite de l'action, même forme que `run` |
| `cook.worker.cancel` | service → travailleur | numéro de l'action | « arrêtée » ou « trop tard » ; l'action en cours vérifie l'annulation entre deux morceaux de travail |
| `cook.worker.stop` | service → travailleur | — | fin propre ; sinon l'arbre du processus est arrêté par le transport |

**Une action suspendue** (`Need`) ne garde rien chez le travailleur : quand l'entrée arrive, l'action
repart de son début avec l'entrée fournie (planificateur à reprise, `003-…` §2) ; le coût d'une reprise
est borné par la règle « une sorte déclare ses dépendances découvrables dans son premier pas » (le pas
`scan_dependencies` de l'import, §3.39 de la partie 014).

### 3.7.2 Les états d'une action

| État | Entrée | Sortie |
|------|--------|--------|
| `Clean` | vérifiée à jour à la révision courante | une entrée de sa trace change (marque descendante) |
| `Marked` | une entrée a peut-être changé | demandée : vérification montante |
| `Verifying` | demandée | une trace gardée concorde (`Clean`, servie) ou aucune (`Queued`) |
| `Queued` | à exécuter, en attente d'un travailleur et de sa mémoire | un travailleur libre dont la réserve la tient |
| `Running` | chez un travailleur | `Done`, `Need`, `Failed`, annulation |
| `Suspended` | `Need` : attend une entrée amont | l'entrée est prête : `Queued` |
| `Failed(code)` | échec nommé | une entrée de sa trace change, ou `cook.run` la redemande |
| `Cancelled` | `job.cancel` | une nouvelle demande |

Chaque état garde l'instant d'entrée (horloge monotone) ; `cook.status` rend les comptes par état ;
`cook.plan` rend, pour chaque action marquée, l'entrée qui la marque.

### 3.7.3 Les codes d'erreur du domaine

| Code | Sens |
|------|------|
| `cook.service_lost` | le transport vers le programme de cuisson est tombé ; relancé au prochain appel |
| `cook.worker_crashed {exit_code, action}` | un travailleur s'est arrêté pendant une action |
| `cook.worker_mismatch` | empreintes de cuiseurs différentes entre le service et le travailleur |
| `cook.action_waits_memory {needed, reserve}` | une action attend une réserve assez grande |
| `cook.kind_without_fingerprint` | une sorte sans empreinte calculée ne s'enregistre pas |
| `cook.raw_output_refused` | une sortie non cuite proposée à un paquet |
| `cook.parent_missing {asset, parent}` | instance sans parent |
| `cook.nondeterministic {kind, step, subject, output, first_diff_offset}` | mode vérifié |
| `cook.release_control_differs {packages}` | contrôle complet différent |
| `cook.release_dependency_missing {package, dependency}` | clôture hors du manifeste |
| `cook.release_key_missing` | livraison sans graine de signature |
| `cook.team_cache_disabled {p90_ms}` | cache d'équipe trop lent, coupé |
| `cook.texture.preview_gpu_unavailable` | aperçu sur la carte bloqué |
| `asset.not_found`, `asset.id_duplicate`, `asset.project_in_protected_folder`, `asset.path_case_clash` | index et identité |
| `asset.format_version_unknown` | format de conteneur inconnu |
| `import.unsupported_format`, `import.folder_read_only`, `import.file_locked`, `import.name_taken`, `import.already_importing`, `import.translator_crashed`, `import.dependency_missing` | import |
| `watch.limit_reached`, `watch.root_lost`, `watch.reread` | surveillance |

### 3.7.4 Ce que ce design ne suppose pas (DEC-148)

- Ni un système de fichiers donné : la résolution des dates, le clonage, l'identifiant de fichier et le
  type de volume sont lus par racine.
- Ni une carte de calcul : l'aperçu N0 est bloqué et dit sans elle.
- Ni un nombre de cœurs : travailleurs, importeurs et fils de balayage suivent des règles lues.
- Ni une architecture : les encodeurs natifs sans objet pour une architecture sont bloqués et dits ;
  la CI de cette architecture cuit pour elle.
- Ni un réseau : le cache d'équipe est une option ; sans lui, tout se cuit localement.
- Ni la machine de mesure : aucun de ses chiffres n'est une règle ; ils ne paraissent qu'en exemple.

### 3.7.5 Où vivent les fichiers

| Fichier | Où | Sous git ? | Écrit par |
|---------|----|:---:|-----------|
| source (`rocher.png`) | projet | oui (LFS pour les lourds, DEC-145) | l'outil de création de la personne |
| fichier d'identité (`rocher.png.t3dd`) | projet, à côté de la source | oui (texte, pilote de fusion) | le service, commandes `persist` |
| graphe gardé (`rocher.png.t3dd-graph`) | projet, à côté de la source | oui (binaire) | le service, à l'import |
| collections partagées | `<projet>/.t3dd/collections/` | oui | le service |
| collections locales | dossier de données de la personne | non | le service |
| index, carte d'actions, magasin, tables de développement, vignettes | `<cache de la personne>/t3dd/cook/<empreinte du projet>/` | non | le service |
| conteneurs livrés, manifeste | dossier `out` de `cook.release` | non | le service |
| graines de signature, clés de chiffrement | hors du dépôt (`cook.release.key_seed`, `cook.release.key_file`) | jamais | la personne |
