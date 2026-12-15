# gpu — Frontières non Rust … Les `unsafe` de structure (amendement 1, lignes 25 à 27)
Index : [gpu.md](../gpu.md)

### Frontières non Rust

Parler à Metal, à Vulkan et à Direct3D 12, c'est appeler du code qui n'est pas du Rust. Les
trois écrits de DEC-083 suivent ; le design **propose** les crates-frontière, l'agent qui
conduit le chantier les inscrit s'il le juge, dossier fait (DEC-086).

**Ce qui a été cherché, le 2026-11-27.** Recherches sur le web (requêtes, sans nom de projet) :
« safe Rust bindings Metal 4 MTL4CommandQueue crate » ; « safe Vulkan wrapper Rust
VK_EXT_descriptor_heap support crate » ; « safe Rust wrapper Direct3D 12 crate without
unsafe 2026 » ; puis lecture des fiches crates.io, de la documentation docs.rs et des dépôts
de chaque piste trouvée.

| Piste sans `unsafe` à notre charge | Source (consultée le 2026-11-27) | Ce qu'elle fait | Pourquoi elle ne convient pas |
|------------------------------------|----------------------------------|-----------------|-------------------------------|
| `wgpu` 30.0.2 (MIT OR Apache-2.0), interface sûre au-dessus des trois API | https://crates.io/crates/wgpu ; https://docs.rs/wgpu/30.0.2/wgpu/ | sûre, mûre, multiplateforme | **sur les capacités seules** : elle suit chaque ressource et choisit pour nous ce que ce design doit choisir : pas de Metal 4 (tables d'arguments, ensembles de résidence posés sur la file, barrières de file), pas de tas de descripteurs Vulkan, pas de files multiples à compteurs exposées, pas d'alias placés, pas de tampon indirect encodé par le GPU ; la stack la réserve à l'export (« jamais comme socle »). L'écart de vitesse que l'étude Blade lui mesure (enregistrement 1,3 à 5,9 fois plus coûteux sur six charges, B1, étude GPU §2.11) n'est qu'un appoint : un gain de vitesse ne justifie un `unsafe` qu'en dernier recours et par **notre** banc (DEC-086), et le rejet tient sans lui |
| `wgpu-hal` 30.0.2 | https://docs.rs/wgpu-hal/30.0.2/wgpu_hal/ | la couche sous `wgpu`, sans suivi | son API est elle-même **non sûre** (sa documentation : « une mauvaise utilisation cause souvent un comportement indéfini », exigences de sûreté « pas entièrement documentées ») : l'`unsafe` resterait chez nous, avec un modèle qui n'est pas le nôtre |
| `vulkano` 0.35.2 (MIT OR Apache-2.0), Vulkan sûr | https://crates.io/crates/vulkano ; https://docs.rs/vulkano/0.35.2/vulkano/ | sûr | Vulkan seul ; dernière publication en août 2025 ; suivi des ressources ; ni tas ni tampon de descripteurs trouvés dans sa documentation |
| `vulkane` 0.30.9 (MIT OR Apache-2.0), Vulkan généré du registre avec une couche sûre | https://crates.io/crates/vulkane ; https://docs.rs/crate/vulkane/latest | couche sûre à possession automatique, jeux de descripteurs, tampon de descripteurs, sémaphores à compteur, rendu dynamique | crate née en avril 2026, dizaines de versions par mois ; sa couche sûre ne dit rien du tas de descripteurs, des commandes générées ni du mesh, et renvoie au reste par une **échappée non sûre** ; Vulkan seul |
| `vulkan-rust` 0.10.2 (MIT OR Apache-2.0) | https://crates.io/crates/vulkan-rust | enveloppes « presque sûres » sur des liaisons générées | Vulkan seul ; couche dite « presque sûre » par sa propre documentation ; rien sur le tas de descripteurs |
| `objc2-metal` 0.3.2 seule | https://docs.rs/objc2-metal/0.3.2/objc2_metal/ | une bonne part des méthodes de création est marquée **sûre** (environ 230 sur 280 pour l'appareil) | les dessins de Metal 4, l'engagement d'un groupe de command buffers, la liaison d'une table d'arguments, l'exécution d'un tampon indirect, les copies et l'accès à la mémoire d'un tampon restent non sûrs : il faut une frontière, mais **petite** |
| `apple-metal` 0.10.4 (MIT OR Apache-2.0), « liaisons sûres de Metal » | https://docs.rs/crate/apple-metal/latest | pont en Swift, API sûre en partie | Metal 4 absent (types opaques) ; accès à la mémoire d'un tampon, arguments et command buffers non retenus restent non sûrs ; une chaîne Swift exigée à la compilation |
| `mtl-rs` 0.3.0 (MIT) | https://docs.rs/crate/mtl-rs/latest | liaisons sur `objc2`, Metal 4 annoncé | blocs `unsafe` internes sans garanties écrites ; documentation de la version courante non construite : rien de vérifiable sur sa sûreté |
| `ash` et ses dérivées, `vulkanalia`, `windows` | https://crates.io/crates/ash ; https://crates.io/crates/vulkanalia ; https://crates.io/crates/windows ; https://microsoft.github.io/windows-docs-rs/ | liaisons complètes | toutes leurs fonctions de l'API sont non sûres |
| `rusty-d3d12` 0.5.2, `oxidx` 0.12.0 (MIT), Direct3D 12 « sans `unsafe` » | https://docs.rs/crate/rusty-d3d12/latest ; https://crates.io/crates/oxidx | `rusty-d3d12` ne marque **pas** `unsafe` la plupart de ses fonctions « pour ne pas encombrer » et se dit lui-même « sale, avec des bogues » (dernière publication : mars 2022) ; `oxidx` est une enveloppe de bas niveau sur `windows` | une fonction marquée sûre sans garantie n'est pas sûre : elle cache l'`unsafe` au lieu de le prouver ; ni l'une ni l'autre n'écrit d'invariant |
| écrire le moteur sur un seul de ces paquets sûrs | — | — | perd une plateforme ou la voie de tête de chaque API, ce que DEC-148 et DEC-158 refusent |

**Conclusion : trois crates-frontière, une par API, minces, sans logique du moteur.** Leur
surface et l'audit de chaque appel natif sont en annexe de ce paragraphe (dossier DEC-086).

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_metal_bridge` | Metal et QuartzCore, par `objc2-metal` et `objc2-quartz-core` ; sous son option `xr` (visionOS, et macOS 26), les services de composition par `objc2-compositor-services` 0.3.2 (retouches de l'amendement 7 ; dossier sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `objc2-metal` seule, `apple-metal`, `mtl-rs`, `metal` (adresses ci-dessus) | aucune liaison sûre de Metal 4 ; les appels du chemin chaud restent non sûrs dans toutes ; `metal` est déprécié | dessins, lancements, exécution de tampons indirects, engagement de groupes, liaison des tables, copies, lecture et écriture de la mémoire d'un tampon (tranches bornées), création d'une couche à partir d'une poignée de fenêtre, notifications d'événements partagés |
| `t3dd_vulkan_bridge` | Vulkan, par `tracel-ash` 0.39.5 (DEC-241) ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (amendement 7, DEC-251 ; le dossier d'`openxr`, ses pistes et ses sources, est sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `vulkano`, `vulkane`, `vulkan-rust`, `ash`, `tracel-ash`, `jay-ash`, `vulkanalia` (adresses ci-dessus) | les couches sûres n'ont pas la tête de chaîne (tas de descripteurs) et suivent les ressources ; toutes les liaisons complètes sont non sûres | toutes les fonctions employées, regroupées par objet |
| `t3dd_d3d12_bridge` | Direct3D 12 et DXGI, par `windows` ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (amendement 7 ; même dossier, sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `windows`, `rusty-d3d12`, `oxidx` (adresses ci-dessus) | toutes les méthodes COM sont non sûres ; les enveloppes « sûres » ne le sont que par leur étiquette | idem |

**Le dossier d'`openxr`, et celui des services de composition** (DEC-083, DEC-086 ; retouches de
l'amendement 7). Les trois écrits, recherches faites le 2026-11-29 :

- **Ce qui a été cherché.** (1) Une autre liaison d'OpenXR en Rust : crates.io et docs.rs
  (« openxr », « openxr-sys », « openxrs »), et le web (« Rust OpenXR bindings safe wrapper ») ;
  (2) une autre version de la crate `openxr` qui rendrait la création d'une session sûre ;
  (3) une autre approche : faire créer la session par un code sûr qui reçoive nos objets par un
  type, ou n'employer que des appels sûrs de la crate ; (4) pour le casque d'Apple, une liaison
  des services de composition plus sûre que `objc2-compositor-services`, ou une voie sans eux.
- **Les sources lues**, avec leur adresse :
  - https://crates.io/api/v1/crates/openxr (dernière version 0.22.0, du 2026-09-17) ;
    https://docs.rs/crate/openxr/latest (« High-level, mostly-safe OpenXR bindings ») ;
    https://github.com/Ralith/openxrs (le dépôt suivi) ; https://github.com/servo/openxrs (la
    branche de Servo, archivée le 2024-03-20, en lecture seule) ;
  - https://docs.rs/openxr/0.22.0/openxr/struct.Instance.html : `create_session` et
    `create_session_with_guard` sont `unsafe fn` (« the requirements documented by the graphics
    API extension must be respected ») ; `vulkan_graphics_device`, `create_vulkan_instance`,
    `create_vulkan_device` aussi ; `vulkan_legacy_instance_extensions`,
    `vulkan_legacy_device_extensions` et `graphics_requirements` sont sûres ;
  - https://docs.rs/crate/openxr/0.22.0/source/src/graphics/d3d.rs : sous Direct3D 12, la liaison
    et les images sont des pointeurs bruts (`*mut ID3D12Device`, `*mut ID3D12CommandQueue`,
    `*mut ID3D12Resource`) ;
  - `openxr-sys` (docs.rs) : la couche brute, où chaque appel est non sûr ;
  - https://docs.rs/objc2-compositor-services/0.3.2/objc2_compositor_services/ et la page de
    `cp_drawable` : toutes les fonctions sont `unsafe` (« must be a valid pointer ») ;
    https://crates.io/api/v1/crates/objc2-compositor-services/0.3.2 (Zlib OR Apache-2.0 OR MIT,
    du 2025-10-04) ; son manifeste (`Cargo.toml.orig`, docs.rs) : dépendances `objc2`,
    `objc2-core-foundation`, `objc2-metal`, `bitflags`, toutes déjà au verrou.
- **Pourquoi aucune piste ne convient.** (1) Aucune autre liaison maintenue n'a été trouvée :
  la branche de Servo est archivée, `openxr-sys` est la couche brute (plus d'`unsafe`, pas
  moins), et ce qui se construit au-dessus d'OpenXR en Rust emploie cette même crate ;
  (2) aucune version de `openxr` ne rend la création sûre : elle reçoit des poignées natives,
  dont la crate ne peut pas vérifier la validité, et le dit ; (3) un code sûr ne peut pas
  prouver qu'une poignée native est vivante et faite sur l'adaptateur que le runtime impose :
  c'est ce que la frontière tient (P196, P198) ; ce que la crate offre de sûr est déjà pris
  (les exigences, les noms d'extensions de `XR_KHR_vulkan_enable`, les chaînes d'images, leur
  prise et leur rendu, gardés derrière le jeton, P197) ; (4) sous visionOS, rien d'autre ne
  donne un espace immersif dessiné par Metal ; la liaison d'`objc2` est générée des en-têtes
  d'Apple, comme celles que la crate prend déjà.
- **Ce qui réduit les `unsafe`.** `create_session_with_guard` (la vie de l'appareil tenue par la
  possession, P198, sans contrat) ; `XR_KHR_vulkan_enable` préférée, qui laisse la frontière
  créer seule son instance et son appareil avec des appels sûrs (la voie `XR_KHR_vulkan_enable2`
  coûte P202 et P203, et se verrouille seule) ; la conversion du point d'entrée du chargeur, si
  le lot trouve une fonction de passage de la signature attendue appelable sans conversion, la
  remplace (P202) ; la session ne sort pas telle quelle (P197). Restent, par carte : Vulkan,
  P196, P199 (et P202, P203 sous `enable2`) ; Direct3D 12, P196, P201 ; Metal, P204 à P206.

**Ce que chaque frontière garantit**, le même pour les trois : chaque invariant dit **ce qui
le tient** (un type, un compteur, ou la frontière elle-même). Ce sont des mécanismes de
frontière (possession d'objets natifs, compteurs atomiques), pas de la logique du moteur. La
frontière n'emploie aucune crate du moteur. Ce qu'elle emploie : la bibliothèque standard ; les
liaisons de son API (table ci-dessus) ; `ed25519-compact` et `blake3`, pour le sceau des shaders
et l'en-tête du cache du pilote (§3.14) ; et le système de fichiers, par la bibliothèque
standard, pour une seule chose : le fichier du cache du pilote. Cette gestion du fichier (son
nom, son en-tête, son remplacement d'un coup, les `gpu.pipeline_cache.keep_identities` gardés)
est la plus petite part qui tienne la règle « aucune fonction sûre ne mène à un comportement
indéfini » pour ces octets : la sortir de la frontière, ce serait donner à du code sûr un chemin
pour passer des octets au pilote (§3.14). Elle reste donc un mécanisme de frontière, pas une
logique du moteur. **Rien ne bloque une image** : ces lectures et écritures de fichier, comme la
vérification des signatures et le calcul des empreintes, se font hors de l'image, à l'ouverture
de l'appareil (installation du module) et sur la tâche de fond qui possède le cache (§3.14 : fin
du chargement, sortie), sur un worker de service de l'ordonnanceur ; jamais sur un worker de
frame, ni au point de service.

1. **Durée de vie.** La frontière possède les objets natifs ; aucun ne sort d'elle, on n'en
   manipule que des rangs (`NativeSlot` : rang, génération et étiquette d'appareil, champs
   privés à la frontière). `release(slot)` est la seule façon d'en libérer un, et
   **la frontière refuse** (`Err(NotYet)`) tant que l'époque `r` notée au retrait n'est pas
   close (donc `r − 1` non plus) **et** que le GPU n'a pas atteint les valeurs soumises relevées
   à la clôture de `r` (`K ≥ r`, §3.12 point 3) : la même règle que le §3.12, pas une plus
   faible. Le retrait fait, dans cet ordre, marque, hausse du compteur de retraits, lecture de
   l'époque ; toutes ces opérations atomiques sont séquentiellement cohérentes. L'encodage
   ouvre son jeton puis lit marque et génération, et refuse un objet en retrait ; toute forme
   native gardée (command buffer ou liste resoumis, tampon indirect réexécuté) est vérifiée par
   `KeptObjects::verify`, qui exige un jeton ouvert et lit le compteur de retraits puis, s'il a
   bougé, la génération **et** la marque de chaque objet nommé. **Tenu par** : le type
   (`EpochGuard`, sans copie, refermé à la soumission ou à la destruction du lot ; `verify`
   qui demande `&EpochGuard`) ; les compteurs (`E`, `C[0]`, `C[1]`, `R`, `K`, anneau de
   relevés) ; la frontière (un seul appelant de `service`, ordre des opérations). **Essais** :
   `release_refused_while_batch_open`, `epoch_advances_every_service_point_under_load`,
   `resubmit_crossing_release_never_frees_early`,
   `kept_indirect_buffer_after_destroy_is_not_executed`, `leaked_guard_stalls_and_is_reported`,
   `snapshot_ring_full_delays_but_never_frees_early`.
2. **Mémoire visible du processeur.** *Aucune écriture du GPU par un shader* : la frontière
   refuse toute vue modifiable d'une allocation `Upload` ou `Readback` **ou d'un tampon marqué
   « anneau d'envoi », quel que soit son genre** (la règle tient à la région que le processeur
   écrit, pas au genre de mémoire ; amendement 2, ligne 8), ne met jamais leur
   adresse dans la table, et refuse un pipeline dont la réflexion écrit par une liaison
   d'envoi (§3.13). *Écritures du processeur* : par une tranche `&mut [MaybeUninit<u8>]` (amendement 5, ligne 4) bornée par la
   longueur du tampon et par la région que l'anneau a donnée ; deux tranches données ne se
   recouvrent jamais ; la frontière refuse un dépassement ; une région d'envoi n'est jamais
   destination d'une commande : un tampon marqué « anneau d'envoi » est refusé **à sa création**
   s'il demande un usage d'écriture de la carte (destination de copie, stockage, cible), et
   n'en reçoit donc jamais. Le GPU peut la lire pendant qu'on l'écrit : résultat faux, pas
   de faute de mémoire du processeur, et l'anneau l'empêche en ne rendant une région qu'après
   son compteur. *Lectures du processeur* : l'état de chaque case de lecture (`Free`,
   `Writing`, `Written`, `Borrowed`, `WritingDropped`, `Dropped`), changé par comparaison et
   échange sur un seul mot ; l'écrivain est marqué dès l'encodage ; une case abandonnée ne
   redevient libre que quand la file et la valeur de son écrivain sont atteintes, quelle que
   soit la file du suivant ; un lot gardé n'écrit aucune case ; l'anneau de marqueurs n'est
   jamais emprunté, il est recopié par des lectures volatiles après une perte (§3.13). **Tenu par** : la frontière (création des
   vues, réflexion des pipelines, mot d'état de chaque case) ; le type de l'emprunt
   (`MappedRead<'_>`), qui remet la case à `Free` en mourant et ne survit pas à l'anneau ;
   essais `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow`,
   `dropped_slot_waits_for_its_writer_on_another_queue`, `upload_memory_refuses_writable_view`.
3. **Encodage.** Chaque appel vérifie ses indices et ses plages contre les tailles connues
   (tables, tampons d'arguments, plages indirectes, 16 384 commandes par plage sous Metal 3)
   avant l'appel natif ; un encodeur ouvert à la fois par command buffer. **Tenu par** : la
   frontière, par des comparaisons faites avant chaque appel natif.
4. **Fenêtre.** La surface possède l'objet `SurfaceWindow` qui garde la fenêtre en vie
   (§3.20) ; les poignées natives n'en sont lues que pendant un appel. **Tenu par** : le type
   (possession), vérifié par le compilateur ; aucun contrat écrit d'un autre design n'est
   nécessaire.
5. **Accès concurrents à la table des objets natifs.** La table est un tableau de cases
   **réservé à l'ouverture** (taille : les réglages `gpu.objects.*`), jamais agrandi ; une case
   libre se prend sur une pile sans verrou (un mot atomique de 64 bits : rang et étiquette
   contre la réutilisation) ; une création écrit l'objet dans sa case **avant** de publier le
   rang (écriture « release », lecture « acquire ») ; l'encodage (workers de frame) ne fait que
   lire des cases publiées ; une case n'est rendue à la pile qu'après un `release` accepté,
   donc après la clôture de l'époque de tout lot qui l'a lue (invariant 1). Aucun verrou, ni
   sur le chemin d'une image ni ailleurs. **Tenu par** : les ordres de mémoire atomiques et
   l'invariant 1. Le jeu d'appels de chaque objet natif depuis plusieurs fils est celui que
   l'API permet (Metal : un command buffer et ses encodeurs par worker ; les ensembles de
   résidence, que Metal ne protège pas, ne sont changés qu'au point de service, en série).
   **Ce que contient une case, sans aucun `unsafe` de table** (amendement 1, ligne 25) :
   - **Metal et Direct3D 12**, dont les objets sont comptés par le système : chaque case est un
     `ArcSwapOption<NativeObject>` de la crate `arc-swap`, à API sûre. La création y range
     l'objet (`store`) avant de publier le rang. L'encodage le lit par `load()`, qui « le plus
     souvent ne fait qu'emprunter l'objet » sans toucher au compteur de références partagé :
     lectures « toujours sans verrou, le plus souvent sans attente » (documentation d'`arc-swap`
     1.9.5, page des performances, lue le 2026-11-27). Le rendu accepté le retire
     (`store(None)`) au point de service. Aucun emprunt d'une époque close ne peut encore vivre :
     le dernier compte de l'objet tombe donc dans le point de service, et la destruction native
     s'y fait, jamais sur un worker de frame. L'allocation d'un `Arc` par objet se fait à sa
     création, hors image.
   - **Vulkan**, dont les poignées sont des valeurs (un entier de 64 bits, qui se copie) : chaque
     case est un `AtomicU64`, et lire une case est une lecture « acquire ». C'est la même règle de
     publication, sans `unsafe` ni comptage.
   - La génération et la marque de retrait restent les mots atomiques à côté de la case
     (invariant 1).
   - **Ce qui est rangé dans la table, et ce qui ne l'est pas.** Y sont les objets que les
     workers nomment en encodant : ressources, vues, échantillonneurs, pipelines, états de
     profondeur et de gabarit, fences de Metal 3, structures, tampons indirects. N'y sont pas,
     parce qu'aucun worker ne les nomme et qu'un seul fil les tient : les tas (`HeapCreator`),
     l'ensemble de résidence (`service`), les allocateurs de commandes (`WorkerLocal`), les tables
     d'arguments de Metal 4 (`WorkerLocal`) et les blocs de notification (le fil de veille).
   - **Les règles d'emploi d'`arc-swap` sur le chemin de l'encodage** (amendement 1, ligne 28 ;
     source d'`arc-swap` 1.9.5 lu) :
     - **(a) l'amorçage de chaque fil.** Le premier `load()` d'un fil lui crée un nœud, par une
       allocation (`LocalNode::with`, `Box::leak(Box::<Node>::default())`, `src/debt/list.rs`).
       La frontière fait donc ce premier `load()` sur **chaque worker de frame et de service**
       à la préparation du module (amendement 8, ligne 40), hors image, par une tâche d'amorçage lancée une fois sur
       chacun (demandée à `ordonnanceur.md`, §13.6). Un worker ajouté en marche est amorcé de
       même avant de recevoir un bloc. Les essais « zéro allocation » de C-2 tournent après cet
       amorçage, et le disent. Le nœud n'est jamais rendu : quand un fil finit, son nœud est
       marqué libre et repris par le fil suivant (`LocalNode` et sa destruction, même fichier,
       lu), si bien que leur nombre reste celui des fils vivants au plus haut ;
     - **(b) une lecture tenue le temps d'un appel natif, jamais plus.** Une lecture se prend,
       donne son pointeur à l'appel natif, et se rend aussitôt. Un fil n'a qu'un petit nombre de
       places de lecture rapides : `DEBT_SLOT_CNT`, huit dans `arc-swap` 1.9.5 (`src/debt/fast.rs`),
       plus une place de secours. Au-delà, la lecture incrémente le compteur partagé de l'`Arc`,
       ce qui serait une écriture partagée entre les cœurs. La frontière a ce nombre dans une
       constante nommée, avec sa source (`ARC_SWAP_FAST_SLOTS`, table des constantes, §9), comme
       une constante imposée par une API. Elle ne tient jamais plus de lectures à la fois, et
       n'appelle jamais `load_full` ni ne garde un `Arc` sur ce chemin. **Un appel qui demande
       plusieurs objets à la fois** ne les tient pas tous :
       - un descripteur de passe aux attaches nombreuses se remplit attache par attache, chaque
         lecture rendue après son affectation ;
       - une liaison de plusieurs ressources se coupe en appels d'au plus
         `ARC_SWAP_FAST_SLOTS` objets, que l'API permet de faire en plusieurs fois (une plage
         de liaison, une liste de résidence) : un appel natif de plus par tranche, non mesuré,
         chiffré par `bench/gpu-enregistrement`.

       Ce que l'API Metal retient elle-même, par exemple un descripteur qui garde sa texture,
       est son propre compte, hors de notre table, compté par B-GPU-2. Essai
       `encode_never_touches_the_shared_count` : pendant un encodage chargé, le compteur de
       chaque `Arc` de la table ne bouge pas ;
     - **(c) une lecture ne survit jamais à son jeton, par le type.** La table n'offre pas
       `load()` à son appelant. Elle offre `read(rank, guard: &'g EpochGuard) ->
       Option<NativeRead<'g, T>>`, une enveloppe à nous : elle emprunte le jeton d'époque, n'est
       ni `Clone`, ni `Send`, et ne rend jamais d'`Arc`. Une lecture meurt donc avant la fermeture
       du jeton (la soumission ou la destruction du lot), donc avant la clôture de son époque.
       Le dernier compte d'un objet ne peut tomber que dans le `store(None)` du point de
       service, jamais sur un worker de frame. **Ce qui le prouve** (amendement 2, ligne 13) :
       aucune fonction publique de la frontière ne rend une `NativeRead` (le type est
       `pub(crate)`), et sa durée de vie est liée au jeton par la signature de `read` ;
       l'argument est écrit ici, au lieu d'un essai de compilation refusée, qu'un doctest ne
       peut pas écrire sur un type privé à la crate sans dépendance neuve ni surface élargie.
       Ce qui s'essaie sans dépendance : `native_read_is_neither_send_nor_clone`, une
       vérification à la compilation dans les essais de la crate (deux implantations d'un
       trait à nous qui deviennent ambiguës si le type gagne `Send` ou `Clone`) ;
     - **ce que fait un `load()` dans le cas courant**, d'après le source : un accès au stockage
       du fil, un échange `SeqCst` sur une place du fil, une lecture `SeqCst` de la case, et une
       comparaison-échange à la fin de la lecture. Tout cela porte sur une ligne de mémoire
       propre au fil, sans contention entre les cœurs. Un écrivain (`store`) parcourt la liste
       des fils pour régler leurs dettes : c'est un coût du point de service, hors image ;
   - **Coût par poignée résolue** : sous Metal et Direct3D 12, ce `load()` d'`arc-swap` ; sous
     Vulkan, une lecture atomique. Non mesuré : `bench/gpu-enregistrement` le chiffre, cas
     « résolution des poignées ». La voie à `unsafe` (une case `UnsafeCell` et un `unsafe impl
     Sync` pour la table, lue sans aucune opération atomique de plus) n'est **pas** prise : une
     voie sûre tient l'invariant. Si le banc montre un coût au-delà du bruit, elle ne pourra
     revenir que par un amendement, mesure à l'appui (DEC-086).
6. **Soumission.** Une file native n'est soumise que par le détenteur du jeton (§3.11). Depuis
   l'amendement 8 (ligne 5), le jeton est une boîte d'une place qui tient le tableau de l'appel
   natif de la file : le tenir, c'est l'avoir sorti ; rien d'autre ne le partage. Seule une
   soumission le sort : le tableau est réservé à l'ouverture et la création d'une réserve n'y
   touche plus (amendement 8, ligne 36).
   **Tenu par** : la boîte d'une place (une `ArrayQueue` de `crossbeam-queue`), sortie par `pop`
   et remise par `push` à chaque soumission (avant l'amendement 8, un drapeau atomique échangé) ;
   un appel sans le jeton est refusé (`gpu.queue_busy`).
7. **Appareil d'origine.** Chaque ouverture d'un appareil, réouverture comprise, reçoit un
   `DeviceId` neuf d'un compteur de 64 bits du processus, jamais réutilisé. Tout ce que la
   frontière rend porte cet identifiant : `NativeSlot` (son étiquette de 32 bits ; la frontière
   refuse d'ouvrir un appareil au-delà de 2³² ouvertures dans un processus, pour que
   l'étiquette reste unique), `NativeBatch`, `KeptBatch`, `KeptObjects`, `EpochGuard`,
   `MappedRead`, image de surface. **Chaque appel qui en reçoit un compare d'abord**
   l'identifiant à celui de l'appareil et refuse (`gpu.wrong_device`) : un lot de l'appareil A
   envoyé à la file de B, un rang de A lu dans la table de B, ou un lot gardé d'avant une perte
   présenté à l'appareil rouvert sont refusés, jamais exécutés. Seul `release` ne refuse pas : il ne touche à rien et rend `Released::Gone` (amendement 10 ligne 222 (2)). **Coût** : une comparaison
   d'entiers par lot soumis, par jeton, par vérification et par poignée résolue à l'encodage
   (sur le mot que la vérification de génération lit déjà). **Tenu par** : la frontière ;
   essais `wrong_device_is_refused` (deux appareils de référence), `kept_batch_after_reopen_is_refused`.

**Les entrelacements de deux fils essayés** (pour chaque règle de sûreté des §3.12 et §3.13 et
chaque invariant ci-dessus). Chaque ligne a été déroulée dans les deux ordres possibles des
opérations atomiques en jeu ; « A avant B » veut dire dans l'ordre total des opérations
séquentiellement cohérentes.

| Fil 1 contre fil 2 | Pourquoi c'est sûr | Tenu par | Essai |
|--------------------|--------------------|----------|-------|
| retrait contre encodage ordinaire | l'encodage ouvre son jeton puis lit la marque ; s'il ne l'a pas vue, il était ouvert avant que le retrait lise `E` : époque `r` ou `r − 1`, que le rendu attend | ordre des opérations (invariant 1) | `release_refused_while_batch_open` |
| retrait contre resoumission d'un lot gardé, le retrait suspendu entre chacune de ses trois étapes | hausse de `R` avant la lecture de `verify` : la marque, posée avant, est lue et la forme jetée ; hausse après : le retrait lit `E` après l'ouverture du jeton, `r ≥ e`, et le rendu attend la clôture de `e`, donc la fin GPU de la resoumission | ordre marque, `R`, `E` ; type `EpochGuard` | `resubmit_crossing_release_never_frees_early` |
| retrait contre exécution d'un tampon indirect gardé (Metal) | même raisonnement : `verify` est appelée dans le jeton du lot de l'image qui encode l'exécution, avant l'exécution | `verify(&EpochGuard)` | `kept_indirect_buffer_after_destroy_is_not_executed` |
| objet retiré longtemps avant contre vérification d'une forme gardée | la hausse de `R` précède soit la vérification courante (elle lit la marque, ou la génération si l'objet est déjà rendu et la case reprise), soit la précédente (qui l'a vu) ; la valeur de `R` d'une forme neuve est lue au début de son encodage, avant les marques | `R`, marques, générations | `kept_tape_after_destroy_is_not_resubmitted` |
| encodage lisant une case de la table contre rendu et reprise de cette case | l'encodage lit la génération, puis la marque : si le retrait est venu avant, la marque refuse ; sinon `r ≥ e` et la case ne peut pas être rendue ni reprise tant que son jeton vit ; une création publie l'objet avant la génération (« release ») | époques ; publication des cases (invariant 5) | `native_table_concurrent_create_encode_release` |
| ouverture d'un jeton contre avance de l'époque | l'ouverture relit `E` après avoir compté ; si `E` a changé, elle décompte et recommence ; un compte fugace ne fait que retarder une avance, jamais la permettre trop tôt | compteurs `C` | `epoch_advances_every_service_point_under_load` |
| clôture d'une époque contre fermeture d'un jeton | la fermeture suit l'écriture de la valeur soumise de son lot ; `service` lit le compteur à zéro **puis** relève les valeurs : le relevé contient chaque soumission de l'époque ; un jeton encore ouvert laisse le compteur non nul et l'époque ouverte | ordre des opérations ; anneau de relevés | `release_refused_while_batch_open` |
| deux appels de `service` | un drapeau atomique ne laisse passer qu'un appelant ; le second rend tout de suite | drapeau | essai unitaire de la frontière |
| anneau de relevés plein contre rendu | `service` n'avance plus : les rendus attendent, rien n'est libéré trop tôt | anneau de relevés | `snapshot_ring_full_delays_but_never_frees_early` |
| emprunt contre écrivain d'une même case | un seul mot d'état : `Written → Borrowed` et `Free → Writing` ne peuvent pas réussir tous les deux | mot d'état (invariant 2) | `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow` |
| abandon d'une case contre écriture par une autre file | la case abandonnée reste `Dropped` jusqu'à ce que la file et la valeur de son ancien écrivain soient atteintes ; aucun nouvel écrivain avant | mot d'état ; compteurs natifs | `dropped_slot_waits_for_its_writer_on_another_queue` |
| emprunt contre abandon | une case `Borrowed` ne s'abandonne pas ; seule la mort de l'emprunt la libère | type `MappedRead` | `readback_borrow_blocks_writer` |
| deux soumissions sur une même file native | une seule tient le jeton de soumission ; l'autre passe par la file sans verrou | jeton (invariant 6) | `folded_queue_keeps_semantics` |
| dépôt de fond contre remise du drapeau (amendement 10 ligne 212, écrit le 2026-12-01, validé par DEC-233) | le déposant monte le compte, passe une barrière `SeqCst`, puis tente le drapeau ; le videur rend le drapeau, passe une barrière `SeqCst`, puis relit le compte : l'un des deux voit l'autre, et le déposant qui trouve le drapeau pris demande en plus le service | compte, drapeau, barrières | `a_background_deposit_is_never_left_behind` |
| nœud de l'image contre videur de fond, présentation contre dépôt d'image, retour du jeton contre videur refusé (amendement 10 ligne 212, écrit le 2026-12-01, validé par DEC-233) | le nœud qui trouve le jeton tenu dépose ses lots dans la case de sa région, toujours libre par le rythme des images en vol ; la présentation vide d'abord la file jusqu'au dernier dépôt d'image ; qui rend le jeton passe une barrière, relit le compte, pose la marque de reprise puis tente le drapeau ; le videur refusé rend le drapeau, passe une barrière, puis lit la marque : l'un des deux soumet, sans boucle sur un jeton tenu | jeton, comptes, marque de reprise, barrières | `an_image_finding_the_token_held_waits_for_nothing`, `a_present_never_passes_a_deposited_image`, `a_deposited_image_leaves_when_the_token_is_given_back`, `an_image_deposit_always_finds_its_case` |
| écriture du processeur dans l'anneau d'envoi contre lecture par le GPU | le GPU ne fait que lire (vues modifiables refusées) : au pire une valeur fausse, que l'anneau empêche en ne rendant une région qu'après son compteur | invariant 2 | `upload_memory_refuses_writable_view` |
| fenêtre retirée par le système (Android) contre appel sur la surface | la surface est détruite avant que la main revienne au système ; un appel sur une poignée indisponible est refusé | possession ; `presentation.md` | `surface_owns_its_window` et l'essai de `presentation.md` |
| perte de l'appareil contre rendu | les valeurs soumises ne sont plus atteintes : `K` n'avance plus, aucun objet n'est libéré, ce qui est sûr ; la mémoire revient à la destruction de l'appareil **si l'API permet de détruire sans attendre le GPU** (non vérifié, voir plus bas), sinon à la fin du processus | `K` | `device_lost_reopens_modules` |
| vue contre sa ressource (et case de table contre sa vue) | la ressource retirée n'est pas rendue tant qu'une vue la nomme (compteur de dépendants) ; la vue rendue l'est en deux temps : nul écrit par la frontière, puis attente du GPU, puis destruction | dépendants ; rendu en deux temps (§3.12 points 5 et 6) | `view_keeps_its_resource`, `null_descriptor_before_destroy` |
| tas contre ressource placée, et contre une correspondance éparse | le tas n'est pas rendu tant qu'une ressource y est placée ou qu'une page y correspond | dépendants | `heap_kept_while_resource_placed` |
| structure de haut niveau contre structure de bas niveau | la case de la structure de bas niveau devient la structure vide ; sa destruction attend le GPU et la reconstruction de chaque structure de haut niveau vivante | table des structures, numéro de construction (§3.18) | `blas_kept_until_tlas_rebuilt` |
| liste de pipelines du niveau 2, ou tampon indirect, contre un pipeline retiré | la liste et le tampon retiennent leurs pipelines ; eux-mêmes sont nommés par les lots, donc protégés par les époques | dépendants ; époques | `pipeline_kept_while_listed` |
| lot de chargement ou de fond en vol sur une autre file contre remise à zéro d'une réserve d'image | le lot de fond est dans une `BackgroundPool` à lui ; aucune réserve d'image ne le porte | type de la réserve (`open_batch`) | `background_batch_survives_frame_pool_reset` |
| lot encore en vol, ou jeté, contre reprise de sa réserve par le worker | la remise à zéro exige un compte de lots vivants nul et les valeurs soumises atteintes ; sinon le worker prend une réserve de secours, sans attendre | compte de la réserve | `busy_pool_is_never_reset` |
| réservation des réserves au début de l'image contre ouverture du lot par le worker | la réservation ne fait que lire le compte et les valeurs ; seul le worker ouvre des lots dans sa réserve d'image, et une valeur atteinte ne recule pas : une réserve vue libre l'est encore à l'ouverture ; une réserve de secours ou empruntée est donnée au worker pour cette image seule, dans un tableau réservé à l'ouverture ; l'image sautée l'est avant tout enregistrement, aucun lot partiel | compte de la réserve ; valeurs atteintes ; refus de `reserve_frame_pools` | `empty_spare_reservoir_skips_one_image_and_grows` |
| forme gardée contre remise à zéro de sa réserve | une forme gardée naît dans une `KeptPool`, qui compte la forme comme un lot vivant tant qu'elle existe | type (`encode_kept`) ; compte | `kept_batch_survives_worker_pool_resets` |
| artefact de shader non scellé contre création d'un pipeline | refusé avant tout appel natif ; aucune clé privée dans le processus du jeu | signature (§3.14) | `unsealed_artifact_is_refused` |
| deux retraits du même objet | le second porte une génération périmée ou trouve la marque : refusé, rien n'est marqué | génération dans `NativeSlot` ; marque | `double_retire_is_refused` |
| deux appareils vivants | tout lot, rang, jeton ou emprunt d'un appareil est refusé par l'autre | `DeviceId` (invariant 7) | `wrong_device_is_refused` |
| réouverture après une perte contre un lot gardé d'avant | l'appareil rouvert a un `DeviceId` neuf ; le lot gardé, son jeton et ses rangs portent l'ancien : refusés à la resoumission, sans dépendre de ce que l'arrêt du module ait jeté le lot | `DeviceId` | `kept_batch_after_reopen_is_refused` |
| perte de l'appareil contre resoumission, encodage ou soumission | toute soumission est refusée dès que la perte est lue ; le lot est jeté et son jeton refermé | jeton de soumission ; `EpochGuard` | `device_lost_reopens_modules` |
| perte de l'appareil contre emprunt | une case dont la valeur n'est pas atteinte n'est jamais empruntée (`try_take` rend `Lost` ; dans la frontière Metal, à partir de `metal-pont-L2`, avec F4 : d'ici là, la case reste `NotYet`, jamais empruntée, F13) ; l'anneau de marqueurs n'est lu que par copie volatile | mot d'état ; copie volatile | `provoked_fault_names_the_pass` |
| perte de l'appareil contre abandon | une case `Dropped` dont la valeur ne sera jamais atteinte reste `Dropped` jusqu'à la destruction de l'appareil : perdue, pas relue | mot d'état | `device_lost_reopens_modules` |

**Ce qui n'est pas fermé, dit tel quel** (voir aussi la table par classes ci-dessous, ses lignes
« non fermé ») : (1) **Détruire les objets d'un appareil perdu.** Ce
design rend tout à la destruction de l'appareil, sans attendre des valeurs qui ne viendront
plus. Que chaque API permette de détruire les objets et l'appareil sans attendre le GPU après
une perte n'a **pas été vérifié** dans sa documentation. Le lot du diagnostic de chaque
réalisation (`metal-L4`, `vulkan-L4`, `d3d12-L4`) le lit avant d'écrire la réouverture ; à
défaut, il garde les objets jusqu'à la fin du processus. (2) **Un shader qui écrit à une adresse
qu'il fabrique** : écriture sauvage du GPU, hors de toute règle de langage (ci-dessous).

**Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce
qui la refuse.** Une ligne par classe, pour les trois API. La règle du projet : aucune fonction
sûre d'une crate-frontière ne permet un comportement indéfini. « Toujours actif » veut dire
dans un jeu livré compris. Les coûts sont comptés en opérations, sur le chemin d'une image ;
rien n'est mesuré.

| Classe | Ce qui refuse | Toujours actif ? | Coût sur le chemin d'une image | Essais |
|--------|---------------|:----------------:|--------------------------------|--------|
| **La création des objets** (adaptateur, appareil, tas, ressources, vues, échantillonneurs, pipelines, structures, correspondances éparses, surfaces) | chaque description est comparée, avant l'appel natif, aux limites et capacités lues sur l'appareil (tailles, alignements, formats et usages admis, paliers, genre de tas, nombre de couches et de mips) ; vivant et de cet appareil pour tout objet nommé ; case libre ; artefact scellé, et capacités qu'il exige comparées à celles activées à l'ouverture (§3.14) | oui | **hors de l'image** : quelques comparaisons par création ; une vérification de signature par paquet de shaders une empreinte BLAKE3 et une comparaison d'ensembles de bits par artefact, sur des octets déjà lus | `invalid_descriptions_are_refused` (descriptions tirées au hasard), `unsealed_artifact_is_refused`, `artifact_needing_unsupported_capability_is_refused` |
| **Durée de vie** d'un objet nommé par un lot | les époques (§3.12 point 3) : rendu refusé tant que `K < r` ; encodage qui refuse un objet en retrait ; vérification de toute forme gardée dans un jeton | oui | par lot : une ouverture (un ajout, deux lectures atomiques) et une fermeture (un retrait) ; par poignée résolue : une lecture de génération et une de marque, deux comparaisons ; par réexécution gardée : une lecture de `R`, plus deux lectures par objet si `R` a bougé | `release_refused_while_batch_open`, `resubmit_crossing_release_never_frees_early`, `kept_indirect_buffer_after_destroy_is_not_executed` |
| **Un objet nommé par un autre objet** | compteur de dépendants de chaque case (liste complète au §3.12 point 5) ; rendu en deux temps des objets qui ont une case (nul écrit par la frontière, puis attente du GPU) ; table des structures de bas niveau et règle de reconstruction (§3.18) | oui | rien par image pour les dépendants (créations et rendus seulement) ; structures d'accélération : par instance, trois accès mémoire sur le GPU à chaque construction | `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `blas_kept_until_tlas_rebuilt`, `pipeline_kept_while_listed` |
| **Appareil d'origine** d'un objet, d'un lot, d'un rang, d'un jeton | `DeviceId` dans chaque valeur rendue par la frontière, comparé à chaque appel qui la reçoit (invariant 7) | oui | une comparaison d'entiers par lot, par jeton, par vérification et par poignée résolue | `wrong_device_is_refused`, `kept_batch_after_reopen_is_refused` |
| **Le fil** : objets natifs qui ne supportent pas deux fils à la fois | command buffer et encodeurs en cours (Metal), réserve de command buffers et ses command buffers (Vulkan : « synchronisés de l'extérieur »), allocateur et liste de commandes (Direct3D 12) : portés par `NativeBatch` et les réservoirs par worker, qui sont `Send` mais **pas `Sync`** et possédés par un seul worker (`WorkerLocal`). File native (Vulkan : « l'accès de l'hôte à la file doit être synchronisé de l'extérieur », fiche `vkQueueSubmit`, lue le 2026-11-27) : jeton de soumission (invariant 6). Ensemble de résidence (Metal : « ses méthodes ne sont pas sûres entre fils », A13) : changé seulement dans `service`, à appelant unique. Surface, acquisition et présentation : `GpuSurface` n'est pas `Sync`, ses méthodes prennent `&mut self`. Un fil imposé par le système (couche d'affichage, chaîne d'échange liée au fil de la fenêtre) : **non vérifié** pour les trois API ; `presentation.md` choisit le fil, et le lot de chaque réalisation le vérifie | oui (types ; jeton) | rien pour les types ; une sortie et une remise de la boîte du jeton par soumission (deux opérations atomiques, amendement 8, ligne 5) | essais de compilation `batch_is_not_sync`, `surface_is_not_sync` ; `concurrent_submit_uses_token` |
| **L'ordre des appels** d'une machine à états | finir une passe avant d'en ouvrir une : `PassRecorder` consommé par `finish` (type) ; ouvrir et fermer les encodeurs, suspendre et reprendre : seulement par l'encodage, d'après le format de la bande, jamais par l'appelant ; les codes interdits dans une passe de rendu (copies, effacements hors passe, lancements de calcul, M6) sont refusés à l'enregistrement (une comparaison par commande, sur son code d'opération) ; une passe suspendue et sa reprise partent dans le même envoi (une comparaison par lot suspendu, à la soumission) ; soumettre deux fois le même lot : `submit` déplace chaque lot hors de la liste (possession) ; resoumettre une forme gardée encore en vol : refusé si la copie n'a pas fini sa soumission précédente (Vulkan : un command buffer sans usage simultané ne doit pas être resoumis en attente, fiche `vkQueueSubmit` ; Direct3D 12 : règle non vérifiée, même refus par prudence), une copie par image en vol ; présenter deux fois ou une image d'une surface recréée : l'image acquise est consommée par `present` et porte la génération de sa surface ; tout appel après une perte : refusé (dernière ligne) | oui | une comparaison par resoumission gardée (valeur atteinte) ; une par présentation (génération de la surface) | essais de compilation `submitted_batch_cannot_be_reused` ; `kept_resubmit_refused_while_pending`, `surface_image_from_old_surface_refused` |
| **Les bornes** : décalage ou taille hors d'un tampon, d'une tranche de texture, d'une table, d'un tampon indirect | invariant 3 : chaque plage d'une commande est comparée à la taille connue (somme vérifiée contre le débordement) ; un indice de table à sa taille ; un lot indirect : `max_count × stride + offset` au tampon d'arguments, et le tampon de compte à sa taille ; le compte écrit par le GPU est borné par `max_count` par l'API (Direct3D 12, Vulkan : M3, K3) et par notre noyau d'encodage sous Metal ; une plage de Metal 3 à 16 384 commandes ; mips et couches d'une sous-ressource ; nombre de groupes d'un lancement ou d'un dessin de mesh aux limites lues de l'appareil et du pipeline ; données poussées au bloc déclaré ; une copie dans une même ressource : source et destination disjointes | oui | par plage : une addition contrôlée et une comparaison ; par indice : une comparaison ; par lot indirect : deux multiplications contrôlées et deux comparaisons ; par lancement ou dessin de mesh : trois comparaisons ; par copie dans une même ressource : une comparaison d'intervalles | `out_of_bounds_ranges_are_refused` (plages tirées au hasard) |
| **Une valeur fournie par l'appelant que l'API contraint** (valeur signalée et valeur attendue d'un compteur de file, taille et alignement d'un tas ou d'un placement, taille des données poussées, nombre maximal et pas d'un lot indirect, alignements d'une copie : P7, P10, P19, P45, P48, P53, P73, P74 de l'audit) | la règle : une valeur que l'API contraint **ne vient pas de l'appelant** quand la frontière peut la tenir elle-même (le signal d'une soumission est rendu par `submit`, §3.9) ; sinon elle est comparée à la contrainte lue sur l'appareil ou à la constante imposée par l'API (table des constantes) avant l'appel natif. La liste complète de ces valeurs sort de l'audit par fonction ci-dessous, colonne « d'où vient la valeur » | oui | signal : rien (la frontière l'incrémente) ; par attente : deux comparaisons ; par autre valeur contrainte : une comparaison | `timeline_values_come_from_the_boundary`, `wait_on_unsubmitted_value_is_refused`, `constrained_values_are_checked` |
| **La sorte** : descripteur, format, usage ou état qui ne correspond pas à l'appel | usage : chaque ressource porte ses usages de création, comparés à chaque usage dans une commande (cible, copie, stockage, indirect) ; format : une copie compare les classes de formats (Metal : le même format et le même nombre d'échantillons, A12) ; pipeline contre passe : l'empreinte des formats d'attachement du pipeline comparée à celle de la passe à chaque pose de pipeline ; descripteur : seule la frontière écrit les tables, à partir du genre connu de la vue ; coupure `Alias` : les deux ressources ont leur placement dans le même tas et des plages qui se recouvrent (deux lectures de placement et une comparaison d'intervalles par coupure) ; **dispositions d'image** (Vulkan, Direct3D 12) : la chaîne vérifiée à la soumission (§3.9), y compris le changement de file par `Handoff` | oui | par usage dans une commande : un « et » de bits et une comparaison (sur l'enregistrement déjà lu) ; par copie : une lecture de table et une comparaison ; par pose de pipeline : une comparaison de 64 bits ; par coupure `Layout` ou `Handoff` : une lecture, une comparaison, une écriture par sous-ressource, en série | `usage_mismatch_is_refused`, `copy_format_mismatch_is_refused`, `pipeline_pass_mismatch_is_refused`, `wrong_layout_is_refused_in_production` |
| ... dont **une image employée sur une autre file sans `Handoff`** (Vulkan en mode exclusif) | **fermé comme valeur fausse, pas comme faute** : la spécification de Vulkan permet de prendre une ressource exclusive par une autre famille de files sans transfert, et rend alors son contenu « poison », des valeurs sans motif défini produites par des opérations « qui n'entraînent pas immédiatement un comportement indéfini » (chapitres des ressources, de la synchronisation et « Fundamentals », lus le 2026-11-27). Ce sont des valeurs fausses dans la mémoire de la carte, de la classe « ce que fait la carte » ; le processeur les lit, s'il les lit, comme des octets par une case de lecture. Le vérificateur strict le signale en développement | oui (aucun appel invalide) | rien | `verifier_refuses_missing_cut_on_every_backend` (développement) |
| ... dont **une barrière d'étages ou d'accès manquante** (coupure `Stages` oubliée ou fausse) | **fermé en production pour tout accès déclaré** par le contrôle des accès déclarés (DEC-241, §3.9), **sauf l'alias sans coupure `Alias`** (deux ressources sur la même mémoire), non tenu et dit (P168) ; un accès non déclaré (par indice, dans un shader) reste dans la classe « ce que fait la carte », limite connue du mainteneur. Ce qui avait décidé la question : sous Vulkan, une dépendance manquante entre deux accès dont l'un écrit « produit une course » (chapitre de la synchronisation), le modèle de mémoire dit « les applications doivent s'assurer qu'aucune course ne se produise » (annexe du modèle de mémoire), et la spécification dit que « le comportement du cœur face à une application qui emploie l'API de façon incorrecte est indéfini, et peut aller jusqu'à l'arrêt du programme » (« Fundamentals », lus le 2026-11-27) ; sous Direct3D 12 (barrières anciennes), « l'application doit s'assurer que les états avant et après de deux barrières qui se suivent concordent », sans dire la conséquence (*Using Resource Barriers…*, lu le 2026-11-27), et la règle équivalente des barrières renforcées n'a pas été relue aujourd'hui (M1, sa fin non lue) ; Metal 4 range les dangers parmi ce que l'application prend en charge (A3). Une coupure manquante ou fausse, écrite par du code sûr (`PassRecorder::cuts` est public), peut donc mener l'API hors de ses règles. Le vérificateur strict le voit en développement, et le contrôle des accès déclarés le refuse en production | oui (pour les accès déclarés ; éteint seulement par l'exception `gpu.validate.declared_accesses`) | par ressource déclarée et par passe : une lecture, au plus quatre comparaisons de masques, une écriture ; par ressource nommée : un test de bit (non mesuré, `bench/gpu-soumission`) | `verifier_refuses_missing_cut_on_every_backend`, `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused` |
| **La mémoire vue par le processeur** | invariant 2 : vues modifiables d'envoi et de lecture refusées, pipeline qui écrirait par une liaison d'envoi refusé ; mot d'état de chaque case de lecture ; emprunt typé ; anneau de marqueurs recopié par lectures volatiles | oui | par emprunt et par commande qui écrit une case : une comparaison et échange ; rien par écriture dans l'anneau d'envoi (tranche déjà donnée) | `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow`, `dropped_slot_waits_for_its_writer_on_another_queue`, `upload_memory_refuses_writable_view` |
| **Ce que la carte fait d'elle-même par un shader** : lecture ou écriture hors d'une vue, indice de table périmé, genre de descripteur que le shader n'attend pas, adresse fabriquée | la frontière ne voit pas ce que fait un shader. Ce qui le limite : aucune vue modifiable ni adresse d'une mémoire que le processeur lit ou écrit n'est donnée à un shader ; un indice périmé lit la vue vivante ou une case nulle ; les accès robustes là où l'API les offre ; la validation des shaders sur le GPU en essai (étage 2). Ce que la frontière tient : aucune référence du processeur ne vise une mémoire qu'un shader a le droit d'écrire. Ce qu'elle ne tient pas, dit franchement : sous Vulkan, un accès hors bornes sans les fonctions de robustesse, ou la lecture d'une case pendant qu'elle est mise à jour, sort des règles d'emploi, et le comportement du pilote n'y est plus défini (« Fundamentals ») ; ces accès viennent de données (indices, adresses) que du code sûr peut écrire. L'indice de pipeline du niveau 2 est borné par le noyau commun qui l'écrit (§3.15), mais un autre shader pourrait le récrire après lui (P144). C'est la limite connue du mainteneur à la validation (DEC-241) : le contrôle des accès déclarés ne la voit pas. Le reste est une **écriture sauvage d'un périphérique** (une adresse fabriquée), comme une erreur d'accès direct d'un matériel, hors de toute règle de langage. **Non fermé et dit** : une écriture sauvage qui tomberait sur une région d'envoi que le processeur écrit en même temps ; ce qui la fermerait (écrire par copie, sans tranche `&mut` sur la mémoire visible) coûterait une copie par envoi, dont le coût n'est **pas mesuré** ; elle n'est pas prise, pour la performance (DEC-080), et c'est déclaré ici | — | — | validation des shaders en essai |
| **Les octets que la frontière relit du disque** (le cache du pilote sur la machine du joueur) | la frontière seule écrit et relit le fichier, qu'elle nomme ; elle n'y écrit que ce que l'API vient de rendre ; en-tête à elle (identité de la carte et du pilote, taille, empreinte BLAKE3) ; tronqué, faux ou d'une autre identité : cache vide (§3.14). **Ce qui n'est pas tenu, et dit** : un fichier modifié exprès avec son empreinte refaite, par un programme ou par du code du jeu qui écrirait ce dossier par le système de fichiers ; aucune clé ne le ferme, puisque le cache naît sur la machine du joueur ; c'est la confiance faite au binaire du jeu et aux caches des pilotes sur le même disque. Décidé par le mainteneur : relu, limite déclarée (DEC-241, question 9) | oui | hors de l'image : une empreinte par fichier relu, au lancement | `pipeline_cache_rejects_truncated_or_foreign_file`, `pipeline_cache_written_only_from_api_bytes` |
| **La perte de l'appareil au milieu de chacune** | la frontière passe dans un état final à la première perte lue (un drapeau atomique) : toute soumission, tout encodage neuf, toute resoumission gardée et tout nouvel emprunt sont refusés ; un lot ouvert est jeté et son jeton refermé ; aucun objet n'est rendu (`K` n'avance plus) ; l'anneau de marqueurs est recopié par lectures volatiles. **Non vérifié**, pour les trois API : que la mémoire déjà projetée pour le processeur (cases de lecture empruntées, anneau d'envoi, anneau de marqueurs) reste lisible et inscriptible après une perte, et que l'on puisse détruire les objets sans attendre le GPU. Ce qui les fermera : le lot du diagnostic de chaque réalisation (`metal-L4`, `vulkan-L4`, `d3d12-L4`) lit ces deux points dans la documentation ; d'ici là, la frontière refuse tout nouvel emprunt et toute nouvelle tranche d'envoi après la perte, et garde objets et mémoire jusqu'à la destruction de l'appareil ou la fin du processus | oui | une lecture du drapeau par lot, par soumission et par emprunt | `device_lost_reopens_modules`, `device_lost_refuses_new_borrows`, `kept_batch_after_reopen_is_refused` |

La barrière d'étages manquante est **fermée en production pour les accès déclarés** (DEC-241,
contrôle des accès déclarés, §3.9), sauf l'alias sans coupure `Alias`, non tenu et dit (P168).
Reste ouverte, et connue du mainteneur à la validation, la
classe « ce que fait la carte » : accès non déclaré par indice, accès hors bornes sans
robustesse, case lue pendant sa mise à jour, indice du niveau 2 qu'un autre shader récrirait
après notre noyau. Deux limites
restent déclarées, et une troisième est posée au mainteneur : le cache du pilote relu, qu'un fichier
forgé exprès pourrait tromper (limite déclarée, DEC-241) ; la mémoire projetée après une perte (non vérifiée), et l'écriture sauvage d'un
shader dans une zone d'envoi (sa fermeture, une copie par envoi, n'est pas mesurée). Rien de cela
n'est couvert, et le design ne le prétend pas.

**Ce qu'aucune frontière ne peut garantir, dit honnêtement** : un shader qui lit hors d'une
table ou d'un tampon, ou qui garde un indice de table après la destruction de sa ressource,
fait une faute **du GPU**, hors du modèle de mémoire de Rust ; ce n'est pas une faute de
mémoire du processeur : aucun shader ne reçoit de vue modifiable d'une mémoire que le
processeur lit ou écrit, ses adresses ne sont données qu'à des liaisons en lecture vérifiées
par la réflexion (invariant 2 : la frontière refuse le reste), le processeur ne lit que des
cases écrites par des copies, et un indice périmé lit une case nulle une fois la ressource
rendue (§3.7). Le seul cas qui échappe est un shader qui **fabrique** une adresse et y écrit :
une écriture sauvage du GPU, comme un périphérique fautif, qu'aucune règle de langage ne peut
couvrir. Ces fautes se préviennent par la validation des shaders en essai (étage 2), se limite par les accès robustes là où l'API les offre (Vulkan, Direct3D
12), et se diagnostique par l'étage 3 (§3.21).

**Règles de la frontière** (`07-conventions-rust.md`) : une opération par bloc `unsafe`, un
commentaire `// SAFETY:` qui dit l'invariant ; une table de lints propre, identique à celle du
workspace sauf `unsafe_code` ; essais sous les sanitiseurs de la plateforme quand l'outil le
permet (Miri ne passe pas les appels étrangers), plus des essais de concurrence de la table
et des époques, à fils réels et sur de nombreux tours (essai `native_table_concurrent_create_encode_release`) ; aucune logique du moteur. Les réalisations
`t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` restent **en Rust sûr**.

**Les bibliothèques tierces qui contiennent de l'`unsafe`** : `objc2` et ses crates (l'équipe
qui maintient les liaisons d'Apple pour Rust, générées depuis les en-têtes, avec la sûreté
annotée méthode par méthode) ; `ash` et ses dérivées (générées depuis le registre de Khronos) ;
`tracel-ash`, la dérivée d'`ash` choisie par DEC-241 (même génération) ; `windows` (Microsoft,
générée depuis les métadonnées de Windows) ; `block2` (les blocs d'Objective-C, de l'équipe
d'`objc2`) ; `libloading` (chargement de
la bibliothèque Vulkan). Leur confiance tient à leur génération depuis la source officielle de
l'API et à leur usage large.


**L'option `hold-on-gpu` de `t3dd_metal_bridge` (amendement 30 ligne 6, report de l'amendement 32).** Une option de crate
réservée aux essais des autres crates, sans dépendance : elle ouvre le frein qui retient un lot sur la carte
(`NativeBatch::hold_until_released(&BridgeDevice) -> Result<GpuHold, BridgeError>`, `GpuHold::release`, lâché aussi
à la destruction de `GpuHold` ; le frein s'écrit une seule fois, `hold_event`, qui rend `BridgeError::NativeRefused`
au lieu de paniquer ; un second frein sur un même lot échoue par un `debug_assert!`, amendement 31 ligne 4). Aucun `unsafe` neuf.
**Jamais dans un build livré, deux barrières, chacune suffisante** : tout ce qu'elle ouvre est sous
`cfg(all(feature = "hold-on-gpu", debug_assertions))` (le profil `release` et ses héritiers n'ont pas les assertions de
débogage), et seule une dépendance d'essai de `t3dd_gpu_metal` (`dev-dependencies`, cible Apple) la demande. Aucune règle de
`deny` ni de `crate-graph` ne la refuse maintenant (notée pour P7 : `project.module.check_presence` la refusera dans une sortie livrée).
Son essai, `a_stop_in_slices_ends_within_close_wait` (§12), ne se bâtit pas au profil `bridge-alloc`.

### Les `unsafe` de structure (amendement 1, lignes 25 à 27)

L'audit des appels natifs ne couvre pas tout l'`unsafe` d'une crate-frontière. Il en reste deux
sortes, que l'auteur de `metal-pont-L1` a relevées : **ranger les objets natifs dans une table lue
par plusieurs fils**, et **les marques `Send` et `Sync`** de types que leurs liaisons ne marquent
pas. Chacune a été cherchée sans `unsafe` d'abord (DEC-083).

**La table : la recherche, le 2026-11-27** (fiches docs.rs et crates.io ; requêtes sans nom de
projet).

| Piste | Ce qu'elle garantit | Ce qu'une lecture coûte | Pourquoi elle est retenue ou écartée |
|-------|---------------------|-------------------------|--------------------------------------|
| `arc-swap` 1.9.5 (MIT OR Apache-2.0), https://docs.rs/arc-swap/latest/arc_swap/ et sa page des performances | une case qui tient un `Arc`, remplaçable sans verrou ; lectures « toujours sans verrou, le plus souvent sans attente » | dans le cas courant, un emprunt sans toucher au compteur de références partagé ; au-delà d'un nombre d'emprunts simultanés par fil, une copie de l'`Arc` (le compteur) | **retenue** pour Metal et Direct3D 12 : ranger, lire, retirer, reprendre la case, tout par une API sûre ; la génération et l'époque restent les nôtres |
| `sharded-slab` 0.1.7 (MIT), https://docs.rs/sharded-slab/latest/sharded_slab/ | une table concurrente à générations dans les clés | une entrée tenue pendant la lecture (le mécanisme n'est pas décrit sur la page lue) | écartée : elle refait ce que nos générations et nos époques font déjà ; le coût d'une lecture et la règle de retrait ne sont pas établis par la page lue |
| `boxcar` (fiche non ouverte aujourd'hui : ce qui suit est sa description courante, non vérifiée) | un vecteur concurrent où l'on ajoute | une lecture | écartée : on n'y retire rien ; une case ne serait jamais reprise |
| `crossbeam-epoch` (MIT OR Apache-2.0), https://docs.rs/crossbeam-epoch/latest/crossbeam_epoch/struct.Shared.html | des pointeurs atomiques à récupération par époques | une entrée dans l'époque, puis la lecture | écartée : lire l'objet (`Shared::deref`, `Shared::as_ref`) est `unsafe fn` (fiche lue) ; l'`unsafe` resterait chez nous |
| `once_cell` et `std::sync::OnceLock` (documentation de la bibliothèque standard : vider la case demande `&mut`) | une case écrite une fois | une lecture « acquire » | écartée : une case ne se vide qu'avec un accès exclusif ; on ne peut pas la reprendre sous des lecteurs |
| `papaya`, table de hachage concurrente (fiche non ouverte aujourd'hui : licence et coût non vérifiés) | lectures sans verrou, avec garde | un hachage et une garde par lecture | écartée : plus coûteuse qu'une case d'un tableau, pour rien de plus |
| `std::sync::RwLock`, `Mutex` | sûrs | un verrou | écartés : aucun verrou sur le chemin d'une image (règle du projet) |

Pour Vulkan, rien n'est à chercher : une poignée est une valeur, rangée dans un `AtomicU64`.

**Les marques `Send` et `Sync` : ce que disent les sources.**
- **Le guide de programmation de Metal** (archive d'Apple, « Command Organization and Execution
  Model », lu le 2026-11-27) :
  - « en général, les files de commandes sont sûres entre fils » ;
  - « un seul fil du processeur peut accéder à un command buffer à la fois » ;
  - « un seul encodeur peut être actif » sur un command buffer, sauf l'encodeur parallèle.
- **Les ensembles de résidence** : « leurs méthodes ne sont pas sûres entre fils » (A13).
- **Les ressources, les tas, les allocateurs de commandes de Metal 4, la couche d'affichage** :
  aucune page lue ne dit leur règle. C'est **non vérifié**, et chaque ligne ci-dessous dit son
  lot.
- **Relu le 2026-11-27 (amendement 2, ligne 17)**, fiches d'Apple : `MTLResource`, `MTLBuffer`,
  `MTLHeap`, `MTL4CommandAllocator` et `MTL4ArgumentTable` ne disent rien des fils, et aucun
  n'est déclaré `Sendable` dans l'interface Swift d'Apple ; `MTLCommandQueue`,
  `MTL4CommandQueue` et `MTLFence` le sont, et `CAMetalLayer` aussi ; `NSView` et `UIView` sont
  déclarés `@MainActor` (le fil principal), `CAMetalLayer` ne l'est pas ; `CAMetalDrawable` ne
  dit rien. Une recherche (forums des développeurs d'Apple compris) ne trouve aucune table des
  règles de fils par classe. L'allocateur de Metal 4 ne se remet à zéro que quand ses command
  buffers sont finis (fiche `reset()`), et Metal 4 permet d'encoder chaque command buffer sur
  son propre fil et de valider depuis n'importe quel fil (*Understanding the Metal 4 core
  API*). Ce qui reste non vérifié est dit ligne par ligne (P171, P174, P177, P179).
- **`block2` 0.6.2** : « les blocs sûrs entre fils ne sont pas encore représentables », et
  `RcBlock` n'est ni `Send` ni `Sync` (docs.rs, lu).
- **Les types que `objc2-metal` 0.3.2 marque déjà**, d'après le relevé de l'auteur de
  `metal-pont-L1` : l'appareil, les files, les événements partagés et l'écouteur. À revérifier
  dans la fiche de chaque type par ce lot.

**Les marques posées, une ligne d'audit chacune** (P171 à P179). Chaque `unsafe impl` est sur un
type enveloppe à nous, le plus petit possible, avec son `// SAFETY:`. Essais : ceux de la table
(`native_table_concurrent_create_encode_release`) sous le sanitiseur de fils de la plateforme
quand l'outil le permet, et un modèle d'entrelacements (`loom`, ou l'équivalent que le lot
choisit) des époques et des cases.

| Type enveloppé | Marque | Ce qui tient la règle dans notre code |
|----------------|--------|---------------------------------------|
| ressources et objets de création rangés dans la table (tampons, textures, échantillonneurs, pipelines, états de profondeur et de gabarit, fences de Metal 3, structures d'accélération, tampons de commandes indirectes, bibliothèques ; pour `metal-pont-L2` : tas de compteurs, compilateur de Metal 4, archives), **et les tampons et textures que la frontière tient hors de la table** sous la même enveloppe (le tampon de la table de liaison, l'anneau des cases de lecture, la texture neutre, les vues de texture, depuis l'amendement 7, le tampon que tient un anneau d'envoi, et, depuis les retouches de l'amendement 8 (ligne 19), le tampon neutre) : par lot, la liste de P171 | `Send` et `Sync` (P171) | depuis les workers, rien que des messages qui ne changent pas l'objet (le passer en argument, lire son adresse ou sa longueur). **Un message qui le change part seulement quand l'objet n'est pas partagé**, et le type le prouve : avant sa publication, par `Arc::get_mut` sur l'`Arc` neuf (l'étiquette se pose dans la description de création) ; après son retrait, par `Arc::try_unwrap`. Après la publication, un tel message est refusé par son nom (`gpu.object_shared`) tant que la règle d'Apple n'est pas lue |
| tas (`HeapCreator`) | `Send` seul (P172) | **un seul fil à la fois, par passage de main**. Le tas n'est pas dans la table : aucun worker ne le nomme en encodant, puisque la résidence se pose par ensemble (plancher d'Apple, DEC-241). Créé sur un worker de service, il passe au point de service, qui l'ajoute à l'ensemble de résidence ; il passe ensuite à son seul `HeapCreator`, qui y crée les ressources placées (`&mut`) ; il revient au point de service pour son retrait. Chaque passage est un déplacement (`Send`) : deux fils ne le tiennent jamais en même temps |
| lot natif (command buffer de Metal 4 et de Metal 3, ses encodeurs, ses descripteurs de passe et d'attache, et le command buffer d'attente de Metal 3) | `Send` seul (P173) | possession : un lot appartient à un worker, puis passe à `SubmitTask`, puis, lâché sans être rendu, à la boîte de retour de sa réserve (amendement 8, ligne 32) (règle du guide : un fil à la fois) |
| allocateur de commandes de Metal 4 | `Send` seul (P174) | `WorkerLocal` et réservoirs : un fil à la fois, par possession |
| ensemble de résidence | `Send` seul (P175) | changé seulement par `service`, à appelant unique (A13 : non sûr entre fils) |
| bloc de notification (`RcBlock`) | `Send` seul (P176) | **le fil de veille le possède seul** : il le reçoit à l'ouverture, arme lui-même les notifications (`SubmitTask` lui passe les valeurs par `arm_wake`, §3.11), et le détruit après l'arrêt de l'écouteur et la dernière notification. Rien ne le partage par référence entre fils, donc `Sync` n'est pas demandé ; la fermeture est bornée `Send + Sync + 'static` à sa construction, parce que Metal l'appelle sur la file de distribution de l'écouteur |
| couche d'affichage et images de la couche | `Send` seul (P177) | la surface n'est pas `Sync` ; les appels de la couche sur le fil principal par le marqueur (P154), le reste sur le fil de présentation ; la couche est déclarée `Sendable` par Apple (lu), l'image à présenter n'a pas de règle écrite |
| tables d'arguments de Metal 4 | `Send` seul (P179) | une table par genre d'encodeur et par worker, dans `WorkerLocal` : un fil à la fois, par possession ; règle d'Apple non écrite dans la fiche (lue) ; lot `metal-pont-L2`, qui crée les tables *(précisé le 2026-12-02, amendement 10 ligne 218 ; écrit par l'architecte, validé par DEC-233 après sa conformité : une réalisation n'a pas d'accès à l'ordonnanceur ; ces tables suivent la règle des réserves d'image, par part, et se reprennent à l'amendement qui tranche la question laissée à `metal-L1`)* |
| Direct3D 12 : interfaces de `windows` que la crate ne marquerait pas | selon la même règle : ressources et pipelines `Send` et `Sync` ; listes et allocateurs `Send` seul (P178) | même discipline ; les marques de `windows` : non vérifiées, lot `d3d12-pont-L1` |

**La voie sans aucune marque, écartée par écrit** : garder tout objet Metal sur un seul fil, et
lui envoyer l'encodage par messages. L'encodage sur tous les cœurs (§3.10) disparaîtrait : une
image se traduirait en série, sur un fil, ce qui est le défaut que ce design corrige (RHI-F3). Et
il resterait de toute façon une marque `Send` pour passer les lots à la soumission.

**Le contrôle du lien d'affichage, sans marque** (amendement 3, ligne 1 ; §3.20 demande 2).
`presentation.md` demande un contrôle `Send + Sync` qui tient le lien pendant que la surface est
sur un autre fil. Une marque posée par nous n'est pas prise : **la recherche, le 2026-11-28**
(fiches d'Apple et de docs.rs ; requêtes sans nom de projet) :

| Piste | Ce qu'elle garantit | Pourquoi elle est retenue ou écartée |
|-------|---------------------|--------------------------------------|
| le contrôle tient le lien (`Retained<CAMetalDisplayLink>`) et porte `unsafe impl Send` et `Sync` | le lien sur tout fil | écartée : `objc2-quartz-core` 0.3.2 marque `CAMetalDisplayLink` ni `Send` ni `Sync` (https://docs.rs/objc2-quartz-core/latest/objc2_quartz_core/struct.CAMetalDisplayLink.html, lue), et Apple ne déclare la classe ni `Sendable` ni `@MainActor` (fiche `CAMetalDisplayLink`, lue) : la marque ne reposerait sur aucune règle écrite |
| `MainThreadBound<T>` de `dispatch2` 0.3.1 (Zlib OR Apache-2.0 OR MIT), https://docs.rs/dispatch2/latest/dispatch2/struct.MainThreadBound.html | une enveloppe `Send + Sync` dont la valeur ne s'atteint qu'avec un `MainThreadMarker` ; l'`unsafe` est dans la bibliothèque | écartée : à sa destruction, « la valeur est envoyée à la boucle du fil principal et détruite là », ce qui « peut mener à des blocages si la boucle principale ne tourne pas » (fiche lue) : une destruction pourrait bloquer le fil qui la fait ; et une dépendance de plus (absente du `Cargo.lock` de la branche du lot, lu) |
| le contrôle n'existe que sur le fil principal et tient le lien, sans marque | le lien sur le fil principal | écartée : le lien finirait avec le contrôle, pas avec la surface, que le contrôle ne voit pas ; la surface ne pourrait pas le finir |
| **le contrôle tient le rang et la génération d'une entrée d'une table du fil principal** (`thread_local!` de la bibliothèque standard, https://doc.rust-lang.org/std/thread/struct.LocalKey.html, lue : la valeur d'un fil « ne peut pas survivre au fil courant ni sortir de la fermeture » ; `with_borrow_mut` depuis Rust 1.73) | `Send` et `Sync` par ses deux entiers ; le lien n'est atteint que sur le fil principal, après `MainThreadMarker::new()` | **retenue** : aucun `unsafe`, aucune dépendance ; la surface et le contrôle nomment la même entrée, et la destruction de la surface la finit |

Le délégué du lien est une classe à nous, réservée au fil principal : il n'a besoin d'aucune
marque `Send` ou `Sync`, puisqu'il ne quitte jamais ce fil. La vue fille d'AppKit est tenue par la
même table, sans marque (§3.20 demande 1, « qui tient la vue fille »).

**Le délégué du lien d'affichage : la recherche d'une voie sans `unsafe`, le 2026-11-28**
(amendement 3, ligne 6 ; fiches d'Apple et de docs.rs, `Cargo.lock` de la branche du lot ;
requêtes sans nom de projet). Déclarer une classe Objective-C en Rust par `define_class!`
d'`objc2` 0.6.5 demande des marqueurs `unsafe` (« utiliser cette macro demande d'écrire beaucoup
de marqueurs `unsafe` », https://docs.rs/objc2/0.6.5/objc2/macro.define_class.html, lue). Les
pistes pour être rappelé à chaque image sans en déclarer une :

| Piste | Ce qu'elle offre | Verdict et raison |
|-------|------------------|-------------------|
| un rappel par bloc offert par `CAMetalDisplayLink` | — | **n'existe pas** : la classe ne livre que par son délégué, `metalDisplayLink(_:needsUpdate:)`, méthode « requise » du protocole, et n'a aucune méthode à bloc (fiche `CAMetalDisplayLink` et ses sujets, lus) |
| un rappel par image offert par `CAMetalLayer` | — | **n'existe pas** dans `objc2-quartz-core` 0.3.2 (fiche docs.rs de `CAMetalLayer`, lue en partie : `nextDrawable` y est sûr, aucun rappel par image n'y est vu ; la fin de la page n'est pas lue) ; l'image s'y prend par `nextDrawable`, qui attend |
| `CADisplayLink`, cible et sélecteur (sous macOS par `NSView.displayLink(target:selector:)`, nommé par Apple comme remplaçant, fiche `CVDisplayLinkSetOutputHandler` lue) | un rappel par rafraîchissement | écartée : la cible est un objet Objective-C dont une méthode reçoit le sélecteur, donc **la même déclaration de classe**, avec ses marqueurs ; et le lien n'y donne ni l'image de la couche ni la latence d'images (fiche `CADisplayLink`, lue) : pas de gain |
| `CVDisplayLink` et son rappel par bloc (`CVDisplayLinkSetOutputHandler`) | un rappel sur un fil à lui | écartée : **déprécié dans macOS 15.0**, le plancher du moteur (fiche lue : « macOS 10.4–15.0 », remplacé par `displayLink(target:selector:)`), absent d'iOS (non vérifié), et sa liaison (`objc2-core-video`) n'est pas dans le `Cargo.lock` de la branche |
| une crate déjà dans le `Cargo.lock` de la branche qui offre ce délégué de façon sûre | — | **aucune** : le fichier ne compte que `objc2`, `block2`, `objc2-encode`, `objc2-foundation`, `objc2-core-foundation`, `objc2-io-kit` et `objc2-metal` (lu) ; `objc2-quartz-core` 0.3.2 déclare le protocole `pub unsafe trait CAMetalDisplayLinkDelegate` (fiche docs.rs, lue) : le réaliser reste `unsafe` |
| se passer du lien : cadencer par `nextDrawable`, la présentation à une heure et les heures de présentation (§3.20, « sans lien ») | les mêmes images, sans délégué | écartée comme voie principale : le système ne donne plus l'heure visée de l'image ni l'heure d'affichage estimée, ni l'appel « au bon moment » selon la plage de cadences et la latence voulues (fiche `CAMetalDisplayLink` : « le système fait de son mieux pour appeler aux moments appropriés », d'après `preferredFrameRateRange` et `preferredFrameLatency`, lue) ; le moteur devrait deviner la phase de l'écran sur les heures passées, d'où plus de latence (une marge prise sur une estimation) et moins de régularité sur un écran à fréquence variable, où la couche seule n'offre aucun réglage lu de la plage de cadences ; `nextDrawable` attend jusqu'à une seconde quand les images sont prises (P177). Elle reste le **repli** déjà écrit au §3.20 |

**Aucune voie sans `unsafe` ne tient les objectifs du design** (le rythme donné par le système,
plus de régularité et moins de latence que le moteur étudié, DEC-069) : le délégué est déclaré par
`define_class!`, avec **le plus petit `unsafe` possible**, cinq marqueurs, un `// SAFETY:` chacun,
chacun avec sa ligne d'audit (P186 à P189 ; sa durée de vie face au lien est P156) :
1. `#[unsafe(super(NSObject))]` : la classe mère (P186) ;
2. l'initialisation de la classe mère, `msg_send![super(this), init]`, seule méthode héritée qu'on
   appelle (les ivars posées avant, comme la fiche le demande quand on emploie `init`) (P186) ;
3. `unsafe impl NSObjectProtocol` (sans méthode, comme l'exemple de la fiche) et
4. `unsafe impl CAMetalDisplayLinkDelegate` : les protocoles (P187) ;
5. `#[unsafe(method(metalDisplayLink:needsUpdate:))]` : la signature de la seule méthode (P188).

La classe est `MainThreadOnly`, sans `Drop` (aucune des règles de `Drop` de la fiche ne s'applique),
sans méthode de la classe mère redéfinie, sous le nom par défaut de la macro (module, type et
version de la crate : unique dans le processus, comme la fiche le demande). Ses ivars ne sont que
des valeurs `Sync` : le drapeau « fini » (atomique partagé), le puits (une `ArrayQueue` d'une
place dans un `Arc`, depuis l'amendement 8, ligne 1 ; avant, l'envoi d'un canal borné), le compte
des images remplacées (`link_replaced`, atomique) et, depuis l'amendement 4, la poignée du fil de présentation
à réveiller (`std::thread::Thread`, reçue par `DisplayLinkSink`). Le corps de la méthode (§3.20, « le délégué ») n'écrit que
dans le puits, puis réveille le fil de présentation : aucune allocation, aucun verrou, aucun
accès à la table (P189).

**Le rendu en deux temps, sans relevé par case** (choix de l'auteur de `metal-pont-L1`, jugé
exact ; amendement 1, ligne 27). Au §3.12 point 6, au lieu de garder dans chaque case les valeurs
soumises de chaque file au moment du nul (objets × files × huit octets), la frontière note
l'époque `n` lue juste après l'écriture du nul. Elle accepte le rendu quand `K ≥ n`. C'est exact :
- un lot soumis avant l'écriture du nul a ouvert son jeton avant elle, donc dans une époque
  `e ≤ n` ;
- sa valeur est dans le relevé fait à la clôture de `e` ;
- `K ≥ n ≥ e` dit que la carte l'a atteinte.

C'est la même garantie que le relevé par case. Un lot qui n'est pas ordonné avant l'écriture ne
lirait la case que par un indice périmé, ce qui est la classe « ce que fait la carte » (P16) :
inchangé. Coût : aucune mémoire par case ; le rendu peut attendre jusqu'à deux points de service
de plus, hors image.

