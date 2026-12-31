# gpu — 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée … 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15) (partie 1/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée

**Quatre genres de mémoire** (`MemoryKind`) : `Device` (lue par le GPU, la plus rapide),
`Upload` (écrite par le processeur, lue par le GPU), `Readback` (écrite par le GPU, lue par le
processeur, en cache), `DeviceVisible` (mémoire du GPU que le processeur écrit directement :
mémoire unifiée, ou fenêtre visible d'une carte séparée). Chaque réalisation dit quel type
natif sert chaque genre ; sur une mémoire unifiée, `Device` et `DeviceVisible` se confondent
et l'envoi devient une écriture directe ; sur une carte séparée, l'envoi passe par une copie,
sauf pour les petites données qu'un anneau d'envoi placé en `DeviceVisible` reçoit directement,
toujours par une tranche de cet anneau (F12) (fait `gpu.unified_memory`, taille de la fenêtre
lue).

**Tas et sous-allocation.** Toute ressource durable vit dans un **tas** de
`gpu.heap.block_bytes` (défaut dérivé d'une règle sur le budget ; `to_measure`, B-GPU-5),
sous-alloué par un allocateur à deux niveaux de listes libres (temps constant à l'allocation
et à la libération, fragmentation bornée), dont les métadonnées sont dans un `Pool` réservé
à la création du tas : **aucune allocation du tas du processeur pour allouer de la mémoire
GPU**. Au-delà de `gpu.heap.dedicated_min_bytes`, une ressource a son allocation propre.

**La taille d'un bloc suit le besoin** (demande 178). Le budget de la machine ne dit pas ce qu'un
projet emploie : un bloc d'un soixante-quatrième du budget prenait 1 Gio pour 94 Mo. Chaque genre de
mémoire ouvre donc un premier bloc de `gpu.heap.first_block_bytes`. Le bloc suivant double le plus
grand bloc ouvert de ce genre, jusqu'à `gpu.heap.block_bytes`, et tient toujours la ressource
demandée. `gpu.heap.block_bytes_ceiling` borne ce que la règle du budget donne. Un
`gpu.heap.block_bytes` écrit par la personne donne tous les blocs de cette taille. Tant que
rien n'est rendu, la mémoire ouverte reste ainsi sous un premier bloc plus deux fois la mémoire
prise, par genre ; un bloc à moitié vidé reste ouvert. Au point de
service, les blocs vides au-delà d'un par genre sont rendus, sans attendre que la mémoire manque ;
le plus petit reste, pour qu'une ressource qu'il tient, refaite souvent, n'ouvre pas de bloc. L'ouverture
d'un bloc garde sa place et ses promesses d'avant. État de l'art lu le 2026-12-22 : Vulkan Memory
Allocator (blocs de 256 Mio au plus, commencés au huitième), D3D12 Memory Allocator (64 Mio, même
départ), `gpu-allocator` (4 à 256 Mio, croissance par genre).

Les classes de tas suivent ce que l'appareil permet (Direct3D 12 au palier 1 sépare tampons,
cibles et autres textures ; le palier 2 les mêle). Chaque allocation porte un
`MemoryAccount` déclaré par le module qui la demande (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : la mémoire GPU se lit par
module.

**Placement et alias (pour `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, Q-5 de la spec).** Une ressource se **place** à
un décalage d'un tas (Direct3D 12 : ressource placée ; Vulkan : liaison de mémoire à un
décalage ; Metal : tas de placement, dès Apple2, A1, §3.2 P-6). Deux ressources dont les vies ne se
recouvrent pas partagent la même plage ; la coupure `Alias` les sépare (§3.9). Une ressource
placée est gardée par empreinte de sa description et de son décalage : un graphe qui
recompile la même chose ne recrée aucun objet natif. Le choix des recouvrements est au
render graph.

**Anneau d'envoi** (EX-16, RHI-R15). Par image en vol, une région linéaire de
`gpu.upload.bytes_per_image` octets en `Upload` (ou `DeviceVisible`). Un enregistreur y prend
ses octets exacts par la réalisation (`upload_write`, ligne 110 de l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive)), le décalage aligné sur `GpuLimits::upload_align_bytes`, sans verrou ; aucun morceau n'est gardé d'un envoi à l'autre ; il écrit dans sa
tranche, le temps du rappel, sans plus rien partager. La région revient quand le compteur de l'image est atteint.
**La taille d'une région suit le besoin** (demande 178). `gpu.upload.bytes_per_image_ceiling` borne
la région de départ que donne le budget. L'anneau grandit au point de service, comme après un refus,
dès qu'une image prend plus de `gpu.upload.grow_permille` de sa région : il demande le double, et
une scène qui grossit ne perd pas d'image. Cet
agrandissement d'avance se fait en entier ou pas du tout : il ne prend jamais la dernière mémoire
libre. Une demande d'avance déjà servie, ou retenue par le budget, ne redemande rien. La taille d'un
envoi **refusé** que le budget retient est gardée (demande 196) : le point de service la redemande dès
que le budget laisse plus de place qu'alors, sans autre refus. Une mémoire rendue demande ce point de
service. Rien n'est essayé tant que la place reste la même. `gpu.memory.status` dit où en est l'anneau
et quoi faire (`upload.growth`, `upload.growth_wanted_bytes`, `upload.growth_advice`). Un envoi qui saute d'un coup au-delà de la région est
refusé une fois, compté, puis tient après l'agrandissement. Un anneau déjà agrandi qui refuse encore
double au moins. `gpu.upload.bytes_per_image` écrit par
la personne passe outre le plafond.

**Dans la frontière** (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 4) : l'anneau est un `UploadRing`, un tampon marqué
« anneau d'envoi » (F6) coupé en régions, une par image en vol ; le pointeur de la mémoire est lu
une fois à la création par `contents()` et gardé dans un `AtomicPtr<u8>` de l'anneau (aucune marque
**neuve**, aucun message par tranche : l'anneau tient son tampon en vie, pour que le pointeur reste
valide même si l'appelant rend la case de la table, sous l'enveloppe des tampons de la frontière et
donc sous la marque P171, dont la liste le nomme depuis l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive) ; aucun message n'est envoyé à
ce tampon depuis les workers) ; `begin_region(&self, device: &BridgeDevice,
region, after: Option<NativeWait>)` ouvre une région seulement quand la valeur `after` est
atteinte, lue sur le compteur de sa file dans l'appareil, sinon rend `RegionOutcome::NotYet` sans
attendre et sans rien changer (P32 ; ouverte : `RegionOutcome::Opened` ; l'ancien texte `006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1` (archive)) ;
`upload_slice(&self, region, bytes) -> Result<UploadSlice<'_>, UploadFull>` compte d'abord la tranche vivante dans le mot de sa région (une comparaison-échange qui ne réussit que sur une région ouverte ; l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive), lignes 110, 116 et 162), puis la prend par
**une comparaison-échange** sur la position de la région, qui n'avance que si la tranche tient
(`gpu.upload_full` sinon, la position inchangée et le compte redescendu) ; la fin de la tranche redescend le compte : trois écritures atomiques par tranche, sans message, allocation ni verrou ; chaque région tient sa ligne de cache (`CachePadded`, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive), ligne 162) ; elle rend un `UploadSlice` (`bytes(&mut self) ->
&mut [MaybeUninit<u8>]`, `offset(&self) -> u64`, son décalage dans le tampon) d'octets **non
initialisés** (un tampon placé n'est pas remis à zéro, et la fiche de `contents()` ne dit rien du
contenu de départ, lue le 2026-11-28), alignée sur `UPLOAD_SLICE_ALIGNMENT` (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne
7 : la plus stricte des contraintes d'une **source** de copie, pour qu'une tranche soit la source de
toute copie : `APPLE_BUFFER_COPY_ALIGNMENT`, 4 octets, d'un tampon vers un tampon, et, d'un tampon
vers une texture, un décalage multiple de la taille d'un pixel, ou d'un bloc pour un format
compressé, fiche `copy(from:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:to:…)`,
déjà tenue par la frontière ; leur **plus petit commun multiple** est **calculé** sur la table des
formats que la frontière admet, jamais écrit : 16 octets aujourd'hui, où toutes ces tailles sont des
puissances de deux, sans que la fonction constante le suppose ; retouches de l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 26) ; un seul `unsafe`, P190. Coût : au
plus `UPLOAD_SLICE_ALIGNMENT` − 4 octets de bourrage de plus par tranche (12 aujourd'hui), aucune opération de plus. Vulkan suit la même règle
(décalage multiple de la taille d'un bloc de texels ; règles non relues ici, lot `vulkan-pont-L1`) ;
Direct3D 12 demande un décalage multiple de 512 octets pour la source d'une copie vers une texture,
sauf quand l'appareil dit porter les copies sans cette contrainte (*Uploading texture data through
buffers*, Microsoft, lue le 2026-11-29) : une seule valeur pour toutes les tranches y perdrait
jusqu'à 511 octets par petite tranche, et sa frontière prendra l'alignement par sorte de tranche, à
son lot (`d3d12-pont-L1`). Pourquoi pas un ajout atomique (l'ancien texte `006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1` (archive)) : un ajout refusé
avance la position quand même, et des refus répétés, de tailles données par l'appelant, la
feraient boucler jusqu'à recouvrir une tranche vivante ; la preuve de P190 serait alors bornée par
le nombre de fils, pas exacte. Coût par tranche : une lecture atomique du pointeur, une
comparaison-échange sur la position (plus, seulement sous concurrence), une comparaison, et le compte de la tranche dans le mot de sa région, puis sa descente (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive), ligne 162) : trois écritures atomiques et trois lectures en tout ; aucun message, aucune
copie ; la forme « lecture, puis ajout » ne revient que si `bench/gpu-enregistrement` (tranches
prises par tous les workers) la montre plus rapide au-delà du bruit, avec sa preuve écrite.
**Règle de sûreté, posée sur la région et non sur le genre de mémoire** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 8 ;
§10 invariant 2, P30) : aucune région qu'une tranche du processeur peut écrire n'est jamais
destination d'une écriture de la carte, où que vive l'anneau (`Upload` ou `DeviceVisible`). La
frontière la tient ainsi :
- **la marque** se pose à la création, par F6 : la description de tampon de la frontière porte
  un champ « anneau d'envoi », que seul l'anneau de `t3dd_gpu` remplit ; un tampon ainsi marqué,
  de genre `Upload` ou `DeviceVisible`, **est refusé à sa création s'il demande un usage
  d'écriture de la carte** (destination de copie, stockage, cible : `gpu.usage_mismatch`), une
  comparaison hors image ;
- F12 ne donne de tranche que dans un tampon marqué ;
- toute écriture de la carte vers lui est alors refusée par la comparaison d'usage que la
  frontière fait déjà à l'encodage et à la création de vue (P17, P56) : **aucune comparaison de
  plus sur le chemin d'une image**.

Un tampon `DeviceVisible` non marqué ne donne jamais de tranche : la carte peut y écrire. Essai
`device_visible_upload_ring_refuses_gpu_writes` (un anneau en `DeviceVisible` : création avec
un usage d'écriture refusée ; copie vers lui et vue modifiable refusées).
Région pleine : `gpu.upload_full`, avec la taille demandée et la place restante ; jamais de
croissance pendant une image ; la région s'agrandit au point de service suivant, comptée, hors de la fenêtre de C-2, sous le budget (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 232) ; un changement de l'anneau que la réalisation refuse est compté (`upload.switch_refused`) et réessayé au point suivant *(l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 235, écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)*.

**Tampons à plages** (T-ANI-11). `RangeBuffer` : un tampon `Device` durable, découpé en plages
par le même allocateur ; on y écrit des différences par l'anneau d'envoi. Une plage
inchangée n'envoie rien. Une zone que l'image ne tient pas part en morceaux, sur plusieurs images, après les autres zones marquées ; aucune taille de plage n'est refusée (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 165). Une plage coûte 72 octets de mémoire du processeur pour son envoi, en deux zones, celle qui part et la zone neuve, si bien que sa fin part toujours (ligne 178), plus ses deux nœuds et la copie de ses octets (ligne 166). C'est la forme des tampons persistants du skinning et des foules.

**Budget et pression.** Le budget se lit (Metal : taille de travail recommandée et taille
allouée ; Direct3D 12 : `QueryVideoMemoryInfo` et sa notification ; Vulkan :
`VK_EXT_memory_budget` si présent), par la fonction F25 de la frontière, au point de service
(et sur l'avis de Direct3D 12, qui réveille le point de service ; Vulkan et Metal n'ont pas
d'avis : une lecture par point de service, une requête au pilote), et se publie (`gpu.memory.budget_bytes`, republié par le point de service du module à chaque budget neuf lu, second temps de `gpu-L2`, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 191). La pression
(`normal`, `warning`, `critical`) se classe par deux seuils réglables ; elle émet
`gpu.memory.pressure_changed` (déclaré et émis quand `modules-garde` est fusionné ; d'ici là, la pression se lit dans `gpu.memory.status` ; l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 192) ; à `critical`, le point de service rend les blocs de tas vides.
Direct3D 12 : l'éviction ne vise que des tas que leur propriétaire a marqués « évinçables »
(le chargement progressif, P4) ; un `MakeResident` qui échoue refuse l'envoi et le dit (§3.2
P-15). Éviction, retour en résidence et priorité de mémoire (Vulkan, quand l'extension est
lue) passent par la fonction F20, au point de service : un tas n'est évincé qu'une fois atteinte
la dernière valeur qui l'emploie, et rendu résident avant toute soumission qui le nomme (P151).

**Sous Metal, une ressource n'est nommée qu'une fois résidente** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 11 ;
P180). Un command buffer de Metal 4 ne rend rien résident de lui-même (ses encodeurs n'ont plus
les méthodes de résidence : un ensemble posé sur la file ou le command buffer les remplace,
*Understanding the Metal 4 core API*, lu) ; sous Metal 3, la règle de l'accès par
indice n'est pas relue (non vérifiée, §13.3), et la même règle s'y applique, par prudence. Apple : les ajouts et retraits d'un ensemble de résidence « ne
prennent effet qu'à l'appel de `commit()` », et Metal attache les ensembles de la file à un
command buffer « quand vous le validez » (fiche `MTLResidencySet`, lue le 2026-11-27). D'où :
- une ressource **placée dans un tas déjà résident** est résidente dès sa création (« ajouter …
  une ressource qui vient d'un tas rend le tas entier résident », même fiche) : nommable tout
  de suite ;
- une ressource **de son allocation propre** entre dans l'ensemble au point de service suivant,
  qui valide l'ensemble **une fois** pour tout ce qu'il a ajouté, puis lève le **bit « prête »
  du mot d'état** de chaque case (un `fetch_or`). Elle est donc **nommable après ce point de
  service** (une image peut enjamber un point de service : c'est le point, pas l'image, qui
  compte). Avant, un lot qui la nomme saute la commande et le dit
  (`gpu.not_resident_yet`) ; le contrôle ne coûte **aucune lecture de plus** : la lecture de la
  table lit déjà ce mot d'état (statut, génération) et y teste un bit de plus. Un second mot
  « prête », lu à part, coûterait une lecture `Acquire` par objet lu : écarté. `bench/prep-gpu-liaison`
  (B-GPU-1) chiffre la lecture de la table avec ce bit. Essai
  `own_allocation_is_named_from_the_next_image`. **Ce qui entre, et quand le bit se lève**
  (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 8) : entre dans l'ensemble **tout objet publié depuis le point de service
  d'avant dont la case tient encore l'objet**, vivant **ou déjà en retrait** : une vue peut tenir
  une ressource retirée avant son premier point de service (P13, §3.12 point 5), et un rendu ne
  peut pas précéder ce point, puisqu'il attend `K ≥ r` ; le bit « prête » n'est levé que sur ce
  qui est entré, après la validation qui le contient ; un mot qui passe en retrait **garde** son bit
  « prête » (le rendu en deux temps ne le lit qu'à dépendants nuls, donc sans vue). Coût : rien de
  plus par image ; au point de service, un ajout à l'ensemble pour un objet retiré avant d'y être
  entré, cas rare, qui en sort au rendu en deux temps comme tout autre. Essai
  `retired_before_service_resource_held_by_a_view_becomes_resident` ;
- **une vue** (F7) n'écrit sa case que si sa ressource est prête. Sinon, la case est réservée :
  elle garde **la vue neutre** qu'elle tient depuis son dernier rendu (§3.12 point 6), ou depuis
  l'ouverture pour une case jamais servie (F2 remplit toute la table de la vue neutre, une fois,
  hors image ; l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive)), si bien
  qu'un shader qui lit cet indice pendant l'image lit la texture neutre, jamais une ressource non
  résidente (une vue de tampon n'attend jamais : point suivant, l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive)) ; elle est posée sur une pile sans verrou chaînée dans les métadonnées
  des cases elles-mêmes (rien ne s'alloue), que le point de service **prend entière en un seul
  échange** (aucune case ne peut revenir sous un ancien sommet : pas de problème ABA) ; il écrit
  chaque case juste après la validation qui rend sa ressource résidente (la vue retient sa
  ressource, P13 et §3.12 point 5). L'appelant n'a rien à refaire. Essai
  `view_case_waits_for_residency`.
- **la valeur neutre a la sorte de la vue** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 9). Une case de texture vide
  tient l'identifiant de la **texture neutre** ; une case de tampon vide tient l'adresse du
  **tampon neutre** : un tampon de l'appareil, de son allocation propre, créé à l'ouverture avec la
  table, de `gpu.bind.neutral_buffer_bytes` octets (§9), **mis à zéro par sa création** (fiche
  `makeBuffer(length:options:)` : « crée un tampon que la méthode remplit de zéros », lue le
  2026-11-29), résident avec la table et gardé à F3 comme la texture neutre. La table de Metal 4
  ne range pas les sortes à part : une case jamais servie, dont aucun indice n'est encore donné,
  garde la valeur de l'ouverture (la texture neutre) ; une case que sa vue rend reçoit la valeur
  neutre **de la sorte de cette vue** (l'écriture du nul prend la sorte). **Une vue de tampon ne se crée que sur un tampon prêt** : sur un tampon de son allocation
  propre qui attend encore la résidence, F7 refuse par `gpu.not_resident_yet`, avant tout appel
  natif, au lieu de mettre la case en attente comme pour une texture. Raison : une vue de texture
  neutre se lit sans risque à toute coordonnée (une texture d'un texel), alors qu'un shader lit un
  tampon par son adresse jusqu'à la taille **du vrai tampon**, que le tampon neutre ne peut pas
  avoir pour tout tampon ; une case de tampon n'est donc jamais lue avant de tenir l'adresse de sa
  ressource. Le tampon neutre ne sert donc qu'après le rendu d'une vue de tampon (un indice
  périmé, §3.7) : il garde « jamais une mémoire rendue » pour toute lecture dans ses
  `gpu.bind.neutral_buffer_bytes` premiers octets ; au-delà, la lecture d'un indice périmé est de
  la classe « ce que fait la carte », non tenue, comme toute lecture d'un shader hors de son tampon.
  Ce que voit l'appelant : le délai d'un point de service avant de créer la vue d'un grand tampon
  créé à part, le même que pour le nommer (ci-dessous) ; `t3dd_gpu` rend `GpuError::NotResidentYet`
  (rien de pris : ni case, ni compte), le point de service suivant valide l'ensemble et demande
  l'image suivante, et l'appelant refait la vue quand `buffer_state` dit `Ready`, une image plus
  tard (retouches de l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 18). **La règle est commune** : une vue de tampon ne se
  crée que sur un tampon `Ready`. Vulkan : tout tampon est toujours `Ready`, le refus n'y vient
  jamais. **Direct3D 12** : un tampon d'un tas évincé est `AwaitingResidency` (§4, P151) ; sa vue est
  refusée de même, par le même code, avant tout appel natif, et l'appelant la refait quand
  `buffer_state` redit `Ready`, après le point de service qui rend son tas résident (F20). Raison :
  un descripteur survit à l'éviction (« resource descriptors … are not invalidated after Evict »),
  mais la carte ne doit jamais employer un objet non résident (« Applications must use fences to
  ensure the GPU doesn't use non-resident objects »), fiche `ID3D12Device::MakeResident`, lue le
  2026-11-29 ; or une case de la table se lit sans qu'aucune soumission nomme sa ressource. Ce qui
  ramène le tas en résidence est la règle de F20 (P151, lot `d3d12-L3`, non relue ici). **Le tampon
  neutre, par API** (qui le crée, qui lit le réglage) : **Metal**, toujours (la table de Metal 4
  tient des adresses, sans descripteur nul) ; **Direct3D 12**, jamais : la case d'une vue de tampon
  rendue reçoit le descripteur nul de la sorte de la vue (« A null pResource is used to initialize a
  null descriptor, which guarantees D3D11-like null binding behavior (reading 0s, writes are
  discarded) », fiche `ID3D12Device::CreateShaderResourceView`, lue le 2026-11-29 ; la vue de tampon
  constant n'est pas relue, lot `d3d12-pont-L1`, qui crée le tampon neutre pour elle si le nul n'y
  est pas défini), et le réglage n'y a d'effet que dans ce cas ; **Vulkan**, seulement quand la
  fonction `nullDescriptor` de l'extension de robustesse n'est pas lue sur l'appareil (« descriptors
  can be written with a VK_NULL_HANDLE resource or view, which are considered valid to access and act
  as if the descriptor were bound to nothing », fiche `VkPhysicalDeviceRobustness2FeaturesKHR`, lue
  le 2026-11-29 ; ce qu'une lecture du nul rend n'y est pas écrit : non relu, lot `vulkan-pont-L1`),
  ou pour un tampon lu par son adresse : la frontière le crée alors à l'ouverture et lit le réglage.
  Là où il n'est pas créé, le réglage ne coûte rien. Coût : rien par image ; à
  l'ouverture, une allocation de `gpu.bind.neutral_buffer_bytes` là où le tampon neutre est créé. Essais
  `buffer_view_case_holds_the_neutral_buffer` et `buffer_view_on_a_buffer_not_ready_is_refused`.

**Ce que voit l'appelant, et pourquoi le délai reste** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 11). Sous Metal, une
ressource **de son allocation propre** (au-delà de `gpu.heap.dedicated_min_bytes`) n'est
nommable qu'après le point de service qui l'a rendue résidente ; avant, la commande qui la
nomme est sautée et comptée (`gpu.not_resident_yet`, publié par `gpu.status`), jamais un accès
invalide ; une vue de texture sur elle réserve sa case, qui tient la texture neutre jusqu'à ce
point ; une vue de tampon sur elle est refusée (`gpu.not_resident_yet`, rien de pris), et
l'appelant la refait quand `buffer_state` dit `Ready` (ci-dessus ; retouches de l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive),
ligne 18). Les ressources placées dans un tas, dont toutes les ressources transitoires du graphe
de rendu, n'ont aucun délai. Vulkan n'en a pas ; Direct3D 12 n'en a que pour une ressource d'un tas
évincé, jusqu'au point de service qui le rend résident (P151).

**La voie demandée, étudiée : un ensemble de résidence porté par le lot.** Apple permet
d'attacher un ensemble à un command buffer (`useResidencySet(_:)`, macOS 15, iOS 18 ; « chaque
command buffer peut tenir une liste d'au plus 32 ensembles », fiche lue le 2026-11-27 ; Metal 4
de même, *Simplifying GPU resource management with residency sets*, lu) ; Metal rend les
allocations de l'ensemble résidentes « avant que le GPU exécute les passes du command buffer »
(même article). Chaque lot aurait son ensemble, dans ses pièces ; en encodant, il y ajouterait
toute ressource qu'il nomme dont le bit « prête » est bas, et ne validerait l'ensemble, puis ne
l'attacherait, qu'à la soumission et seulement s'il en a ajouté une. Elle **ne tient pas**, pour
deux raisons écrites :
1. **elle ne couvre pas la lecture par indice**, qui est la voie ordinaire des shaders (§3.7) :
   une case de vue est lue par tout lot qui a l'indice, sans que ce lot la nomme. La case ne peut
   donc toujours être écrite qu'après que la ressource est dans l'ensemble de la file, et la vue
   neutre reste lue pendant cette image : le délai visible ne disparaît pas ;
2. **le rendu d'une ressource ajoutée à l'ensemble d'un lot** demanderait de savoir quels lots
   la tiennent : Apple ne dit pas si un ensemble retient ses allocations (fiche lue), donc
   l'ensemble du lot ne doit jamais nommer une ressource rendue ; il faudrait une liste par lot
   des ressources ajoutées, à capacité bornée, et un compte par ressource, pour un gain limité
   aux commandes qui nomment la ressource directement (copie vers elle, cible).

Le délai reste donc, et c'est une **limite dite**, posée au mainteneur par la **question 12 du
§13.4** (ses options : cette voie pour les seules commandes qui nomment, ou un ensemble par file
vidé sous le jeton de soumission, qui lève tout). D'ici sa réponse :
- **l'appelant lit l'état d'une ressource** au lieu de suivre une « image de création » qu'il ne
  connaît pas (une ressource se crée souvent sur une tâche de fond, §5) :
  `GpuDevice::buffer_state(id)` et `texture_state(id)` rendent `Ready` ou `AwaitingResidency` (une
  lecture du mot d'état, par F11 `is_ready`) ; sous Vulkan et le backend de référence, toujours
  `Ready` ; sous Direct3D 12, `AwaitingResidency` pour une ressource évincée, jusqu'au point de
  service qui la rend résidente (P151) ; méthode `DeviceBackend::is_ready` de chaque réalisation ;
- **le point de service est demandé, puis l'image suivante** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 11) :
  - une création de son allocation propre sous Metal **demande le point de service** qui la
    rendra prête, comme une destruction le fait (§3.12 point 4) : `t3dd_gpu` réveille le
    conducteur par son `WakeHandle` (une écriture, sans verrou ni allocation), qui fait un point
    de service même au repos ; quand une image tourne, le point de service qui la suit suffit et
    le réveil n'ajoute rien ;
  - **le point de service qui rend prête au moins une ressource créée depuis le précédent demande
    l'image suivante**, que la ressource ait été nommée ou non, par la demande d'image du système
    que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` écrit à sa précision 13, point 91 : **`ImageRequestHandle::request_all()`**,
    appelée **au plus une fois par point de service** qui a rendu une ressource prête (l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 5). Le module `gpu` reçoit la poignée à son installation, hors image
    (`FrameConductor::image_requests`), et la garde dans son `GpuDevice` ; c'est `gpu-L3` qui
    l'appelle, au point de service, et le lot `frame-demande-image` qui l'écrit se fusionne avant
    lui. Une image qui a sauté une commande, montré la vue neutre, ou attendu l'état `Ready`, est
    suivie d'une image juste, même quand rien d'autre ne change (D16, l'éditeur au repos) : la
    boucle la dessine depuis le dernier état publié, sans pas neuf de la simulation, et au plus une
    par étage de sortie entre deux images, quelles que soient les demandes. **Sans poignée** (le
    module de la boucle ne l'a pas donnée : un outil sans boucle, un essai), rien n'est demandé :
    la ressource est nommable à l'image suivante, quand elle vient ;
  - coût : un réveil par création propre sous Metal, et au plus une demande d'image par point de
    service qui a rendu une ressource prête, rien sinon (sans demande, la boucle ne paie qu'une
    lecture atomique par cycle, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A13.91) ; non mesuré, `bench/scene-immobile-gpu`
    le compte (réveils et images). Essai `readiness_requests_the_next_image` : un éditeur au
    repos, une texture sans vue créée par une tâche de fond, son état lu `AwaitingResidency`,
    puis, sans autre événement, un point de service et une image où elle paraît ;
- un cas du jeu de conformité, `own_allocation_named_in_its_creation_image`, dit « exécutée » ou
  « sautée et comptée » selon le backend.

L'autre voie, un ensemble par fil créateur, est écartée aussi : les méthodes d'un ensemble ne
sont pas sûres entre fils (fiche lue), une file en porte au plus 32 (*Metal Feature Set Tables*,
page 8, lue) alors que le nombre de fils se lit au démarrage (DEC-148), et le retrait au rendu
toucherait l'ensemble d'un autre fil.

Vulkan et Direct3D 12 n'ont pas cette attente : une ressource y est résidente à sa création
(§3.7), sauf l'éviction de Direct3D 12 (P151).

