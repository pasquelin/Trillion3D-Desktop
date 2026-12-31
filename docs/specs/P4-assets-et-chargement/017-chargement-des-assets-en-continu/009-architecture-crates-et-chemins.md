# chargement — 3. Architecture : crates, données, une image, machines, chemins
Index : [chargement](007-chargement-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Quatre étages, chacun avec un propriétaire unique de ses données :

```text
 demandeurs (scène, systèmes, commandes, rendu, son, monde)
        │  load / demand / set_priority / cancel          (tout fil, anneau borné)
        ▼
 ┌────────────────────── t3dd_streaming ───────────────────────┐
 │  AssetLoader          : tickets, clôtures, étapes, publication│
 │  ResidentTable        : AssetHandle → état, comptes, version  │
 │  ResidencyManager     : budgets, priorités, clients, époques  │
 │  ColdStore            : étage froid sur SSD (après brevets)   │
 └───────────────┬───────────────────────────────▲─────────────┘
                 │ ExtentRead (lot)             │ fins de lecture (file de fin)
                 ▼                               │
 ┌──────────────────────── t3dd_io ──────────────┴─────────────┐
 │  ReadService (fil t3dd-io-dispatch) : files par classe, âge  │
 │  ReadPath : fils pread | Metal IO | io_uring | anneau Windows │
 │             | DirectStorage | kit | fetch du navigateur       │
 │  Sources  : LocalFile | Download | ColdStore                  │
 │  Décodage : tâches de fond (processeur) | carte (chargement)  │
 │  Intégrité: BLAKE3 par étendue, Ed25519 par table, AEAD       │
 └──────────────────────────────────────────────────────────────┘
                 │ octets décodés, écrits en place
                 ▼
   destinations : tampon possédé (processeur), tranche de l'anneau d'envoi,
                  bloc d'un tas de streaming (GPU), région de texture
```

- **`t3dd_io`** ne connaît ni les assets ni les paquets : il lit des **étendues** (source, décalage,
  taille, codec, empreinte) vers une **destination**, avec une **classe**, une **échéance**, un
  **demandeur** et un **jeton d'annulation**. Il sert aussi la scène (P1), la géométrie dense (P3),
  l'étage froid et la source téléchargée.
- **`t3dd_streaming`** connaît les paquets (par l'interface de lecture du format de `t3dd_asset`, 018),
  leurs dépendances, leurs charges diffusées et les budgets.
- **Aucun étage n'attend un autre** : les fins remontent par des files, lues au point de service ou par
  les tâches qui en dépendent.

### 3.2 Module au choix ou socle (DEC-101)

**Deux modules au choix, actifs par défaut dans un nouveau projet.**

| Module | Contenu | Actif par défaut ? | Pourquoi |
|--------|---------|:---:|----------|
| `io` | `t3dd_io` : lecture, décodage, intégrité | oui | tout jeu lit des fichiers ; sans lui, la scène retombe sur sa lecture bloquante de P1 (famille de service) |
| `streaming` | `t3dd_streaming` : chargeur, résidence | oui | tout jeu cuit charge des paquets |
| options de `io` : `io-download` | source téléchargée (partie 013) | **non** | demande un réseau et une adresse de distribution ; un jeu hors ligne ne l'embarque pas |
| options de `streaming` : `stream-cold-tier` | étage froid (partie 012, §3.35) | **oui sur les plateformes qui ont un SSD écrivable lu au démarrage**, sinon éteinte et dite | gain de mémoire ; bloquée tant que le conseil en brevets n'a pas lu (DEC-214, DEC-329) : jusque-là, l'option existe, éteinte, avec sa raison |
| options de `streaming` : `stream-traces` | enregistrement et rejeu des traces | oui | aucune coupure floue ; l'enregistrement seul est réservé aux sorties de développement |

**Ce qui se passe quand le projet ne prend pas `streaming`** : ses commandes `stream.*` n'existent pas
(`module_absent`) ; un `AssetRef` d'une scène reste « non chargé » (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.10) ; le rendu dessine
ses replis (texture par défaut) ; rien d'autre ne casse. **Quand le projet ne prend pas `io`** :
`streaming` ne peut pas être pris (dépendance déclarée), et la scène lit par sa tâche bloquante de P1.

**Pris mais éteint pendant le jeu** (`stream.enabled = false`) : aucune tâche, aucun réveil, aucune
lecture ; les assets déjà résidents restent servis ; coût : une lecture atomique par point de service.
Essai `disabled_streaming_costs_nothing`.

### 3.3 Crates, types et propriété des données

**`t3dd_io`** (couche 2, P4, design `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` dans `tools/crates.tsv` : le lot `io-socle`
change cette colonne pour ce fichier de tête).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `ReadService` | le service : anneau de dépôt, files par classe, chemins, réserve de tampons, comptes | le module `io` ; ses files, le fil `t3dd-io-dispatch` seul |
| `ExtentRead` | une demande d'étendue : `IoSourceId`, `offset: u64`, `disk_len: u32`, `decoded_len: u32`, `codec: BlockCodec`, `digest: Option<ContentHash>` (`ContentHash` de `t3dd_collections`, BLAKE3 de 32 octets, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.4), `seal: Option<SealRef>`, `dest: Destination`, `class: ReadClass`, `deadline: Nanos`, `requester: Requester`, `cancel: CancelToken` | l'appelant jusqu'au dépôt, puis le service |
| `IoTicket` | poignée générationnelle d'une demande déposée | l'appelant ; copie libre |
| `ReadClass` | `Blocking`, `Visible`, `Soon`, `Prefetch`, `Background` | — |
| `IoSourceId`, `SourceKind` | une source montée : `LocalFile` (un conteneur, ou une table de développement de 018 à plusieurs fichiers), `Download`, `ColdStore` | le service (table des sources) |
| `ReadPathKind` | énumération des chemins natifs : `ThreadPool`, `MetalQueue`, `Uring`, `WindowsRing`, `DirectStorage`, `ConsoleKit`, `BrowserFetch` | choisi au démarrage, relu par commande |
| `ReadPath` | trait que chaque chemin implémente (partie 014, §4.1) | le service |
| `BlockCodec` | `None`, `Lz4`, `Zstd { dict: Option<u16> }`, `Gdeflate`, `ReservedNeural` | — |
| `Destination` | `Owned(BufferLease)`, `Upload { bytes }` (écrit dans l'anneau d'envoi par le rappel `upload_write` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8 ligne 110 : aucune tranche ne sort de l'anneau ; le résultat rend la plage `BufferRange`), `HeapRange(Placement, u64)` (`Placement` de `t3dd_gpu`, `memory/kinds.rs`), `TextureRegion(TextureRegion)` (`TextureRegion` de `t3dd_gpu`, `tape/format.rs`) | l'appelant prête, le service écrit, l'appelant reprend à la fin |
| `ReadBufferPool` | tampons de lecture alignés, réservés au démarrage | le service |
| `DecodePlacement` | `Cpu`, `Gpu` : où se décode une étendue | décidé par demande, d'après `io.decode.gpu_when` et la calibration |
| `IoCalibration` | les mesures du démarrage : latence aléatoire, profondeur utile, débit des décodeurs, débit du décodage sur la carte | le service ; gardées dans le dossier de cache de l'utilisateur, par empreinte de la machine |
| `IntegrityPolicy` | quand vérifier l'empreinte d'une étendue | réglage |

**`t3dd_streaming`** (couche 3).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `AssetLoader` | les demandes de chargement, les tickets, les clôtures, les étapes | le module `streaming` ; ses tables vivent dans le module, touchées par le lot de service et par les tâches qui ne possèdent que leurs entrées |
| `AssetLoadTicket` | poignée générationnelle d'une demande de chargement | l'appelant |
| `LoadState` | `Queued`, `Reading`, `Preparing`, `Installing`, `Published`, `Failed(ErrorCode)`, `Cancelled` | — |
| `ResidentTable` | `AssetHandle` → état, version, comptes de détenteurs, niveau résident, mémoire par genre | le module ; écrite au lot de service seulement ; lue sans verrou par une **copie publiée**, de la façon dont `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` publie ses tables lues par les commandes (`004-point-de-service-et-publication.md`, A38.15 (h) : table refaite hors du chemin d'une image et échangée d'un coup par `arc-swap`, déjà dans l'espace de travail) ; ici, trois copies réservées tournent : le point de service où la table a changé écrit dans la copie que plus aucun lecteur ne tient, puis l'échange ; rien ne change, rien n'est publié ; aucune allocation en régime |
| `RuntimeKind` | la moitié « runtime » du contrat d'un type d'asset : `prepare`, `install`, `release`, `swap` (le trait de la partie 014, §4.2 ; la liste des charges diffusées vient de la table du conteneur, F-5, pas du trait) | chaque module qui déclare un type (rendu, son, physique…) ; enregistré dans la table des types de 018 |
| `ResidencyManager` | budgets, priorités, époques, demandes de niveaux | le module |
| `ResidencyClient` | trait objet d'un client (textures, maillages, sons, géométrie dense, texture virtuelle) | chaque module client |
| `ViewSet` | vues de l'image : origine, orientation, champ, taille en pixels, vitesse, poids ; type déclaré ici | **rempli et publié par le rendu** (`ResidencyManager::publish_views`), lot `raccord-rendu-vues` (§13.3 de la partie 015) |
| `VisibleSetVersion` | version de la liste visible ; type déclaré ici | **publiée par le rendu** après son tri des visibles, même lot |
| `ColdStore` | l'étage froid (fichier de blocs, index, quota) | le module, option `stream-cold-tier` |
| `RequestTrace` | une trace enregistrée (unités demandées, instants relatifs à un repère) | asset cuit (018 l'écrit dans le paquet du niveau) |

**Règles de propriété.**

1. Une demande déposée appartient au service jusqu'à sa fin ; l'appelant ne garde qu'un ticket.
2. Une destination est **prêtée** au service ; elle revient à l'appelant par la fin. Une destination de
   la carte (tranche, bloc, région) n'est lue par la carte qu'après la coupure qui suit la fin (D8).
3. Les tables du chargeur et de la résidence ne sont écrites qu'au lot de service (nœud exclusif) ; les
   tâches de préparation possèdent leurs entrées et rendent leurs sorties par la file de fin
   (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.13, « possède ses entrées et ses sorties »).
4. Aucune donnée de jeu n'est en `Rc` ou `Arc` (D1) ; les poignées sont générationnelles.

### 3.4 Une image de bout en bout

Exemple : la caméra tourne ; une texture à mi-distance devient visible ; son mip 2 manque.

| Instant | Où | Ce qui se passe | Coût |
|---------|----|-----------------|------|
| image N, simulation | systèmes de jeu | la caméra bouge ; `ViewSet` neuf publié | — |
| image N, rendu | rendu | le tri des visibles de l'image N−1 est publié (version v) | déjà payé par le rendu |
| image N, lot de service | nœud parallèle « résidence » | l'époque des vues a changé (déplacement > seuil) : chaque client recalcule ses unités touchées (liste des visibles v, vues N, prédiction) ; la texture veut le mip 2 ; le budget le permet | borné par `stream.residency.budget_fraction` de la période ; parallèle par client |
| image N, même nœud | `ResidencyManager` | une demande de niveau, classe `Visible`, échéance = maintenant + `stream.deadline.visible_ms` ; dépôt dans l'anneau de `t3dd_io` | aucune allocation |
| image N, aussitôt | fil `t3dd-io-dispatch` | réveil ; la demande entre dans le tas `Visible` ; un tampon libre ; le chemin soumet la lecture de l'étendue du mip 2 (alignée sur 16 Kio) | quelques µs |
| image N à N+1 | disque | lecture (environ 0,1 ms pour 256 Kio sur un SSD rapide) | aucun cœur sur les chemins natifs ; un fil bloqué sur le repli |
| image N+1 | tâche de fond | décodage zstd ou LZ4 droit dans le bloc du tas de streaming (chemin éparse) ou dans une tranche de l'anneau d'envoi | un pas de fond ≤ `task.background_step_budget_fraction` de la période |
| image N+1, lot de service | nœud exclusif « installation » | chemin éparse : la carte reçoit la liaison des tuiles du mip 2 (encodeur d'état des ressources, groupée par image) et la copie ; le seuil de mip minimal de la texture passe à 2 dans la table des ressources | borné |
| image N+2 | carte | la copie et la liaison sont faites avant la passe qui échantillonne (coupure de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9) | — |

Réaction visée : la demande part dans l'image du changement ; le mip est montré deux images plus tard au
plus si le disque suit. `bench/stream-reaction` publie le nombre d'images entre le changement de vue et
le dépôt de la demande (cible : 0 ou 1), et entre le changement et l'affichage.

### 3.5 Très petite et très grosse machine (DEC-105, DEC-141)

Tout se lit au démarrage (DEC-148) : nombre et niveaux de cœurs (`t3dd_topology`), page et mémoire
(`MachineMemoryFacts`), budget GPU (`gpu.memory.budget_bytes`), latence et profondeur utile du disque
(calibration), présence des chemins natifs, mémoire unifiée ou non (`gpu.unified_memory`).

| Trait lu | Très petite machine (1 à 4 cœurs, un niveau, pages de 4 Kio, 2 à 4 Gio, disque lent, téléphone) | Très grosse machine (64 cœurs et plus, plusieurs nœuds mémoire, plusieurs GPU, SSD de 14 Go/s, écrans à 240 Hz) | Comment le système monte |
|-----------|-----------|-----------|--------------------------|
| cœurs | décodage par la famille de service (un cœur au moins) et par la famille d'image entre deux exécutions ; aucun fil de décodage dédié | autant de décodages que de travailleurs ; aucun plafond à quatre (EX-19) | suit `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.3 |
| fils de lecture (repli) | `io.read.threads` `auto` = profondeur utile mesurée, au moins 1 ; sur un cœur, 1 fil, le répartiteur dort | jusqu'à `io.read.threads_max` (défaut 32) | la calibration mesure le débit à 1, 2, 4… lectures en vol et garde le plus petit nombre qui atteint `io.calibration.depth_target_fraction` (défaut 0,95) du meilleur |
| page | tampons alignés sur 4 Kio | 16 Kio (Apple), 64 Kio (certains ARM) | `page_bytes` lu ; l'alignement d'une étendue est `F_ALIGN` = 16 Kio, multiple de chaque page connue ; une page lue plus grande que 16 Kio (64 Kio) fait lire le bord en plus, compté (`io.read.align_waste_bytes`) |
| mémoire | budget processeur petit ; étage froid utile si le SSD existe ; réserve de tampons réduite par la règle (`io.read.pool_bytes` dérivé de la mémoire permise) | gros budgets ; nœuds mémoire : les tampons d'un fil de lecture sont pris dans la réserve du nœud de ce fil quand l'ordonnanceur expose les nœuds (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.15) | règles en fraction de la mémoire permise lue |
| GPU | GPU intégré : décodage sur la carte **perdant** en général (0,66 Go/s contre 6,21 sans compression) : la calibration le refuse | plusieurs GPU : un tas de streaming par appareil, un budget par appareil ; une ressource demandée par deux appareils est lue une fois, envoyée deux fois | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8 (`multi_gpu`) |
| disque | latence aléatoire élevée (disque à plateau, carte SD) : l'ordre par place s'allume (`io.queue.order = auto`) ; profondeur faible | profondeur jusqu'au plafond `io.read.max_in_flight_cap` (défaut 64), lectures de 1 Mio permises (`io.read.max_raw_bytes`) | calibration au démarrage, relue sur commande |
| cadence | 30 à 60 Hz : la part du streaming suit la période, plus de temps par image | 240 Hz : 4,2 ms par image ; la même part donne moins de temps par image, plus d'images par seconde | toutes les parts sont des fractions de la période (Q-3) |

**Exemple sur la machine de mesure (M2 Max, à mesurer)** : 8 cœurs rapides et 4 lents ; pages de
16 Kio ; mémoire unifiée ; Metal 4 ; textures éparses (Apple8). La règle y donne, avant calibration,
4 fils de lecture et 8 travailleurs de décodage pendant un chargement. Ce chiffre ne vaut que pour elle.

### 3.6 Table des chemins (DEC-142, DEC-148)

Chaque chemin est choisi au démarrage par les capacités lues, se relit par `io.paths.get` et
`stream.paths.get`, se force par `io.path.force` et `stream.path.force`. Un chemin absent est **bloqué et
dit**, jamais retiré. Le repli est toujours compilé et testé.

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| lecture à file profonde | DirectStorage 1.4 (lecture vers mémoire du processeur et vers la carte) ; sinon anneau d'E/S de Windows (build 22000 et plus) ; Xbox : DirectStorage de la console | Linux : `io_uring` avec tampons et fichiers enregistrés, sans interrogation, si l'anneau se crée (essai au démarrage) ; Android : refusé par le système (seccomp) → repli | groupe de fils `pread` sans cache du système (`F_NOCACHE`) ; Metal IO en lot (`MTLIOCommandQueue`) ; le banc choisit le défaut | interface du kit (dépôt à part) | web, chemin 2 : `fetch` du navigateur | groupe de fils `pread` (Unix) ou `ReadFile` positionné (Windows) | macOS : mesuré ici ; le reste : conçu sans être mesuré |
| lecture sans cache du système | DirectStorage : sans tampon (BypassIO quand il passe, état lu et dit) ; repli : `FILE_FLAG_NO_BUFFERING` | `O_DIRECT` si le système de fichiers l'accepte (essai à l'ouverture) | `F_NOCACHE` | kit | — | lecture avec cache, comptée (`io.read.cached_bytes`) | macOS : mesuré ici ; autres : conçus |
| lecture d'un fichier droit dans la carte (`[file_to_gpu]` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | DirectStorage vers tampon ou texture | aucune | Metal IO `load_texture`, `load_buffer` (pour les étendues sans codec) | kit | — | lecture vers la mémoire du processeur puis envoi par l'anneau | Metal : mesurable ici ; DirectStorage : conçu |
| décompression sur la carte, pendant les chargements | DirectStorage : GDeflate et zstd sur la carte | `VK_EXT_memory_decompression` si lue ; sinon le noyau de calcul GDeflate du rendu (`gdeflate.slang`) | le noyau de calcul GDeflate du rendu (Metal) ; la décompression de Metal IO **n'est pas employée** (§8 de la tête) | décompresseur matériel du kit | aucune | décodage sur le processeur | conçu sans être mesuré ; Metal : noyau mesurable ici |
| texture à résidence partielle (`[sparse]`) | ressources réservées, palier lu | liaison éparse (`sparseResidencyImage2D`), tuiles standard de 64 Kio | textures éparses (Apple6 et plus) ; éparse à placement (Metal 4, Apple8 et plus) | kit | aucune | recréation placée dans un tas de streaming, copie sur la file de copie (code dans `t3dd_streaming`) | **les deux chemins vivent dans `t3dd_streaming`, livrés dès P4** (DEC-336, DEC-167) ; Metal : mesurable ici ; autres : conçus |
| file de copie | file de copie | famille de transfert | encodeur de copie sur une file à part | kit | — | file principale | selon `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| signal de pression mémoire | budget de `QueryVideoMemoryInfo` et sa notification (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; pression du processeur (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | `VK_EXT_memory_budget` si présent ; pression du processeur | `recommendedMaxWorkingSetSize` ; signal de pression d'Apple (`t3dd_apple_pressure_signal`) | kit | stockage du navigateur | budget fixe dérivé de la mémoire permise, relu par intervalle | macOS : mesuré ici |
| SSD écrivable pour l'étage froid | dossier de cache de l'utilisateur, volume lu | idem ; Android : stockage interne de l'application | dossier de cache de l'utilisateur (`t3dd_user_folders`) | kit (stockage de sauvegarde ou de cache du constructeur) | stockage du navigateur : refusé, dit | étage froid éteint, dit | conçu ; macOS : mesurable ici |
| transport du téléchargement | HTTP/2 et HTTP/1.1 par `hyper` ; chiffrement par `rustls` (DEC-336) | idem | idem | kit (réseau du constructeur) | `fetch` | HTTP/1.1 sans chiffrement, intégrité par signature et empreintes (partie 013, §3.42) | mesurable ici (serveur local du banc) |
| classe de fil | priorité de fil (`gdt-cpus`) | gentillesse (Linux) ; Android : idem | classe de qualité de service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | kit | — | classe par défaut, état « dégradé » dit | macOS : mesuré par l'ordonnanceur |

Les chemins de PlayStation et de Xbox vivent dans des dépôts à part, sous la licence du constructeur
(DEC-148, point 4) ; l'interface qu'ils remplissent est `ReadPath` et `ResidencyClient`, écrite ici.

### 3.6.1 Comment un chemin est choisi au démarrage

1. Le module `io` lit les capacités : système, version, chemins natifs (création d'essai d'un anneau,
   d'une file Metal IO, d'une fabrique DirectStorage), système de fichiers du dossier du jeu
   (`O_DIRECT` accepté ?), état BypassIO.
2. Il lit la calibration gardée pour l'empreinte de la machine (modèle de processeur, carte, pilote,
   volume du jeu) ; si elle manque ou si l'empreinte a changé, **le premier chargement part tout de suite avec les défauts
   déclarés** (`io.calibration.start_depth` = 4, `io.calibration.start_order` = `priority_only`, décodage sur le processeur), et **la mesure se fait pendant
   ce chargement, sur ses propres lectures et ses propres décodages** (mesure passive : latence et débit de
   chaque lecture, débit de chaque tâche de décodage) ; les valeurs mesurées prennent effet dès qu'elles
   sont sûres (`io.calibration.min_samples` lectures, défaut 256), au milieu du chargement si possible.
   Seul ce que le chargement n'a pas exercé (un décodeur qu'il n'a pas employé, le décodage sur la carte)
   se mesure sur le jeu d'étendues témoin (F-17), dans la même phase, sous `io.calibration.budget_ms`
   (défaut 200 ms au total, en pas). **Écart dit** : ce premier chargement, sur une machine neuve, part avec
   les défauts. **Pourquoi c'est le meilleur pour l'utilisateur** : mesurer avant ce chargement retarderait
   la première image de jusqu'à 200 ms à chaque changement d'empreinte, pour un gain borné (la profondeur 4
   atteint déjà la saturation de 4 à 8 lectures mesurée sur SSD rapide) ; la mesure passive ne
   coûte rien et rattrape le reste pendant le chargement même.
3. Il choisit le chemin le mieux classé par la calibration parmi les chemins disponibles ; un chemin
   forcé par réglage l'emporte, et le statut le dit.
4. Il publie `io.paths` (chemin, état, raison) et émet `io.calibrated`.

**Ce que la calibration mesure** (chaque mesure est bornée, en pas, annulable ; elle ne lit que des
fichiers du jeu, jamais un fichier d'essai écrit, F-17) :

| Mesure | Comment | Sert à |
|--------|---------|--------|
| latence aléatoire à profondeur 1 | les lectures du premier chargement ; à défaut, `io.calibration.latency_probes` lectures (défaut 64) de `io.calibration.latency_probe_bytes` (défaut 16 Kio, `F_ALIGN`) à des places tirées dans les conteneurs | `io.queue.order = auto` |
| débit à profondeur 1, 2, 4, 8, 16 | les lectures du chargement, la profondeur montée par paliers pendant qu'il tourne | `io.read.threads` et `io.read.max_in_flight` `auto` |
| débit de chaque décodeur | décodage d'un jeu d'étendues témoin (BC7, ASTC, géométrie, son) du paquet de démarrage, produit par la cuisson de 018 (F-17) | choix du chemin de décodage, prévision du budget |
| débit du décodage sur la carte | même jeu, sur la file de fond, dans la même phase de chargement | `DecodePlacement::Gpu` permis ou non |

**Le fichier de calibration** (`<cache de l'utilisateur>/t3dd/io-calibration.bin`, un par empreinte de
machine ; écrit d'un bloc dans un fichier temporaire puis renommé ; relu au démarrage) :

| Champ | Taille | Contenu |
|-------|--------|---------|
| magique, bourrage, version | 9 + 1 + 2 octets | `T3DDIOCAL` (9 octets), un octet nul, version du format |
| empreinte de la machine | 32 octets | `ContentHash` de (processeur, carte, version du pilote, identifiant du volume du jeu) |
| date | 8 octets | `UtcTime` (audit seulement) |
| latence aléatoire | 4 octets | µs, médiane |
| débits par profondeur | 5 × 4 octets | Mo/s à 1, 2, 4, 8, 16 lectures en vol |
| débits par décodeur | n × (2 + 4) octets | identifiant du décodeur, Mo/s décodés |
| débit de la carte | 4 octets | Mo/s, 0 si refusée |
| empreinte du contenu | 32 octets | `ContentHash` des champs ci-dessus ; un écart fait refaire la calibration |

### 3.6.2 Ce qui n'est pas supposé (DEC-148)

- Ni mémoire unifiée : une carte séparée a un tas de streaming dans sa mémoire, l'envoi passe par une
  copie (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8) ; une machine unifiée écrit droit.
- Ni SSD : un disque à plateau, une carte SD, un disque réseau sont des cas lus (latence) ; l'ordre par
  place et la profondeur s'y adaptent ; l'étage froid ne s'allume que si son volume est plus rapide que la
  source mesurée.
- Ni taille de page : lue.
- Ni un seul GPU : un budget par appareil.
- Ni réseau : la source téléchargée est une option.
