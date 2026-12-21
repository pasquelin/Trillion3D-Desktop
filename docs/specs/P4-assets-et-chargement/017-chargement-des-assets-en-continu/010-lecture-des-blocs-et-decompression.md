# chargement — 3.7 à 3.15 : la lecture des blocs et la décompression (`t3dd_io`)
Index : [chargement](007-chargement-sommaire-et-validation.md)

### 3.7 Étendues, blocs et trames

- **Bloc logique** : 64 Kio décodés. C'est l'unité d'**adresse** et de **résidence** (T-IO-6, DEC-329 Q2).
  Une tuile éparse de 64 Kio (Vulkan ; Metal quand le tas éparse prend `sparsePageSize = .size64`, partie 012 §3.29) coïncide avec lui (`003-…` §2.3).
- **Étendue** : la plus petite chose que `t3dd_io` lit seule : une suite d'octets sur le disque
  (décalage, taille), un codec, une taille décodée, une empreinte. Une étendue compte 1 à 4 blocs
  logiques pour zstd (trame ≤ 256 Kio décodés, F-6), un bloc pour LZ4 et GDeflate (GDeflate décode par
  tuiles de 64 Kio, `003-…` §2.7), et une taille variable pour la géométrie dense (DEC-320, F-15).
- **Lecture brute** : ce que le chemin demande au système. Elle couvre une ou plusieurs étendues
  voisines d'une même source. Sa taille va de `F_ALIGN` (16 Kio) à `io.read.max_raw_bytes` (défaut
  1 Mio, `to_measure: bench/io-lecture`, `005-…` §13.1 : le débit d'un fil sans cache passe de 2,93 Go/s
  à 1 Mo à 4,93 Go/s à 4 Mo sur M1 Max). Elle commence sur une frontière de `F_ALIGN`.
- **Fusion** : deux étendues de la même source, de la même classe ou de classes voisines, séparées de
  moins de `io.read.merge_gap_bytes` (défaut `auto` : la quantité que le disque lit pendant sa latence
  mesurée à profondeur 1, au moins `F_ALIGN`), se lisent en une lecture brute. Sur la machine de mesure,
  la règle donne de l'ordre de 64 Kio à 6,6 Go/s et 67 µs (`005-…` §13.1 ; à mesurer).

### 3.8 Classes et échéances

Une demande porte une **classe** et une **échéance**. La classe dit qui sert d'abord ; l'échéance dit
l'ordre dans la classe (la plus proche d'abord : ordonnancement à échéance la plus proche).

| Classe | Pour quoi | Échéance par défaut | Plafond d'attente avant promotion (`io.queue.max_wait_ms.*`) |
|--------|-----------|---------------------|---------------------------------------------------------------|
| `Blocking` | un chargement bloquant (erreur nommée, DEC-327) ; un son qui joue et dont le morceau manque | maintenant | — (la plus haute) |
| `Visible` | ce que l'image montre ou ce que l'on entend maintenant | maintenant + `stream.deadline.visible_ms` (défaut 2 périodes d'image) | 50 ms (`reasoning:` trois images à 60 Hz ; au-delà, l'image en retard se voit ; `to_measure: bench/io-file-attente`) |
| `Soon` | ce que la prédiction voit venir dans `stream.predict.horizon_ms` | instant prévu de l'entrée en vue | 250 ms |
| `Prefetch` | traces rejouées, installation d'avance d'un niveau annoncé | repère de la trace | 2 000 ms |
| `Background` | écriture de l'étage froid, téléchargement d'avance, calibration | aucune | 10 000 ms |

**Promotion par âge (EX-13, `STR-F17`).** Une demande qui attend plus que le plafond de sa classe passe à
la classe au-dessus, avec la même échéance ; une promotion est comptée (`io.queue.promotions` par
classe). Le plafond est **en millisecondes**, comparé à des `Nanos` de l'horloge monotone (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) :
le calcul est `attente_ns ≥ max_wait_ms × 1_000_000`, sans conversion par fréquence d'horloge. L'essai
`aging_bound_unit_is_milliseconds` dépose une demande `Background`, avance une horloge simulée de
`max_wait_ms − 1` ms (aucune promotion), puis de 1 ms (promotion), et vérifie le facteur exact. Le
plafond est actif par défaut ; `0` le coupe pour une classe (réglage, journalisé). **La promotion ne
touche jamais l'ordre par place** (§3.9) : les deux réglages sont indépendants.

**Garantie de service.** Sous charge saturante, une demande de classe c est servie au plus tard après
la somme des plafonds de c et des classes au-dessus en promotion successive (borne écrite : `Background`
4 promotions au plus, de `background` à `blocking`). `bench/io-file-attente` publie le 99,9e centile de l'attente par classe sous
une charge qui sature le disque, et compare à cette borne.

### 3.9 La file : tas par classe, ordre par place

**Structures** (`STR-F20`) : une table de demandes en `Pool` plat de `io.queue.capacity` entrées (défaut
`auto` = 64 × `io.read.max_in_flight`, au moins 1 024) ; **un tas 4-aire par classe**, clé (échéance,
numéro de dépôt), avec l'index de place de chaque demande dans son tas (changement de clé en O(log n)) ;
**un index par source**, arbre ordonné par décalage des demandes en attente, pour la fusion et l'ordre
par place. Tout est possédé par le fil `t3dd-io-dispatch` : **aucun verrou**. Les fils appelants
déposent dans la file multi-producteurs bornée du socle, `BoundedQueue<T>` (`t3dd_collections`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.4), de `io.submit.ring_capacity` places (défaut 4 096) ; une file
pleine rend `io.submit_full` à l'appelant, qui garde la demande et la redépose au cycle suivant (même
règle que `ordonnanceur.md` §3.10).

**Choix de la prochaine lecture** quand un chemin a de la place (moins de `io.read.max_in_flight`
lectures en vol) :

1. Prendre la classe non vide la plus haute.
2. **Ordre `priority_only`** : prendre la tête du tas (échéance la plus proche).
3. **Ordre `by_offset`** (balayage circulaire) : parmi les demandes de la classe dont l'échéance tombe
   dans la fenêtre `io.queue.offset_window_ms` (défaut 20 ms) à partir de la plus proche, prendre la
   première dont le décalage suit la dernière lecture de la même source ; s'il n'y en a pas, repartir du
   plus petit décalage (balayage circulaire, à la différence de la file de l'app de référence qui
   retombe sur la plus ancienne, `001-…` §4.5 point 3). La fenêtre borne ce que l'ordre par place peut
   retarder ; la promotion par âge reste active.
4. Étendre la lecture brute aux demandes voisines (fusion, §3.7) de la même source, quelle que soit leur
   classe, dans la limite de `io.read.max_raw_bytes`.
5. Prendre un tampon (ou écrire droit dans la destination, §3.11) et soumettre.

**`io.queue.order`** : `auto` (défaut), `priority_only`, `by_offset`. `auto` lit la latence aléatoire de
la calibration : au-dessus de `io.queue.seek_threshold_us` (défaut 1 000 µs, `reasoning:` un SSD lit
4 Kio en 58 à 84 µs à profondeur 1, `005-…` §13.1 et §13.3 ; un disque à plateau dépasse plusieurs
millisecondes), `by_offset` ; sinon `priority_only`. **Sa valeur par défaut se fixe par banc** (DEC-327) :
`bench/io-file-attente` compare les trois sur chaque support présent et le rapport écrit le gagnant
(règle DEC-103, DEC-130).

**Coût visé** : dépôt O(1) ; choix O(log n) ; changement de priorité O(log n) ; annulation O(log n) ;
fin O(1). `bench/io-file-attente` publie le coût par opération à 10³, 10⁴ et 10⁵ demandes en attente.

### 3.10 Lectures partagées, changement de priorité, annulation

- **Partage.** Deux demandes de la même étendue (même source, même décalage, même destination de genre
  `Owned`) partagent une lecture : la seconde s'attache à la première (compte d'attachés). Deux
  demandes de la même étendue vers deux destinations distinctes partagent la lecture brute et se
  séparent au décodage.
- **Priorité d'une lecture partagée** = le maximum (classe, puis échéance la plus proche) de ses
  demandes attachées, **recalculé à chaque attache, détache ou changement**, à la hausse comme à la
  baisse (EX-16, `CL-15`). L'essai `lowering_priority_reorders_queue` dépose deux demandes, baisse la
  première sous la seconde, et vérifie l'ordre de service.
- **Changement de priorité** : `ReadService::set_priority(ticket, class, deadline)` dépose un message
  dans l'anneau ; le fil du répartiteur change la clé. Une lecture déjà soumise au système ne change plus
  (le système ne le permet pas partout) ; sur Metal IO et DirectStorage, la priorité est celle de la
  file où elle est partie (trois files Metal IO créées au démarrage, une par priorité native haute,
  normale, basse ; les classes `Blocking` et `Visible` vont à la haute).
- **Annulation** : `cancel(ticket)` détache la demande ; si la lecture n'a plus d'attaché et n'est pas
  partie, elle quitte le tas et sa place se rend ; si elle est partie, son résultat est jeté à la fin
  (Metal IO et DirectStorage : annulation native essayée, sans garantie, comptée). La destination
  revient à l'appelant avec l'état `Cancelled`. Un démontage de source annule ses demandes avec le code
  `io.source_unmounted`.
- **Jeton d'annulation** : un mot atomique partagé par l'appelant et le service, lu avant la soumission
  et avant le décodage : une annulation coûte au plus une lecture déjà partie.

### 3.11 Les chemins de lecture, plateforme par plateforme

**Le contrat d'un chemin** (`ReadPath`, trait **public** du module public `t3dd_io::paths`, avec
`ReadPathKind` ; implémenté par chaque chemin et par les dépôts des consoles, partie 014 §4.1) :

| Opération | Ce que le chemin fait | Exigence |
|-----------|-----------------------|----------|
| `open(source) -> PathFile` | ouvre le fichier (sans cache si possible), l'enregistre (anneau) | une fois par source montée, jamais dans l'image |
| `submit(batch)` | soumet un lot de lectures brutes, chacune avec son tampon ou sa destination | ne bloque jamais le répartiteur |
| `reap(out)` | rend les lectures finies (octets, erreur) | sans allocation |
| `cancel(read)` | essaie d'annuler | facultatif, compté |
| `capacity()` | lectures en vol permises | lue par le répartiteur |
| `can_write_gpu(dest)` | ce chemin peut-il écrire droit dans une destination de la carte | Metal IO, DirectStorage |

**Les chemins.**

| Chemin | Plateformes | Ce qu'il fait | Tampons | État |
|--------|-------------|---------------|---------|------|
| `ThreadPool` | toutes (repli toujours présent) | `io.read.threads` fils dédiés ; chacun prend une lecture brute dans son anneau, fait `pread` (Unix) ou `ReadFile` positionné (Windows), sans cache du système (`F_NOCACHE` sous Apple, `O_DIRECT` si accepté sous Linux, `FILE_FLAG_NO_BUFFERING` sous Windows), jusqu'à `io.read.retry_count` essais sur erreur passagère | réserve alignée | écrit partout ; macOS : mesuré ici |
| `MetalQueue` | macOS, iOS, iPadOS | trois files Metal IO (haute, normale, basse) créées au démarrage, concurrentes ; un tampon de commandes d'E/S par lot de lectures du répartiteur ; `load_bytes` vers la réserve pour les étendues compressées ; `load_buffer` ou `load_texture` droit dans la destination pour les étendues sans codec ; fin par événement partagé lu par le répartiteur | réserve, ou destination | mesurable ici ; ★ en lot, la file atteint 23,67 Gio/s à cache chaud sur M4 Max contre 6,29 en une seule lecture (communauté, §8 de la tête) |
| `Uring` | Linux (pas Android) | un anneau par fil du répartiteur, tampons et fichiers enregistrés, aucune interrogation (`SQPOLL` éteint), profondeur `io.read.max_in_flight` ; l'anneau qui ne se crée pas (seccomp, `kernel.io_uring_disabled`) fait prendre le repli, dit | réserve enregistrée | conçu sans être mesuré |
| `WindowsRing` | Windows 11 (build 22000 et plus) sans DirectStorage | anneau d'E/S du système, tampons et fichiers enregistrés | réserve enregistrée | conçu |
| `DirectStorage` | Windows, Xbox | une file par classe haute et basse, lectures vers la réserve ou droit vers un tampon ou une texture de la carte, GDeflate et zstd sur la carte pendant un chargement (§3.13) ; état BypassIO lu au démarrage, journalisé, montré (`io.paths.get`) | zone de transit de DirectStorage (`io.dstorage.staging_bytes`, défaut 32 Mio, `005-…` §2.8 [S16]) | conçu |
| `ConsoleKit` | PlayStation, Xbox | interface du kit, dépôt à part | — | conçu |
| `BrowserFetch` | web, chemin 2 | `fetch` avec `Range`, réponse lue en tableau d'octets | — | conçu (P8) |

**macOS, en détail (Q-4)** — le chemin par défaut se fixe par `bench/io-lecture` :

- Groupe de fils : lectures de 256 Kio à 1 Mio, **départ aligné sur 16 Kio** (une lecture non alignée
  laisse environ un quart de ses pages dans le cache du système sur APFS, `005-…` §13.1 [S79]),
  `F_NOCACHE` posé à l'ouverture, profondeur `auto` (calibration ; départ `io.calibration.start_depth`).
- Metal IO : mêmes lectures en lot ; destinations de la carte écrites sans copie quand l'étendue n'a pas
  de codec (textures BC ou ASTC stockées sans compression générale : le gain de zstd sur ces données est
  à mesurer, `bench/codecs-blocs`).
- **Pas de décompression par Metal IO** (§8 et §11 de la tête).
- **Pas de mappage.**

### 3.12 Fils et classes de service (EX-15, Q-12)

| Fil | Nombre | Classe par défaut (réglage) | Pourquoi |
|-----|--------|-----------------------------|----------|
| `t3dd-io-dispatch` | 1 par service | `Prompt` (`io.thread.dispatch_class`) | un retard ici retarde toute lecture ; il dort presque toujours ; un fil `Critical` de plus prendrait un cœur rapide à l'image sans gain |
| `t3dd-io-read-N` (repli) | `io.read.threads` | `Standard` (`io.thread.read_class`) | il bloque dans le système ; sa classe compte peu pour le débit (le disque décide), mais une classe basse peut retarder le réveil après la fin de la lecture ([S76] : le débit sature à 4-8 fils) |
| décodage | les travailleurs de l'ordonnanceur | celle de leur famille (`ordonnanceur.md` §3.4) | aucun fil à part (EX-19) |
| `t3dd-io-net` (option `io-download`) | 1 | `Economy` (`io.thread.net_class`) | le réseau est lent devant le cœur |

La classe est posée par `spawn_dedicated` et relue ; un refus du système laisse le fil à sa classe
d'origine, dit « dégradé » par `io.status` et par le journal, jamais une erreur (EX-15). Aucune
affinité n'est posée par ce design : l'ordonnanceur la tient (`task.pin_workers`).

### 3.13 La décompression

**Où** (`DecodePlacement`), DEC-329 Q1 :

| Situation | Placement | Pourquoi |
|-----------|-----------|----------|
| en jeu (une piste joue des pas, ou une sortie rend des images) | **processeur**, tâches de fond en pas | la carte décode au prix de 18 à 25 % sur le 1 % bas sur une partie des cartes ([S83]) |
| pendant un chargement (`stream.loading` vrai : écran de chargement, toutes les pistes en pause ou endormies, ou la commande `stream.loading.begin`) | **carte** si la calibration l'a trouvée plus rapide sur cette machine pour ce codec, sinon processeur | 13,7 à 23,5 Go/s sur carte séparée ([S83]) ; un GPU intégré perd souvent ([S83] : 0,66 Go/s) |
| `io.decode.gpu_when = always` | carte quand permise | choix de l'auteur, dit |
| `io.decode.gpu_when = never` | processeur | idem |

Le basculement se fait à la frontière d'une étendue ; une étendue en cours finit où elle a commencé.

**Sur le processeur.** Une tâche `JobTask` par étendue (bande `Deferred`), qui décode droit dans la
destination ; une étendue zstd de 256 Kio se décode en un pas (≈ 0,2 ms à 1,3 Gio/s par cœur, [S86] ;
à mesurer), sous le budget d'un pas de fond (`task.background_step_budget_fraction`, 0,52 ms à 120 Hz).
Une étendue plus longue (géométrie dense, son) se découpe en sous-pas d'un bloc. Le parallélisme est
celui des familles de l'ordonnanceur ; **aucun plafond fixe** (EX-19) ; une borne mémoire
`io.decode.max_inflight_bytes` (défaut `auto` = 2 × `io.read.pool_bytes`) limite les octets lus mais pas
encore décodés : au-delà, le répartiteur ne soumet plus de lecture de classe `Background` ni `Prefetch`.

**Sur la carte.** GDeflate (et zstd par DirectStorage) : l'étendue compressée est copiée dans un tampon de
transit de la carte (`io.decode.gpu_staging_bytes`, défaut 64 Mio, `reasoning:` entre les 32 Mio par
défaut de DirectStorage et les 128 Mio que propose NVIDIA, [S16], [S17]), décodée par la file de fond
(`gpu.queue.background`, DEC-173) ou par DirectStorage, et écrite dans sa destination ; le temps de la
carte est compté dans le budget GPU du streaming (partie 012, §3.26).

**Les décodeurs.**

| Codec | Décodeur processeur | Décodeur carte | Choix |
|-------|---------------------|----------------|-------|
| `None` | copie (ou lecture droit dans la destination) | — | — |
| `Lz4` | `lz4_flex` (chemins sûrs) | aucun | pris par le rendu |
| `Zstd` | `bench/codecs-blocs` choisit parmi `libzstd-rs-sys`, `ruzstd`, `rusty_zstd`, `lamelle-zstd`, `shiguredo_zstd` (le `zstd-rs` de Shiguredo), et la bibliothèque C par la crate-frontière `t3dd_zstd_c_bridge` (lot `io-zstd-c`, §10 de la tête) ; le plus rapide à licence admise gagne (DEC-329 Q4, DEC-331) ; `petunia-zstd` est **écarté avant le banc** : licence MPL-2.0, hors liste blanche (DEC-061) ; défaut avant le banc : `ruzstd` (déjà dans l'espace de travail) ; si la version C gagne, elle est livrée (DEC-336) ; une préversion n'est jamais livrée : le meilleur décodeur stable l'est (DEC-336) | DirectStorage (Windows) | banc |
| `Zstd { dict }` | même décodeur, dictionnaire chargé une fois par conteneur (étendue F-7), gardé tant que le conteneur est monté | — | — |
| `Gdeflate` | le décodeur du lot `flux-gdeflate` du rendu, **déplacé dans `t3dd_io`** (lot `io-gdeflate`) | DirectStorage, `VK_EXT_memory_decompression`, noyau `gdeflate.slang` du rendu | — |
| `ReservedNeural` | refus `io.codec_reserved` | refus | DEC-167 |

**Les candidats zstd ajoutés par DEC-331, licences lues d'abord** (crates.io, lu le 2026-12-18) :

| Crate | Version | Licence | Dépendances (hors essais) | Ce qu'elle dit d'elle | Au banc ? |
|-------|---------|---------|---------------------------|-----------------------|:---:|
| `lamelle-zstd` | 0.1.0 (2026-12-14) | MIT OU Apache-2.0 | aucune | décodeur seul, sortie vérifiée contre libzstd ; noyaux en assembleur et vecteurs choisis à l'exécution (x86-64, aarch64 ; `unsafe` interne), code portable sûr ailleurs ; son `BENCH.md` (relu le 2026-12-18 ; EPYC 7R13 et Graviton3, un cœur, images de lames) : ×1,08 à ×1,39 de libzstd 1.6.0 avec ses noyaux, ×0,57 à ×0,74 en code portable ; `ruzstd` à ×0,15 à ×0,30 | oui, décodeur seul ; les deux modes mesurés |
| `shiguredo_zstd` (dépôt `shiguredo/zstd-rs`) | 2026.1.0 (2026-12-08) | Apache-2.0 | aucune | Rust pur, sans `unsafe`, `no_std`, dictionnaires, taille décodée bornée (README lu le 2026-12-18) | oui |
| `petunia-zstd` | 0.1.2 (2026-12-08) | **MPL-2.0** | aucune | codeur et décodeur de trames entières | **non** : licence refusée (DEC-061), même pour un banc (DEC-338) |

Le banc mesure chacun sur les mêmes étendues (1, 2 et 4 blocs par trame, avec et sans dictionnaire, avec
et sans préparation des textures) ; un décodeur qui rend un octet faux contre la bibliothèque de
référence est éliminé (essai `zstd_decoders_match_reference`).

**La préparation des textures avant zstd (DEC-331).** Un format **à nous** de préparation sans perte des
blocs BCn (et ASTC si le banc y trouve un gain) : réordonner les octets de chaque bloc compressé par
champ (extrémités, indices) pour que zstd trouve plus de répétitions. **GACL 1.2** (MIT, Microsoft
DirectX blog, 2026-12-01, [S82] de `006-…`) sert d'**étalon de banc** : sa taille finale après
zstd et son débit d'inversion sont la barre ; son code n'entre pas dans le moteur ; s'il gagne
nettement, son **format** est pris (DEC-338, ci-dessous). **Qui possède quoi** (sans recouvrement, §2.5 de la partie 008) :

| Pas | Possédé par | Où |
|-----|-------------|----|
| identifiant de la préparation dans l'étendue : le type unique `Conditioning { None, BcnV1, AstcV1, Gacl }` | **ce design** (couche plus basse ; 018 le réutilise) | `t3dd_io` |
| octets de chaque format de préparation (champs, ordre) | 018 (le format des paquets vient de la préparation) | `t3dd_asset`, `t3dd_cook` |
| transformation à la cuisson, choix par texture, réduction d'entropie avec perte (si 018 la prend), banc de qualité (`prep-textures-qualite`) | 018 | `t3dd_cook` |
| **inversion au chargement**, après zstd, sur le processeur (dans la même tâche de décodage, droit dans la destination) ou sur la carte (noyau de calcul pendant un chargement) | **ce design** | `t3dd_io`, module `condition` |
| débit de l'inversion et taille finale après zstd, contre GACL | **ce design** | `bench/codecs-blocs` |

**Si GACL bat nettement notre format au banc, on prend le format de GACL** (DEC-338) : « nettement » =
une taille finale après zstd plus petite au-delà du bruit (règle DEC-103, DEC-130), à débit d'inversion
au moins égal. Alors 018 écrit le format de GACL (MIT, sa description publiée), notre inversion le lit en
Rust (vecteurs écrits par la bibliothèque de GACL, gardés comme données d'essai avec leur avis), et sous
DirectStorage la bibliothèque l'inverse elle-même. Sinon, notre format reste, et sous DirectStorage
notre inversion tourne sur nos tâches ou notre noyau, comptée. Le rapport du lot `io-codecs` écrit le
verdict.

**Calibration du décodage** (pendant le premier chargement, partie 009 §3.6.1, en pas) : chaque tâche de
décodage du chargement est mesurée ; un décodeur qu'il n'a pas employé décode le jeu d'étendues témoin ; la carte aussi, si elle est permise ; les débits sont gardés par
empreinte de la machine et relus par `io.calibration.get`. Un changement de pilote ou de carte refait la
mesure. `io.calibrate` la refait sur demande.

### 3.14 Intégrité, signature, chiffrement (EX-17, `STR-F19`)

**L'ordre, pour une étendue lue** : (1) authentification et déchiffrement si le conteneur est chiffré
(AES-256-GCM ou ChaCha20-Poly1305, étiquette par étendue, F-8) ; (2) empreinte BLAKE3 de l'étendue sur
disque comparée à la table, si la politique le demande ; (3) décompression ; (4) inversion de la
préparation des textures si l'étendue en porte une (§3.13, F-16) ; (5) livraison.

- **Signature de la table** : au montage, la table du conteneur est vérifiée par Ed25519 contre la clé
  publique du projet (`io.trust.project_key`, écrite par 018 dans le projet) ; un échec refuse le
  montage (`io.container_signature_invalid`). Une table vérifiée garantit les empreintes qu'elle
  contient.
- **Politique** `io.verify.policy` : `untrusted` (défaut : les sources `Download` et `ColdStore`, et les
  conteneurs signés), `all`, `none` (refusé pour `Download`, toujours vérifiée). `reasoning:` un
  conteneur local non signé vient de la machine elle-même ; une empreinte coûte environ un passage de
  BLAKE3 sur l'étendue (plusieurs Go/s par cœur, [S56], à mesurer par `bench/codecs-blocs`).
- **Un écart** : la lecture échoue avec `io.block_digest_mismatch` (ou `io.block_auth_failed`), **les
  octets ne sont jamais livrés** ; l'événement `io.integrity_failed {source, offset, requester}` part ; le
  compte `io.integrity_failures` monte ; une source `Download` relit l'étendue au plus
  `io.net.integrity_retries` fois depuis un autre hôte (partie 013) ; une source `ColdStore` jette
  l'étendue et la relit à la source d'origine (partie 012, §3.35) ; une source `LocalFile` signale
  l'asset en échec `stream.asset_corrupt`.
- **Clé de chiffrement absente** : montage refusé, `io.container_key_missing {key_id}`.

### 3.15 Montage, erreurs, statut

- **Montage** : `io.mount {path | url, priority}` lit la table (une lecture), vérifie la signature,
  enregistre la source au chemin. Démontage : demandes annulées (`io.source_unmounted`), source
  fermée au point de service suivant. Le module `streaming` monte au démarrage les conteneurs que le
  manifeste du jeu nomme (018).
- **Table de développement** (demande de 018, sa partie 009 §2.8 ; son format : 018 partie 013 §3.35) :
  une table de drapeau `dev_table` porte une **liste de fichiers** (chemins relatifs au magasin de cuisson) ;
  chaque étendue porte son rang `file` (F-3). Le montage lit la table seule ; chaque fichier de la liste
  s'ouvre **à la demande**, à la première lecture d'une de ses étendues, sur le fil du répartiteur hors de
  toute image (une ouverture ≈ un appel du système), et reste ouvert jusqu'au démontage ou jusqu'à
  `io.dev_table.max_open_files` (défaut 256, éviction du moins récemment lu). Quand `cook.package_written`
  annonce une génération neuve, le module `streaming` remonte la table : la neuve est lue à côté,
  **permutée au point de service** ; les lectures en vol finissent sur l'ancienne, qui se ferme ensuite.
  Un `file` hors de la liste : `io.read_past_end`. Dans un jeu livré, `file` vaut 0, **sauf dans un conteneur de correctif** (`patch`, DEC-360) : ci-dessous.
- **Conteneur de correctif** (demande D-8 de 023, DEC-360) : seul un conteneur de drapeau `patch` peut
  avoir plusieurs fichiers dans un jeu livré. Son fichier 0 est lui-même ; ses fichiers 1 à n nomment des
  conteneurs de base (nom et `content_root`). Au montage, chaque base nommée doit être montée et son
  `content_root` égal, sinon `io.patch_base_mismatch`. Une étendue de drapeau `by_identity` porte le rang de
  la base, son empreinte et un décalage nul : elle se trouve dans la table de la base par un **index trié
  des préfixes d'empreinte** (8 octets, recherche dichotomique), bâti au montage de la base, hors image.
  Tout autre conteneur livré à `file ≠ 0` est refusé (`io.multi_file_not_patch`).
- **Montage paresseux et parallèle** (demande D-3 de 023) : au démarrage, seuls le manifeste et le conteneur
  de démarrage se montent ; un autre conteneur se monte au premier paquet demandé qu'il porte (son rang
  vient du registre embarqué de 018, demande D-5), en tâche de fond, en parallèle avec les autres montages
  (`io.mount.max_parallel`, défaut 4) ; la demande attend le montage sans bloquer (état `Queued`).
- **Clé ajoutée plus tard** (demande D-4 de 023) : un conteneur chiffré dont la clé manque reste monté en
  attente (état `waiting_key`, lu par `io.status`) au lieu d'être refusé ; `io.key.add {key_id, key}` le
  reprend ; la clé n'est jamais écrite au journal ni dans le relevé des appels.
- **Montage à un décalage** (demande D-14 de 023) : `MountLocation::PathAt { path, base_offset }` ; chaque
  décalage de la table s'ajoute à `base_offset` (conteneur rangé sans compression dans un APK, lu sans copie).
- **Erreurs d'une lecture** : passagère (interruption, `EAGAIN`) → nouvel essai, jusqu'à
  `io.read.retry_count` (défaut 3) ; disque (`EIO`) → échec `io.read_failed {errno}` ; fin de fichier →
  `io.read_past_end` (table fausse) ; chaque échec a son code, nommé dans l'événement de la demande.
- **Statut** (`io.status`) : chemin choisi et pourquoi, état BypassIO, calibration, lectures en vol par
  chemin, demandes en attente par classe, attente au 50e, 99e et 99,9e centile par classe (fenêtre
  glissante bornée, sans allocation), débit lu et décodé, promotions, échecs, octets lus avec cache du
  système, bourrage d'alignement lu.
- **Coût au repos** : le répartiteur dort sur l'attente du système ; aucune minuterie ne le réveille
  quand rien n'est en vol (D16).

### 3.15.1 « Elle fait, nous faisons » : la lecture

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| une lecture positionnée bloquante de 256 Kio à la fois, un fil, sur Mac (`STR-F5`, §6) | 4 à 16 lectures en vol, 256 Kio à 1 Mio, alignées sur 16 Kio, sans cache du système ; Metal IO en lot | débit ×2,6 au plus (calcul, `005-…` §13.1) | `bench/io-lecture` |
| octets gardés deux fois (cache du système et tampon) | `F_NOCACHE`, `O_DIRECT`, sans tampon | mémoire rendue au jeu | `bench/io-lecture` (octets dans le cache du système) |
| 32 tampons de 256 Kio ; lecture arrêtée quand 32 blocs attendent le décodage (`CL-16`) | réserve réglée par la calibration ; décodage sur toute la machine ; borne en octets en vol, pas en nombre de zones | aucune lecture arrêtée par un plafond fixe | `bench/codecs-blocs` |
| quatre zones de décompression (`STR-F7`) | une tâche par étendue, autant que de travailleurs | débit qui suit les cœurs | `bench/codecs-blocs` |
| décompression sur le seul processeur | carte pendant un chargement, choisie par microbanc | C-S2 plus court sur carte séparée | `bench/decodage-carte`, `bench/chargement-niveau` |
| file sous un verrou, insertion linéaire, réordonnancement complet à chaque hausse (`STR-F20`) | tas par classe sans verrou, O(log n) | coût de choix plat jusqu'à 10⁵ demandes | `bench/io-file-attente` |
| disjoncteurs de saut et d'âge inopérants (`STR-F17`) | promotion par âge active, unité prouvée | latence de queue bornée | `bench/io-file-attente` |
| priorité qui ne fait que monter (`CL-15`) | hausse et baisse | une demande surclassée revient à sa place | essai `lowering_priority_reorders_queue` |
| signature : un bloc faux continue (`STR-F19`) | jamais livré | sûreté | essai `corrupt_block_is_never_delivered` |
| mappage coupé sur Mac par accident (`STR-F6`) | aucun mappage, par règle | aucun blocage de page | `bench/io-mmap` |
| aucune classe de service sur Apple (`STR-F18`) | classe par rôle, réglée | intention dite au système | essai `io_threads_carry_their_class` |
| dix essais de lecture en dur | `io.read.retry_count` | réglable | essai d'effet |
