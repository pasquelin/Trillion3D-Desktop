# gpu — Frontières non Rust … Les `unsafe` de structure (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), lignes 25 à 27) (partie 1/3)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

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
| `wgpu` 30.0.2 (MIT OR Apache-2.0), interface sûre au-dessus des trois API | https://crates.io/crates/wgpu ; https://docs.rs/wgpu/30.0.2/wgpu/ | sûre, mûre, multiplateforme | **sur les capacités seules** : elle suit chaque ressource et choisit pour nous ce que ce design doit choisir : pas de Metal 4 (tables d'arguments, ensembles de résidence posés sur la file, barrières de file), pas de tas de descripteurs Vulkan, pas de files multiples à compteurs exposées, pas d'alias placés, pas de tampon indirect encodé par le GPU ; la stack la réserve à l'export (« jamais comme socle »). L'écart de vitesse que l'article B1 lui mesure (enregistrement 1,3 à 5,9 fois plus coûteux sur six charges) n'est qu'un appoint : un gain de vitesse ne justifie un `unsafe` qu'en dernier recours et par **notre** banc (DEC-086), et le rejet tient sans lui |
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
| `t3dd_metal_bridge` | Metal et QuartzCore, par `objc2-metal` et `objc2-quartz-core` ; sous son option `xr` (visionOS, et macOS 26), les services de composition par `objc2-compositor-services` 0.3.2 (retouches de l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive) ; dossier sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `objc2-metal` seule, `apple-metal`, `mtl-rs`, `metal` (adresses ci-dessus) | aucune liaison sûre de Metal 4 ; les appels du chemin chaud restent non sûrs dans toutes ; `metal` est déprécié | dessins, lancements, exécution de tampons indirects, engagement de groupes, liaison des tables, copies, lecture et écriture de la mémoire d'un tampon (tranches bornées), création d'une couche à partir d'une poignée de fenêtre, notifications d'événements partagés ; horodatages (dossier sous ce tableau) : sous Metal 4, le nombre de places du tas, l'écriture d'une place et la lecture d'une suite ; sous Metal 3, le nom du jeu de compteurs, le nombre d'échantillons, l'attache d'échantillons d'une passe, ses deux indices et la lecture d'une suite ; sous les deux, la lecture des deux horloges et des octets rendus |
| `t3dd_vulkan_bridge` | Vulkan, par `tracel-ash` 0.39.5 (DEC-241) ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive), DEC-251 ; le dossier d'`openxr`, ses pistes et ses sources, est sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `vulkano`, `vulkane`, `vulkan-rust`, `ash`, `tracel-ash`, `jay-ash`, `vulkanalia` (adresses ci-dessus) | les couches sûres n'ont pas la tête de chaîne (tas de descripteurs) et suivent les ressources ; toutes les liaisons complètes sont non sûres | toutes les fonctions employées, regroupées par objet |
| `t3dd_d3d12_bridge` | Direct3D 12 et DXGI, par `windows` ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive) ; même dossier, sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `windows`, `rusty-d3d12`, `oxidx` (adresses ci-dessus) | toutes les méthodes COM sont non sûres ; les enveloppes « sûres » ne le sont que par leur étiquette | idem |

**Le dossier d'`openxr`, et celui des services de composition** (DEC-083, DEC-086 ; retouches de
l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive)). Les trois écrits, recherches faites le 2026-11-29 :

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

**Le dossier du repli par envoi** (DEC-083, DEC-086 ; demande 194, 2026-12-28). Les deux lectures
`GPUStartTime` et `GPUEndTime` sont sûres. Deux `unsafe` les entourent, dans `t3dd_metal_bridge`. Recherche faite
sur le web le 2026-12-28.

| Source | Ce qu'elle dit |
|--------|----------------|
| `objc2-metal` 0.3.2, https://crates.io/crates/objc2-metal : dernière version publiée ; fichiers `MTL4CommitFeedback.rs`, `MTL4CommandQueue.rs`, `MTLCommandBuffer.rs` | le bloc reçoit un `NonNull` ; `addFeedbackHandler` et `addCompletedHandler` sont non sûrs ; `MTLCommandBuffer` n'est ni `Send` ni `Sync` |
| https://developer.apple.com/documentation/metal/mtl4commitfeedback | le retour porte `gpuStartTime`, `gpuEndTime` et `error` ; les deux heures sont celles de l'hôte, en secondes ; la page ne promet aucun ordre entre les retours |
| https://developer.apple.com/documentation/metal/mtl4commitoptions | `addFeedbackHandler` est la seule voie vers un retour ; l'objet n'est pas sûr entre fils : le jeton de la file le garde (P208) |
| https://developer.apple.com/documentation/metal/mtlcommandbuffer/gpustarttime | heures relatives au temps mach ; elles valent 0 jusqu'à la fin ; Apple les fait lire après `waitUntilCompleted`, ou dans le bloc de `addCompletedHandler` : l'état `Completed`, lu avant elles, dit la même fin |
| `apple-metal` 0.11.0 (MIT OR Apache-2.0), https://docs.rs/apple-metal/latest/apple_metal/struct.CommandBuffer.html ; https://docs.rs/apple-metal/latest/apple_metal/struct.Metal4CommitFeedback.html | son `CommandBuffer` ne donne pas les heures ; son retour de Metal 4 se fait par `from_raw`, non sûr |
| `wgpu-hal`, https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/metal/mod.rs | il emploie `addCompletedHandler` dans un bloc `unsafe`, et marque ses objets par `unsafe impl Send` : aucune voie plus sûre |

| Appel | Pistes sans `unsafe` | Invariant |
|-------|----------------------|-----------|
| P224, lire le retour d'un envoi de Metal 4 | aucune : Metal ne donne ces heures que par ce pointeur ; le command buffer de Metal 4 n'en a pas | le pointeur est non nul et l'objet vit pendant l'appel du bloc ; l'emprunt finit dans l'appel |
| P225, tenir un command buffer de Metal 3 jusqu'à sa lecture (`Send`) | attendre par `waitUntilCompleted` est sûr, mais arrête le fil ; `addCompletedHandler` est aussi non sûr, et fait un bloc par envoi ; lire les heures à la réouverture du lot les donne plusieurs images trop tard, et jamais pour le dernier envoi | le command buffer est validé, plus rien ne l'encode ; le lot ne fait que le lâcher ; un seul lecteur à la fois, par possession (règle de P173) |

**Le dossier des horodatages de Metal 3** (DEC-083, DEC-086, DEC-311 ; demande 194). Recherche faite le
2026-12-26. Les échantillons de compteurs demandent six appels `unsafe`, dans `counters.rs` de
`t3dd_metal_bridge`.

- **Ce qui a été cherché.** Une crate sûre qui enveloppe les tampons d'échantillons de Metal ; une
  version plus récente d'`objc2-metal` ; un profileur de carte en Rust ; une voie de Metal qui se passe
  d'échantillons. Requêtes : « Rust safe wrapper MTLCounterSampleBuffer timestamp » ; « Rust GPU profiler
  Metal timestamp query crate safe API » ; « wgpu-profiler Metal timestamp Apple GPU pass boundaries ».

| Piste | Source (consultée le 2026-12-26) | Ce qu'elle fait | Pourquoi elle est écartée |
|-------|----------------------------------|-----------------|---------------------------|
| `objc2-metal` 0.3.2, encore la dernière version | https://docs.rs/objc2-metal/latest/objc2_metal/trait.MTLCounterSampleBuffer.html ; https://docs.rs/objc2-metal/latest/objc2_metal/struct.MTLBlitPassSampleBufferAttachmentDescriptor.html ; https://docs.rs/objc2-metal/latest/objc2_metal/static.MTLCommonCounterSetTimestamp.html | la liaison que la frontière emploie | les six appels y sont `unsafe` : la liaison ne contrôle ni un indice, ni un nombre, ni une suite ; le nom du jeu est une constante du système |
| `metal` 0.33.0 | https://docs.rs/crate/metal/latest ; https://docs.rs/crate/metal/latest/source/src/counters.rs | les mêmes messages, signés sûrs | aucun contrôle de borne ; sa lecture déclare remplie une liste dont elle n'a copié aucun octet ; la crate se dit dépréciée et renvoie à `objc2-metal` |
| `mtl-rs` 0.5.4 (MIT) | https://docs.rs/crate/mtl-rs/latest/source/src/counters/sample_buffer.rs ; https://docs.rs/crate/mtl-rs/latest/source/src/blit_pass/sample_buffer_attachment_descriptor.rs | les mêmes messages sur `objc2`, signés sûrs | aucun contrôle de borne, aucun invariant écrit : l'`unsafe` est caché, pas prouvé ; chaque lecture copie les octets dans une allocation de plus |
| `apple-metal` 0.11.0 (MIT OR Apache-2.0) | https://docs.rs/apple-metal/latest/apple_metal/struct.CounterSampleBuffer.html ; https://docs.rs/apple-metal/latest/apple_metal/struct.MetalBlitPassSampleBufferAttachmentDescriptor.html ; pour les cartes : https://developer.apple.com/documentation/metal/sampling-gpu-data-into-counter-sample-buffers | une lecture sûre, bornes contrôlées | l'attache d'échantillons d'une passe n'a aucune fonction pour nommer le tampon ni les indices ; il reste l'échantillon pris dans un encodeur, alors que les cartes d'Apple échantillonnent aux frontières d'étage ; un pont en Swift de plus |
| `wgpu` et `wgpu-profiler` 0.28.0 | https://docs.rs/wgpu/latest/wgpu/struct.Features.html ; https://docs.rs/wgpu-profiler/latest/src/wgpu_profiler/profiler.rs.html | des horodatages sûrs | l'horodatage entre deux passes (`TIMESTAMP_QUERY_INSIDE_ENCODERS`) est annoncé pour les cartes AMD et Intel, « not Apple GPUs » ; `wgpu` reste refusé comme socle (tableau du début) |
| `wgpu-hal` | https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/metal/command.rs | la couche de `wgpu` sur Metal | elle fait les mêmes appels d'`objc2-metal`, dans ses propres blocs `unsafe`, et son interface est non sûre |
| `GPUStartTime` et `GPUEndTime` du command buffer | https://developer.apple.com/documentation/metal/mtlcommandbuffer/gpustarttime | deux lectures sûres dans `objc2-metal` | **voie sûre, mais moins bonne** : un seul temps par command buffer ; dater chaque passe demanderait un command buffer par passe. Elle est le repli de la demande 194, écrit dans `commit_times.rs` (P224, P225). Son coût n'est pas mesuré |
| chercher le jeu de compteurs par un texte écrit chez nous | https://developer.apple.com/documentation/metal/mtlcommoncounterset/timestamp | retire un seul des six `unsafe` | la page d'Apple donne la constante, pas son texte : un texte deviné ne se prouve pas |

- **Conclusion.** Aucune voie sans `unsafe` ne donne le temps de chaque passe sous Metal 3. Les six
  appels restent.
- **Ce que l'`unsafe` enveloppe, et ce qui le rend sûr** (P63).

| Appel | Invariant |
|-------|-----------|
| lecture de `MTLCommonCounterSetTimestamp` | constante du système, posée au chargement de Metal et jamais changée ; présente depuis macOS 10.15 |
| `setSampleCount` | un nombre, jamais nul ; Metal refuse un nombre trop grand par une erreur, que la frontière traite |
| `objectAtIndexedSubscript(0)` | la première attache d'une passe de copie ; la frontière contrôle d'abord que l'appareil échantillonne aux frontières d'étage |
| `setStartOfEncoderSampleIndex`, `setEndOfEncoderSampleIndex` | les deux indices d'une place, dans son tampon, fait de deux échantillons par place |
| `resolveCounterRange` | une suite non vide, dans un tampon partagé ; la file a atteint la valeur que l'appelant nomme ; les octets rendus sont comptés avant leur lecture |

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
   écrit, pas au genre de mémoire ; l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 8), ne met jamais leur
   adresse dans la table, et refuse un pipeline dont la réflexion écrit par une liaison
   d'envoi (§3.13). *Écritures du processeur* : par une tranche `&mut [MaybeUninit<u8>]` (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 4) bornée par la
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
   **Ce que contient une case, sans aucun `unsafe` de table** (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 25) :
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
   - **Les règles d'emploi d'`arc-swap` sur le chemin de l'encodage** (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 28 ;
     source d'`arc-swap` 1.9.5 lu) :
     - **(a) l'amorçage de chaque fil.** Le premier `load()` d'un fil lui crée un nœud, par une
       allocation (`LocalNode::with`, `Box::leak(Box::<Node>::default())`, `src/debt/list.rs`).
       La frontière fait donc ce premier `load()` sur **chaque worker de frame et de service**
       à la préparation du module (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 40), hors image, par une tâche d'amorçage lancée une fois sur
       chacun (demandée à `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, §13.6). Un worker ajouté en marche est amorcé de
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
       service, jamais sur un worker de frame. **Ce qui le prouve** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 13) :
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
   l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive) (ligne 5), le jeton est une boîte d'une place qui tient le tableau de l'appel
   natif de la file : le tenir, c'est l'avoir sorti ; rien d'autre ne le partage. Seule une
   soumission le sort : le tableau est réservé à l'ouverture et la création d'une réserve n'y
   touche plus (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 36).
   **Tenu par** : la boîte d'une place (une `ArrayQueue` de `crossbeam-queue`), sortie par `pop`
   et remise par `push` à chaque soumission (avant l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), un drapeau atomique échangé) ;
   un appel sans le jeton est refusé (`gpu.queue_busy`).
7. **Appareil d'origine.** Chaque ouverture d'un appareil, réouverture comprise, reçoit un
   `DeviceId` neuf d'un compteur de 64 bits du processus, jamais réutilisé. Tout ce que la
   frontière rend porte cet identifiant : `NativeSlot` (son étiquette de 32 bits ; la frontière
   refuse d'ouvrir un appareil au-delà de 2³² ouvertures dans un processus, pour que
   l'étiquette reste unique), `NativeBatch`, `KeptBatch`, `KeptObjects`, `EpochGuard`,
   `MappedRead`, image de surface. **Chaque appel qui en reçoit un compare d'abord**
   l'identifiant à celui de l'appareil et refuse (`gpu.wrong_device`) : un lot de l'appareil A
   envoyé à la file de B, un rang de A lu dans la table de B, ou un lot gardé d'avant une perte
   présenté à l'appareil rouvert sont refusés, jamais exécutés. Seul `release` ne refuse pas : il ne touche à rien et rend `Released::Gone` (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 222 (2)). **Coût** : une comparaison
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
| dépôt de fond contre remise du drapeau (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 212, écrit le 2026-12-01, validé par DEC-233) | le déposant monte le compte, passe une barrière `SeqCst`, puis tente le drapeau ; le videur rend le drapeau, passe une barrière `SeqCst`, puis relit le compte : l'un des deux voit l'autre, et le déposant qui trouve le drapeau pris demande en plus le service | compte, drapeau, barrières | `a_background_deposit_is_never_left_behind` |
| nœud de l'image contre videur de fond, présentation contre dépôt d'image, retour du jeton contre videur refusé (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 212, écrit le 2026-12-01, validé par DEC-233) | le nœud qui trouve le jeton tenu dépose ses lots dans la case de sa région, toujours libre par le rythme des images en vol ; la présentation vide d'abord la file jusqu'au dernier dépôt d'image ; qui rend le jeton passe une barrière, relit le compte, pose la marque de reprise puis tente le drapeau ; le videur refusé rend le drapeau, passe une barrière, puis lit la marque : l'un des deux soumet, sans boucle sur un jeton tenu | jeton, comptes, marque de reprise, barrières | `an_image_finding_the_token_held_waits_for_nothing`, `a_present_never_passes_a_deposited_image`, `a_deposited_image_leaves_when_the_token_is_given_back`, `an_image_deposit_always_finds_its_case` |
| écriture du processeur dans l'anneau d'envoi contre lecture par le GPU | le GPU ne fait que lire (vues modifiables refusées) : au pire une valeur fausse, que l'anneau empêche en ne rendant une région qu'après son compteur | invariant 2 | `upload_memory_refuses_writable_view` |
| fenêtre retirée par le système (Android) contre appel sur la surface | la surface est détruite avant que la main revienne au système ; un appel sur une poignée indisponible est refusé | possession ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | `surface_owns_its_window` et l'essai de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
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

