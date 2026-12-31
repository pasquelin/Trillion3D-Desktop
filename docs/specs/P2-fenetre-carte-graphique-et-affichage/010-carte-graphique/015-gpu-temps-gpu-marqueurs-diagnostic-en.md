# gpu — 3.21 Temps GPU, marqueurs, diagnostic en trois étages, appareil perdu (T-GPU-16, T-GPU-7, T-EFX-24, EX-10, EX-11, EX-17, Q-7, Q-8) … 3.24 Le contrat d'une réalisation WebGPU (chemin 2 de l'export, T-WEB-12 à T-WEB-14)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.21 Temps GPU, marqueurs, diagnostic en trois étages, appareil perdu (T-GPU-16, T-GPU-7, T-EFX-24, EX-10, EX-11, EX-17, Q-7, Q-8)

**Temps GPU.** Une bande porte des **portées de temps** (`begin_timing(label)`,
`end_timing`), une par passe au moins. Par API : requêtes d'horodatage (Direct3D 12,
Vulkan), tas de compteurs de Metal 4 (Apple7) ou échantillons aux frontières d'étage de
Metal 3. Les valeurs reviennent par l'anneau de lecture, N images plus tard, et nourrissent :
les chronologies GPU du profileur (`GpuTimeline` de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, une par file native) ;
`FrameLoad::gpu_ns` et `PresentationClock::last_gpu_end` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (horloge GPU étalonnée
sur l'horloge monotone : étalonnage de Vulkan, de Direct3D 12, échantillonnage des horloges de
Metal, par la fonction F24 de la frontière, au point de service, une fois par
`gpu.timing.calibration_ms`) ; le budget en millisecondes des effets (T-EFX-24) ; le répartiteur (§3.22). Un fil de
forum signale un tas d'horodatages qui rend zéro sous Metal 4 (A10) : le lot Metal a un essai
pour ce cas, et retombe sur le début et la fin du command buffer.

*(précisé le 2026-12-22, demande 183 : les temps de la carte sous Metal 4)* Règles d'écriture et de
lecture sous Metal :

- **Entre deux encodeurs.** Le command buffer écrit chaque horodatage entre deux encodeurs, jamais
  dans un encodeur. Dans un encodeur, une carte à tuiles rend zéro, ou l'heure de la fin de la passe.
- **Passe de copies ou de calcul.** L'encodeur ouvert se ferme pour l'horodatage ; la commande
  suivante en ouvre un autre. Une coupure écrite dans l'encodeur fermé retient encore les commandes
  placées après l'horodatage.
- **Passe de rendu.** Elle n'est jamais coupée pour un horodatage. Les marques posées avant le premier
  dessin s'écrivent avant l'ouverture de la passe ; sans dessin, celles posées avant la première fin
  de portée. Les autres marques s'écrivent à la fin de son encodeur. Une portée qui contient
  le premier dessin mesure donc la passe de rendu entière. Une portée fermée avant lui est vide.
  Une portée ouverte après un dessin, puis fermée dans le même encodeur, n'est pas mesurée. Elle le
  dit *(précisé le 2026-12-26, demande 210)* : `gpu.timing.get` donne `timed: false` pour cette portée.
  Son `gpu_ns` est vide, et le temps de l'image ne la compte pas. L'éditeur ne la montre pas
  parmi les étapes.
  *(Précisé le 2026-12-29, demande 210.)* La portée dit aussi sa raison, dans `untimed`.
  `inside_render_pass` : elle est entre deux dessins d'une passe de rendu. `whole_submission` : la carte
  donne seulement le temps d'un envoi entier (voir « Le repli »). Le panneau de débogage nomme ces étapes
  et leur raison sous les étapes mesurées ; `editor.debug.get` donne la même phrase (`why`).
  **Pourquoi Metal 4 ne donne pas ce temps** *(recherche du 2026-12-29)*. Metal 4 a bien une commande dans
  l'encodeur, `writeTimestamp(granularity:after:counterheap:index:)`. Sa documentation garantit seulement
  la fin des dessins qui précèdent ; le temps « peut aussi comprendre des opérations suivantes ». Avec la
  granularité `relaxed`, Metal peut mesurer au bord de l'encodeur. Avec `precise`, il peut couper
  l'encodeur, ce qui a un coût. Sur la carte essayée, une marque au milieu de la passe prend l'heure de sa
  fin. Une carte à tuiles mêle les dessins de toute la passe : aucun temps propre n'existe sans coupure.
  Sources : commentaires de `MTL4RenderCommandEncoder` et de `MTL4CounterHeap` dans le SDK ;
  <https://developer.apple.com/documentation/metal/mtl4rendercommandencoder/writetimestamp(granularity:after:counterheap:index:)> ;
  <https://developer.apple.com/forums/thread/835743>.
  **Donc, une coupure demandée.** Le réglage `gpu.timing.split_passes` (éteint par défaut) coupe la passe
  de rendu entre deux dessins que sépare le début ou la fin d'une portée. Chaque effet a alors son temps.
  L'enregistreur pose la coupure juste avant le dessin suivant : jamais avant le premier dessin, jamais
  après le dernier. Une bande qui reprend une passe suit les dessins de la bande d'avant : sa première
  portée est coupée aussi, car les bandes d'une passe se suivent dans un même encodeur (demande 106).
  Chaque coupure range puis recharge les cibles : l'image coûte plus, et son temps n'est
  plus celui du jeu. Le réglage sert à une mesure. Éteint, il coûte une comparaison par dessin. Le graphe
  enregistre de nouveau ses bandes gardées à l'image qui suit un changement de ce réglage ou de
  `gpu.timing.scopes`. Une portée posée dans celle de sa passe compte seulement avec
  `gpu.timing.scopes` à `labels`. Sur une carte qui date seulement un envoi entier, le réglage ne coupe rien.
  **Reste au lot `graphe-tuiles` de la spec 012.** Quand il réunit des passes, il ouvre une portée par
  effet dans la passe réunie. Le réglage donne alors le temps de chaque effet.
  Une coupure peut partager la passe en plusieurs encodeurs. Une portée fermée avant la coupure mesure
  alors seulement la partie de la passe qui la précède.
- **Les places.** Le tas a `gpu.readback.slots` × images en vol places par file native, réservées à
  l'ouverture. Un lot jeté rend ses places.
  *(Précisé le 2026-12-26, demande 400.)* Metal 4 borne les places d'un tas et ne donne cette borne que
  dans l'erreur d'un refus : 4 096 sur une carte M2 Max. La frontière demande donc un seul tas ; si la
  carte le refuse, elle essaie les puissances de deux inférieures, puis fait autant de tas qu'il en faut.
  Aucune borne n'est écrite en dur. Tout nombre de cases permis par le réglage garde ainsi ses temps.
- **La lecture.** Le processeur lit les places au point de service, une fois la valeur de l'envoi
  atteinte. Il n'attend jamais la carte. Metal alloue les octets de chaque suite de places lue ; la
  frontière les rend aussitôt.
- **Les pertes.** Une marque sans place, un horodatage nul, ou égal au dernier lu à cette place, est
  perdu et compté, avec le reste de son envoi. Ce reste est lu quand même : chaque place sait ainsi ce
  qu'elle contenait, et une place non écrite plus tard ne donne jamais un ancien temps.
- **Metal 3** *(précisé le 2026-12-26, demande 194)*. Metal 3 n'a pas de tas de compteurs. Une marque
  est la fin d'une passe de copie à elle, placée entre deux passes du lot. Cette passe attend la
  barrière de la file, remplit quatre octets que rien ne lit, puis met la barrière à jour. Sans ce
  remplissage, une carte peut ne rien échantillonner. Chaque place tient deux échantillons, le début
  et la fin ; la fin est lue. Un échantillon en erreur vaut une place non écrite. L'horloge de la carte
  et ces échantillons sont en nanosecondes. Les règles de la passe de rendu et des pertes sont celles
  de Metal 4.
- **Ce que cela coûte : non mesuré** *(précisé le 2026-12-26)*. Aucun banc de `bench/` ne donne encore
  ces coûts.
  - Une marque de Metal 3 ajoute une passe de copie, une attente de la barrière, un remplissage de
    quatre octets et une mise à jour de la barrière. `bench/prep-gpu-marqueurs` (B-GPU-11, à écrire)
    mesurera son temps sur la carte. `bench/gpu-enregistrement` (à écrire) mesurera son encodage.
  - L'ouverture réserve toutes les places, même quand `gpu.timing.scopes` vaut `off`. Sous Metal 3, elle
    fait aussi un descripteur de passe par place. `bench/gpu-enregistrement` mesurera le temps et la
    mémoire de cette réserve.
- **Le repli : le temps de chaque envoi** *(précisé le 2026-12-28, demande 194)*. Il sert dans trois cas.
  - Le cas forcé : `gpu.path.force.timing` vaut `command_buffer`.
  - La carte n'échantillonne pas aux frontières d'étage, ou refuse son tas.
  - Le cas automatique : toutes les marques d'un envoi lisent zéro, et la carte n'a encore donné aucun
    temps. Cet envoi est perdu et compté ; les suivants ont leur temps. Un tas qui a déjà donné un temps
    marche : ses zéros restent des pertes. L'appareil garde le repli jusqu'à sa réouverture, et le
    journal le dit une fois.
- **Ce que le repli mesure.** Metal 4 donne le début et la fin de chaque envoi dans son retour. Metal 3 les
  donne sur le command buffer fini : la frontière le tient jusqu'à sa lecture. Chaque envoi natif d'une
  soumission qui a une portée devient une portée extérieure, `gpu.commit`, mesurée. Deux envois d'une file
  qui se recouvrent ne comptent jamais deux fois le même temps. Les portées enregistrées sont données avec
  `timed: false`. Le temps de l'image est donc juste ; celui de chaque passe n'est pas connu.
- **Tous les envois d'une soumission, ou aucun temps.** Une soumission qui présente fait plusieurs envois. Rien
  n'ordonne leurs retours, et le dernier suffit à dire la valeur atteinte. Chaque envoi dit donc combien la
  soumission en fait. La lecture attend tous les retours, puis range les envois dans l'ordre de la carte. S'il en
  manque un (file pleine, envoi en échec), la soumission n'a aucun temps, et ses marques sont comptées perdues.
  Essai `a_submission_has_the_times_of_all_its_commits_or_none`.
- **Ce que coûte le repli.** Aucune marque n'est écrite sur la carte. Chaque envoi d'une soumission qui a une
  portée fait un dépôt dans une file réservée une fois, sans allocation. Une soumission sans portée
  (`gpu.timing.scopes` à `off`) ne note rien et ne tient aucun command buffer : elle paie un test, et son retour
  deux lectures de mémoire. Il en est de même sur une carte qui chronomètre ses passes. L'heure de l'hôte est portée dans l'horloge de la carte
  par la différence lue à chaque étalonnage.

**Étage 1, toujours actif, dans un jeu livré compris.** Un **anneau de marqueurs** par image
en vol : au début et à la fin de chaque passe, le GPU écrit l'identifiant de la passe et le
numéro de l'image. Direct3D 12 : écriture immédiate dans un tampon ; Vulkan : marqueur de
tampon de l'extension d'AMD ou points de contrôle de celle de NVIDIA quand ils sont lus, sinon
un remplissage de quatre octets ; Metal : étiquette de chaque encodeur et état d'exécution par
encodeur (option de command buffer), plus un remplissage de quatre octets dans le flux. Pour
une passe dont l'encodage est gardé, les marqueurs sont écrits par un petit lot propre à
l'image, soumis juste avant et juste après le lot gardé (§3.13) : le numéro de l'image reste
juste, et le lot gardé n'écrit jamais l'anneau. Coût
publié par B-GPU-11 ; `gpu.diag.markers` le règle (`passes` par défaut, `commands` en
développement, `off`). Les contrôles de génération de poignée et de bornes restent actifs
(Q-8). Les **étiquettes et groupes de débogage** posés dans l'encodage (les groupes de la bande,
l'étiquette de chaque encodeur sous Metal) sont des commandes de la bande, encodées par la
frontière (F16t de l'annexe du §10) : elle copie chaque chaîne dans une zone à elle, terminée par
un nul, et referme les groupes encore ouverts à la fin de chaque command buffer.

**Étage 2, en développement et en essai.** Validation des API (couches de validation Vulkan,
couche de débogage de Direct3D 12 et sa validation sur le GPU, validation de l'API et des
shaders de Metal), seule capable de voir une lecture par indice non déclarée ; et le
vérificateur strict (§3.9). Ce qui doit être choisi avant l'ouverture de l'appareil le dit :
la validation de Direct3D 12 et de Vulkan prend effet à la réouverture de l'appareil, celle
de Metal au lancement du processus (variable d'environnement posée par l'outil `t3dd` quand
le réglage est vrai) ; aucune ne demande de recompiler (EX-11).

**Étage 3, les mécanismes des API et les outils des fabricants.** DRED de Direct3D 12 (fil
d'Ariane automatique et faute de page, à poser avant l'appareil) ; `VK_EXT_device_fault` et le
rapport de liaison d'adresses (K6) ; erreur de command buffer et informations par encodeur
sous Metal. Les outils des fabricants (débogueur de plantage de NVIDIA, détective de plantage
d'AMD) sont des **crochets chargés s'ils sont présents**, jamais liés ni requis (DEC-156,
DEC-158), après lecture de leur licence. Ils s'initialisent avant la création de l'appareil, par la
frontière, dans l'ordre que leur bibliothèque demande (P136).

**Le rapport de panne** (EX-10, EX-17). Écrit en local (`gpu.crash.dir`), en JSON : appareil,
pilote, système ; type de faute et adresse quand l'API la donne ; **dernière passe commencée
et non finie** par file (anneau de marqueurs) ; ressources déclarées par la bande fautive, avec
leurs noms ; valeurs des compteurs ; compteurs de pipelines ; réglages effectifs. Rien n'est
envoyé (DEC-158) ; `gpu.crash.export` le copie où l'on veut.

**Appareil perdu** (CL-7, RHI-R13). Après le rapport, `gpu.lost.policy` choisit : `reopen`
(le défaut, décidé par DEC-241, question 2 du §13.4) arrête le module `gpu` et ceux qui le requièrent, puis
les rallume par l'hôte des modules de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; chacun recrée ses ressources dans son
`install`, comme au premier démarrage ; au plus `gpu.lost.max_reopens` fois par session.
`stop` arrête proprement le jeu. Jamais l'arrêt brutal du processus.

**Pannes provoquées, et ce qu'un essai peut prouver** (`gpu.crash.simulate`, marque `test`).
Provoquer une panne ne doit jamais passer par un appel invalide. Or, sur Metal et sous Vulkan,
aucune source lue aujourd'hui ne donne un moyen permis de perdre l'appareil : qu'un shader valide
qui tourne au-delà du délai de garde du système perde l'appareil sans emploi incorrect n'est
établi par aucune page lue, et ce moyen n'est donc pas retenu. La promesse du §1 est réduite à
ce que des essais tiennent. Quatre genres, chacun là où il est permis :

- `hang` et `page_fault` : **backend de référence seulement**, qui simule la panne au milieu
  d'une passe. La chaîne entière (panne vue dans le délai, anneau recopié, rapport qui nomme la
  passe, politique appliquée) y est prouvée par `hang_is_reported_within_deadline` et
  `provoked_fault_names_the_pass`.
- `device_removed` : là où l'API offre de retirer l'appareil pour l'essai (Direct3D 12 : retrait
  volontaire de l'appareil, règle non relue aujourd'hui, lot `d3d12-L4`). Posé pendant une pause
  (ci-dessous), il prouve la chaîne sur une vraie API : `provoked_fault_names_the_pass` sous
  Direct3D 12.
- `pause_after_pass_begin` : **sur chaque API réelle, Metal compris**. La frontière soumet une
  passe d'essai faite de marqueurs, en deux temps. Le premier envoi (Vulkan, Direct3D 12) ou le
  premier encodeur du command buffer (Metal) écrit le marqueur de début ; la file attend ensuite,
  **entre deux envois** (Vulkan, Direct3D 12) ou **entre deux encodeurs** (Metal, hors de tout
  encodeur ouvert), une valeur que la frontière signale elle-même plus tard ; le second envoi ou
  encodeur écrit le travail et le marqueur de fin. La pause ne se pose donc **jamais au milieu
  d'une passe de rendu native**, qu'aucune API ne laisse enjamber une attente (P41) ; le nom du
  genre dit ce qu'il fait : le GPU s'arrête après le début d'une passe, avant son travail.
  Moyens permis :
  - Metal : l'attente d'un événement encodée dans le command buffer, qui suspend « les passes
    suivantes du buffer jusqu'à ce que l'événement atteigne la valeur » (fiche
    `encodeWaitForEvent(_:value:)` d'Apple, résultats de recherche, page non ouverte ; relue par
    le lot `metal-L4`) ;
  - Vulkan : l'attente d'un sémaphore à compteur soumise avant son signal, que le processeur pose
    ensuite (« wait-before-signal », tutoriel des sémaphores à compteur de docs.vulkan.org,
    résultats de recherche ; règle relue par le lot `vulkan-L4`) ;
  - Direct3D 12 : l'attente de la file sur une fence que le processeur signale (non relue, lot
    `d3d12-L4`).

  Pendant la pause, la frontière recopie l'anneau par lectures volatiles (F14), construit le
  rapport et vérifie qu'il nomme la passe commencée et non finie, puis signale la valeur (signal
  par le processeur). **Le fil qui la relâche de toute façon est le fil de veille de l'appareil**
  (§3.11) : il arme l'échéance `gpu.crash.pause_ms` comme celles des pannes, et signale la valeur
  à son réveil, même si le fil de l'essai s'est arrêté ; la destruction de l'appareil la signale
  aussi. Aucune file ne reste arrêtée, et la pause reste sous le délai de détection d'un blocage,
  le nôtre comme celui du système (réglage `gpu.crash.pause_ms`, §9). Essai `paused_pass_is_named_by_markers` : il prouve,
  sur chaque API, que les marqueurs s'écrivent, se relisent et nomment la passe. Il ne prouve pas
  que l'anneau reste lisible **après** une vraie perte : le §10 le laisse non vérifié (lots
  `*-L4`).

**Une vraie panne d'une vraie carte** n'est provoquée par aucun essai : elle se rattache quand
elle arrive, et son rapport porte `pass_tied` (vrai si l'anneau a nommé une passe ; faux sinon,
avec la raison : anneau illisible, aucune passe ouverte, marqueurs éteints). Les comptes de
pannes rattachées et non rattachées sont publiés par `gpu.status`, et l'événement
`gpu.crash.reported` porte `pass_tied`. Aucun taux de rattachement sur une vraie carte n'est
annoncé avant qu'une panne réelle soit relevée (essai `fault_report_says_whether_tied`). Un genre
demandé hors de l'API qui le permet est refusé par son nom (F32 de l'annexe du §10).

**Captures** (T-GPU-7). `gpu.capture.export` déclenche une capture de l'outil présent (Metal :
gestionnaire de captures, qui exige que le processus l'autorise au lancement ; RenderDoc par
son interface chargée si présent ; PIX par sa bibliothèque si présente), bloquée et dite sinon.

### 3.22 Le répartiteur processeur et carte graphique (module `offload`, DEC-173, DEC-174)

Ce que DEC-173 a posé en P1 (une tâche peut déclarer une version GPU, `gpu_variant`,
`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23 ; la boucle lit le temps GPU, `FrameLoad`) prend son code ici.

- **Mesure** : à chaque image, `FrameLoad` (temps processeur, temps GPU de la couche, période)
  et, pour chaque nœud à deux versions, son coût de chaque côté (temps des nœuds de
  l'ordonnanceur, portées de temps GPU étiquetées).
- **Décision** au point de service, avec hystérésis (`offload.hysteresis_ms`) : le temps
  libre du GPU va d'abord à l'image, puis aux **travaux de fond**, puis au soulagement du
  processeur ; jamais au-delà de `offload.gpu_headroom_permille` de la période ; jamais une
  relecture d'un résultat GPU dans la même image ; jamais un nœud au déterminisme exigé (refusé
  par l'ordonnanceur). Le coût du transfert compte : mémoire unifiée ou séparée (fait
  `gpu.unified_memory`).
- **Travaux de fond** (`GpuJob`) : le module de tâches de calcul partagé (T-PHY-9 : physique
  d'effets ; T-AUD-9 : travaux audio tolérant un bloc de retard ; T-EFX-29 : effets de fond ;
  T-ANI-11 : skinning et foules) : une bande de calcul sur la file `Background`, un budget en
  microsecondes, un résultat lu par l'anneau de lecture ou laissé sur le GPU ; soumis après
  l'image, jamais avant.
- **Bascule** : par une demande à l'ordonnanceur (choisir la version d'un nœud, §13.6), au
  point de service, jamais au milieu d'un pas.
- **Forcer ou épingler une version** (pour un banc, un essai, un agent qui veut un résultat
  reproductible) : la commande `offload.variant.set { node, variant: auto | cpu | gpu,
  dry_run? }` épingle la version d'un nœud à deux versions pour la session (`auto` rend la main
  au répartiteur), et le réglage à clé `offload.variant.pin` (clé : le nom du nœud) l'épingle
  dans un projet ou un profil. `offload.status` dit, pour chaque nœud, la version prise et si
  elle est épinglée, par qui (commande ou réglage). Une version GPU épinglée sur un appareil
  qui ne la porte pas est refusée par son nom (`offload.variant_unavailable`) ; un nœud au
  déterminisme exigé refuse toute version GPU (l'ordonnanceur le dit).
- Commandes `offload.status`, `offload.job.list`, `offload.variant.set` ; réglages `offload.*` (§9).

### 3.23 L'interface d'un backend, la console (DEC-148 point 4)

Un backend implémente **un petit nombre de traits objets**, appelés à des frontières froides
(D14 : aucun générique public entre crates) :

| Trait | Appelé | Ce qu'il fait |
|-------|--------|---------------|
| `GpuBackend` | au démarrage, au changement d'adaptateurs | lister les adaptateurs, leurs capacités et identités ; ouvrir un appareil |
| `DeviceBackend` | création et rendu d'objets (hors image ou au point de service) ; par bloc de bandes (encodage natif) ; par soumission ; par le fil de veille | créer, retirer et rendre tas, ressources, vues, échantillonneurs, pipelines, structures, surfaces (la preuve du rendu est à elle, §3.12) ; écrire une case de table ; **encoder un bloc de bandes** ; soumettre ; attendre l'une de plusieurs valeurs avec délai ; lire les valeurs atteintes ; lire marqueurs, fautes et horodatages |
| `SurfaceBackend` | par la présentation | acquérir, présenter, recréer, lire les horodatages |

Tout le reste (sous-allocation, tables, files repliées, bandes, retrait, anneaux, vérificateur,
rapports, commandes, réglages) est **commun** et n'est jamais réécrit par un backend. Un
backend de console vit dans le dépôt du constructeur, sous sa licence (DEC-148 point 4), et
se branche par `GpuBackend`. Pour le prouver juste, `t3dd_gpu::conformance` est un **jeu
d'essais de conformité** que tout backend joue (derrière l'option `conformance` de `t3dd_gpu`,
que seuls les essais des réalisations activent, comme `reference-backend` : absent d'un jeu
livré, il ne pèse rien dans son binaire, DEC-101) : bandes de référence (copies, effacements,
coupures, compteurs, lots indirects, retrait, lectures), résultats comparés par empreinte à
ceux du backend de référence. Les trois backends de P2 le jouent en CI (lavapipe, WARP) et sur
la machine de mesure (Metal).

### 3.24 Le contrat d'une réalisation WebGPU (chemin 2 de l'export, T-WEB-12 à T-WEB-14)

Le contrat admet une réalisation WebGPU sans rien changer ailleurs : capacité de liaison
`Bounded` (tableaux, atlas, groupes en nombre borné, au lieu des tables par indice), une seule
file (les quatre files logiques repliées), limites demandées à l'ouverture et lues ensuite,
familles de pipelines par capacité, pas de rayons, de mesh ni de tessellation (refus nommé à
l'export, T-NON-65), coût d'un appel d'API publié au profileur (T-WEB-14). En P2, un **profil
de capacités simulé** de ce genre fait tourner le jeu d'essais de conformité sur le backend de
référence, pour que le moteur ne suppose jamais les tables par indice. La réalisation elle-même
est un lot de `374-export-web/003-export-web-sommaire-et-validation.md` (P8b), comme DEC-215 l'a décidé (§13.1).

