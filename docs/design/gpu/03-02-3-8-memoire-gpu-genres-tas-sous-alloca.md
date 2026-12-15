# gpu — 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée … 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15)
Index : [gpu.md](../gpu.md)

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
GPU**. Au-delà de `gpu.heap.dedicated_min_bytes`, une ressource a son allocation propre. Les
classes de tas suivent ce que l'appareil permet (Direct3D 12 au palier 1 sépare tampons,
cibles et autres textures ; le palier 2 les mêle). Chaque allocation porte un
`MemoryAccount` déclaré par le module qui la demande (`core.md`) : la mémoire GPU se lit par
module.

**Placement et alias (pour `render-graph.md`, Q-5 de la spec).** Une ressource se **place** à
un décalage d'un tas (Direct3D 12 : ressource placée ; Vulkan : liaison de mémoire à un
décalage ; Metal : tas de placement, dès Apple2, A1, §3.2 P-6). Deux ressources dont les vies ne se
recouvrent pas partagent la même plage ; la coupure `Alias` les sépare (§3.9). Une ressource
placée est gardée par empreinte de sa description et de son décalage : un graphe qui
recompile la même chose ne recrée aucun objet natif. Le choix des recouvrements est au
render graph.

**Anneau d'envoi** (EX-16, RHI-F15). Par image en vol, une région linéaire de
`gpu.upload.bytes_per_image` octets en `Upload` (ou `DeviceVisible`). Un enregistreur y prend
ses octets exacts par la réalisation (`upload_write`, ligne 110 de l'amendement 10), le décalage aligné sur `GpuLimits::upload_align_bytes`, sans verrou ; aucun morceau n'est gardé d'un envoi à l'autre ; il écrit dans sa
tranche, le temps du rappel, sans plus rien partager. La région revient quand le compteur de l'image est atteint.
**Dans la frontière** (amendement 5, ligne 4) : l'anneau est un `UploadRing`, un tampon marqué
« anneau d'envoi » (F6) coupé en régions, une par image en vol ; le pointeur de la mémoire est lu
une fois à la création par `contents()` et gardé dans un `AtomicPtr<u8>` de l'anneau (aucune marque
**neuve**, aucun message par tranche : l'anneau tient son tampon en vie, pour que le pointeur reste
valide même si l'appelant rend la case de la table, sous l'enveloppe des tampons de la frontière et
donc sous la marque P171, dont la liste le nomme depuis l'amendement 7 ; aucun message n'est envoyé à
ce tampon depuis les workers) ; `begin_region(&self, device: &BridgeDevice,
region, after: Option<NativeWait>)` ouvre une région seulement quand la valeur `after` est
atteinte, lue sur le compteur de sa file dans l'appareil, sinon rend `RegionOutcome::NotYet` sans
attendre et sans rien changer (P32 ; ouverte : `RegionOutcome::Opened` ; amendement 6) ;
`upload_slice(&self, region, bytes) -> Result<UploadSlice<'_>, UploadFull>` compte d'abord la tranche vivante dans le mot de sa région (une comparaison-échange qui ne réussit que sur une région ouverte ; amendement 10, lignes 110, 116 et 162), puis la prend par
**une comparaison-échange** sur la position de la région, qui n'avance que si la tranche tient
(`gpu.upload_full` sinon, la position inchangée et le compte redescendu) ; la fin de la tranche redescend le compte : trois écritures atomiques par tranche, sans message, allocation ni verrou ; chaque région tient sa ligne de cache (`CachePadded`, amendement 10, ligne 162) ; elle rend un `UploadSlice` (`bytes(&mut self) ->
&mut [MaybeUninit<u8>]`, `offset(&self) -> u64`, son décalage dans le tampon) d'octets **non
initialisés** (un tampon placé n'est pas remis à zéro, et la fiche de `contents()` ne dit rien du
contenu de départ, lue le 2026-11-28), alignée sur `UPLOAD_SLICE_ALIGNMENT` (amendement 8, ligne
7 : la plus stricte des contraintes d'une **source** de copie, pour qu'une tranche soit la source de
toute copie : `APPLE_BUFFER_COPY_ALIGNMENT`, 4 octets, d'un tampon vers un tampon, et, d'un tampon
vers une texture, un décalage multiple de la taille d'un pixel, ou d'un bloc pour un format
compressé, fiche `copy(from:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:to:…)`,
déjà tenue par la frontière ; leur **plus petit commun multiple** est **calculé** sur la table des
formats que la frontière admet, jamais écrit : 16 octets aujourd'hui, où toutes ces tailles sont des
puissances de deux, sans que la fonction constante le suppose ; retouches de l'amendement 8, ligne 26) ; un seul `unsafe`, P190. Coût : au
plus `UPLOAD_SLICE_ALIGNMENT` − 4 octets de bourrage de plus par tranche (12 aujourd'hui), aucune opération de plus. Vulkan suit la même règle
(décalage multiple de la taille d'un bloc de texels ; règles non relues ici, lot `vulkan-pont-L1`) ;
Direct3D 12 demande un décalage multiple de 512 octets pour la source d'une copie vers une texture,
sauf quand l'appareil dit porter les copies sans cette contrainte (*Uploading texture data through
buffers*, Microsoft, lue le 2026-11-29) : une seule valeur pour toutes les tranches y perdrait
jusqu'à 511 octets par petite tranche, et sa frontière prendra l'alignement par sorte de tranche, à
son lot (`d3d12-pont-L1`). Pourquoi pas un ajout atomique (amendement 6) : un ajout refusé
avance la position quand même, et des refus répétés, de tailles données par l'appelant, la
feraient boucler jusqu'à recouvrir une tranche vivante ; la preuve de P190 serait alors bornée par
le nombre de fils, pas exacte. Coût par tranche : une lecture atomique du pointeur, une
comparaison-échange sur la position (plus, seulement sous concurrence), une comparaison, et le compte de la tranche dans le mot de sa région, puis sa descente (amendement 10, ligne 162) : trois écritures atomiques et trois lectures en tout ; aucun message, aucune
copie ; la forme « lecture, puis ajout » ne revient que si `bench/gpu-enregistrement` (tranches
prises par tous les workers) la montre plus rapide au-delà du bruit, avec sa preuve écrite.
**Règle de sûreté, posée sur la région et non sur le genre de mémoire** (amendement 2, ligne 8 ;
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
croissance pendant une image ; la région s'agrandit au point de service suivant, comptée, hors de la fenêtre de C-2, sous le budget (amendement 10 ligne 232) ; un changement de l'anneau que la réalisation refuse est compté (`upload.switch_refused`) et réessayé au point suivant *(amendement 10 ligne 235, écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)*.

**Tampons à plages** (T-ANI-11). `RangeBuffer` : un tampon `Device` durable, découpé en plages
par le même allocateur ; on y écrit des différences par l'anneau d'envoi. Une plage
inchangée n'envoie rien. Une zone que l'image ne tient pas part en morceaux, sur plusieurs images, après les autres zones marquées ; aucune taille de plage n'est refusée (amendement 10 ligne 165). Une plage coûte 72 octets de mémoire du processeur pour son envoi, en deux zones, celle qui part et la zone neuve, si bien que sa fin part toujours (ligne 178), plus ses deux nœuds et la copie de ses octets (ligne 166). C'est la forme des tampons persistants du skinning et des foules.

**Budget et pression.** Le budget se lit (Metal : taille de travail recommandée et taille
allouée ; Direct3D 12 : `QueryVideoMemoryInfo` et sa notification ; Vulkan :
`VK_EXT_memory_budget` si présent), par la fonction F25 de la frontière, au point de service
(et sur l'avis de Direct3D 12, qui réveille le point de service ; Vulkan et Metal n'ont pas
d'avis : une lecture par point de service, une requête au pilote), et se publie (`gpu.memory.budget_bytes`, republié par le point de service du module à chaque budget neuf lu, second temps de `gpu-L2`, amendement 10 ligne 191). La pression
(`normal`, `warning`, `critical`) se classe par deux seuils réglables ; elle émet
`gpu.memory.pressure_changed` (déclaré et émis quand `modules-garde` est fusionné ; d'ici là, la pression se lit dans `gpu.memory.status` ; amendement 10 ligne 192) ; à `critical`, le point de service rend les blocs de tas vides.
Direct3D 12 : l'éviction ne vise que des tas que leur propriétaire a marqués « évinçables »
(le chargement progressif, P4) ; un `MakeResident` qui échoue refuse l'envoi et le dit (§3.2
P-15). Éviction, retour en résidence et priorité de mémoire (Vulkan, quand l'extension est
lue) passent par la fonction F20, au point de service : un tas n'est évincé qu'une fois atteinte
la dernière valeur qui l'emploie, et rendu résident avant toute soumission qui le nomme (P151).

**Sous Metal, une ressource n'est nommée qu'une fois résidente** (amendement 2, ligne 11 ;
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
  (amendement 8, ligne 8) : entre dans l'ensemble **tout objet publié depuis le point de service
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
  hors image ; amendement 2), si bien
  qu'un shader qui lit cet indice pendant l'image lit la texture neutre, jamais une ressource non
  résidente (une vue de tampon n'attend jamais : point suivant, amendement 8) ; elle est posée sur une pile sans verrou chaînée dans les métadonnées
  des cases elles-mêmes (rien ne s'alloue), que le point de service **prend entière en un seul
  échange** (aucune case ne peut revenir sous un ancien sommet : pas de problème ABA) ; il écrit
  chaque case juste après la validation qui rend sa ressource résidente (la vue retient sa
  ressource, P13 et §3.12 point 5). L'appelant n'a rien à refaire. Essai
  `view_case_waits_for_residency`.
- **la valeur neutre a la sorte de la vue** (amendement 8, ligne 9). Une case de texture vide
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
  tard (retouches de l'amendement 8, ligne 18). **La règle est commune** : une vue de tampon ne se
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

**Ce que voit l'appelant, et pourquoi le délai reste** (amendement 2, ligne 11). Sous Metal, une
ressource **de son allocation propre** (au-delà de `gpu.heap.dedicated_min_bytes`) n'est
nommable qu'après le point de service qui l'a rendue résidente ; avant, la commande qui la
nomme est sautée et comptée (`gpu.not_resident_yet`, publié par `gpu.status`), jamais un accès
invalide ; une vue de texture sur elle réserve sa case, qui tient la texture neutre jusqu'à ce
point ; une vue de tampon sur elle est refusée (`gpu.not_resident_yet`, rien de pris), et
l'appelant la refait quand `buffer_state` dit `Ready` (ci-dessus ; retouches de l'amendement 8,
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
- **le point de service est demandé, puis l'image suivante** (amendement 2, ligne 11) :
  - une création de son allocation propre sous Metal **demande le point de service** qui la
    rendra prête, comme une destruction le fait (§3.12 point 4) : `t3dd_gpu` réveille le
    conducteur par son `WakeHandle` (une écriture, sans verrou ni allocation), qui fait un point
    de service même au repos ; quand une image tourne, le point de service qui la suit suffit et
    le réveil n'ajoute rien ;
  - **le point de service qui rend prête au moins une ressource créée depuis le précédent demande
    l'image suivante**, que la ressource ait été nommée ou non, par la demande d'image du système
    que `frame.md` écrit à son amendement 13, point 91 : **`ImageRequestHandle::request_all()`**,
    appelée **au plus une fois par point de service** qui a rendu une ressource prête (amendement
    3, ligne 5). Le module `gpu` reçoit la poignée à son installation, hors image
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
    lecture atomique par cycle, `frame.md` point 91) ; non mesuré, `bench/scene-immobile-gpu`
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

### 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15)

**Quatre files logiques** (`QueueRole`) : `Main` (graphique, calcul, copie), `Compute`
(calcul asynchrone), `Copy` (transferts), `Background` (calcul de fond à basse priorité,
DEC-173). À l'ouverture, une table (`QueueMap`) dit pour chacune la file native qui la sert,
ou la file logique où elle est **repliée**. Chaque file logique a son **compteur** de 64 bits,
qui ne fait que croître.

- **Une soumission** porte des bandes et des attentes (`TimelinePoint { role, value }`) ; elle
  **reçoit** son signal : c'est la crate-frontière qui tient la valeur suivante de chaque file
  native et la rend à `submit`, jamais l'appelant qui la fournit (Vulkan exige qu'une valeur
  signalée sur un sémaphore à compteur soit plus grande que sa valeur courante et ne s'en
  écarte pas de plus que `maxTimelineSemaphoreValueDifference`, règles VUID-VkSubmitInfo2-semaphore-03882
  et -03883, chapitre des command buffers de la spécification, lu le 2026-11-27). Une attente
  n'est acceptée que vers une valeur **déjà soumise** de sa file, et à moins de la limite de
  l'appareil de la valeur atteinte (VUID-VkSubmitInfo2-semaphore-03884) : deux comparaisons par
  attente. Une file repliée garde son compteur à elle : la
  couche tient la correspondance entre ses valeurs et celles de la file qui la porte ; une
  attente entre deux files repliées sur la même file native disparaît, mais **l'ordre de la file
  ne suffit pas seul** à ordonner deux passes (amendement 5, ligne 1) : **la couche** change
  elle-même l'attente disparue en une coupure au début du lot qui attendait, posée par la frontière
  à l'encodage de sa première passe (Metal 3 : l'attente de la fence de la file ; Metal 4 : une
  barrière de file ; Vulkan : une barrière dont la première portée couvre les commandes plus tôt
  dans l'ordre de soumission, non relue mot à mot ici, lot `vulkan-L1` ; Direct3D 12 : une
  barrière, non relue, lot `d3d12-L1`), aux étages les plus larges ; l'appelant n'en pose aucune
  et ne voit aucune différence. Coût : un message par attente disparue. Essai
  `folded_queue_wait_becomes_a_cut`. Le contrôle des accès
  déclarés compte alors cette coupure comme celle de la frontière de la passe qui attend. **Aucun code appelant ne change** selon que les files sont réelles ou repliées
  (EX-5, Q-9).
- **Par API** : Direct3D 12, une fence à valeur par file native ; Vulkan, un sémaphore à
  compteur par file native ; Metal, un événement partagé par file native (lisible par le
  processeur). L'attente d'une autre file devient l'attente native de sa valeur.
- **Priorité de la file de fond** : Vulkan, priorité globale basse si l'extension est lue ;
  Direct3D 12, la priorité globale « au repos » d'une file créée avec la priorité dynamique,
  si le système l'accepte (M7 ; la spécification dit qu'elle vaut pour tout le groupe
  d'ordonnancement de la file : la file de fond en a un à elle) ; Direct3D 12 n'a **pas** de
  priorité basse à la création (normale, haute, temps réel seulement, M7) : sans la priorité
  dynamique, la file de fond y tourne à la même priorité que la file principale, et les
  **tranches bornées** (`offload.background.slice_us`) s'y appliquent comme sous Metal ;
  Metal : aucune priorité de file trouvée (§3.5) : la file de fond y est **repliée en tranches
  bornées** soumises après l'image, jamais avant (DEC-173). La règle est la même partout :
  priorité basse lue et acceptée, sinon tranches.
- **L'asynchrone n'est jamais présumé** (B-GPU-3) : `gpu.queue.compute` vaut `auto`, dont la
  règle est « réelle si l'appareil a une file de calcul distincte et que la table de
  politique mesurée de `render-graph.md` a au moins une paire gagnante ; repliée sinon » ;
  sur Metal, repliée tant que B-GPU-3 n'a pas montré de gain (§3.2 P-7).

**Les coupures de synchronisation** (`SyncCut`), émises par le render graph, groupées par
frontière de passe, une seule écriture par lot de coupures :

| Coupure | Sens | Direct3D 12 | Vulkan | Metal 4 | Metal 3 |
|---------|------|-------------|--------|---------|---------|
| `Stages { before, after, before_access, after_access }` | les écritures des étages `before` sont visibles des étages `after` | barrière globale renforcée | barrière mémoire de `synchronization2` | barrière de file consommatrice entre passes ; **dans une passe : barrière de file, puis barrière d'encodeur** (amendement 5, ligne 1) | fence de la file, mise à jour par chaque passe en se fermant, attendue par la passe qui suit la coupure (une coupure au milieu d'une passe de rendu ou de copie la ferme) ; **dans un encodeur de calcul : l'attente de cette fence posée à la coupure, puis la barrière mémoire** (amendement 5, ligne 1) |
| `Layout { texture, range, from, to }` | changement de disposition d'une image | barrière de texture renforcée | barrière d'image | ignorée (Metal n'a pas de disposition) | ignorée |
| `Alias { before, after }` | une plage passe d'une ressource placée à une autre | barrière d'alias | barrière d'image ou de mémoire à disposition indéfinie | barrière de file (ressources non suivies) | fence |
| `Handoff { resource, from, to }` | une ressource change de file | disposition commune, attente du compteur | transfert de propriété de famille (mode exclusif) ou rien (mode concurrent) | rien de plus que l'attente du compteur | idem |
| `Discard { texture }` | le contenu n'importe plus | rejet du contenu | disposition indéfinie | action de chargement « ne rien garder » | idem |

Nos étages et nos accès sont **les nôtres** (`StageMask`, `AccessMask`, `Layout`), du modèle
le plus fin des trois API ; chaque réalisation n'en garde que ce que son API connaît (Metal
ignore les dispositions et regroupe les lectures : Q-3). Contre la limite d'Apple sur les
barrières dont l'« après » est l'étage fragment (§3.2 P-8), Metal 3 passe par une fence entre
passes de rendu. Une fence attendue est toujours une fence mise à jour plus tôt dans l'ordre de
soumission, et la paire d'un transfert de propriété de Vulkan (libération, acquisition) est
émise des deux côtés à partir d'une même coupure : la frontière écrit les deux (P139, P140).

**Les coupures sous Metal, règles lues** (amendement 2, ligne 7 ; pages d'Apple lues le
2026-11-27 : *Resource synchronization*, *Synchronizing passes with a fence*, *Synchronizing
passes with consumer barriers*, fiches `MTLFence` et
`MTL4CommandEncoder.barrier(afterQueueStages:beforeStages:visibilityOptions:)`) :
- **Metal 4** : une coupure `Stages` entre passes devient **une** barrière de file consommatrice
  posée dans la passe qui consomme, avec les étages attendus et les étages qui attendent dans le
  même appel : Apple dit qu'une barrière « ordonne le travail, pas les autres barrières », et que
  deux barrières ne se composent pas par un étage commun sans travail entre elles ; la frontière
  n'enchaîne donc jamais deux barrières pour en faire une. Les étages peuvent nommer des étages
  sans rapport avec l'encodeur courant (fiche lue). **Dans une passe** (une coupure entre deux
  commandes d'une même passe ; amendement 5, ligne 1, après son contrôle) : **deux messages, la
  passe restant ouverte**. D'abord la barrière de file, `barrierAfterQueueStages:beforeStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the current command
  encoder that corresponds to the `beforeStages` stages doesn't proceed until Metal completes all
  work prior to the current command encoder corresponding to the `afterQueueStages` stages » ; elle
  attend donc les passes d'avant (un effacement fait dans une passe de rendu d'avant, sans coupure
  entre elles). Puis la barrière d'encodeur, `barrierAfterEncoderStages:beforeEncoderStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the *current command
  encoder*, corresponding to `beforeEncoderStages`, doesn't begin until all prior commands in this
  command encoder, corresponding to `afterEncoderStages`, completes » ; elle attend les commandes de
  la même passe. La barrière d'encodeur seule ne suffit pas : elle n'attend rien des passes d'avant.
  (Documentation des deux méthodes dans `objc2-metal` 0.3.2, `MTL4CommandEncoder.rs`, reprise des
  en-têtes d'Apple, lue le 2026-11-28.) La page *Synchronizing passes with consumer barriers* (lue le
  2026-11-28) pose dans son exemple la barrière de file « just before the dispatch command stage in
  the second pass », et dit qu'elle « temporarily blocks the GPU from running the specific stage types
  you pass to the `beforeStages` parameter in the current pass, and all subsequent passes in the same
  queue » : posée au milieu d'une passe, elle retient les étages nommés **de toute la passe**. La même
  documentation dit que « Metal can reorder the exact point where it applies the barrier » : **seul
  le sens de ce déplacement n'est pas écrit** ; d'après la page des barrières consommatrices, il est
  plus tôt (toute la passe), ce qui reste juste et ne coûte que du recouvrement : non vérifié sur ce
  seul point. Voie prudente si cette lecture tombe : fermer la passe, puis la barrière de file au
  début de la suivante (la voie que le code suit aujourd'hui). Coût : deux messages par coupure dans
  une passe, contre une fin, une création d'encodeur et une barrière pour la voie prudente ; non
  mesuré, `bench/gpu-enregistrement` ;
- **Metal 3** (amendement 5, ligne 1, qui remplace la règle d'une fence par lot) : **une fence par
  file native**, possédée par l'appareil, que **chaque passe met à jour en se fermant**, à l'étage
  le plus large de la passe (P139) ; une coupure fait attendre cette fence à la passe qui la suit,
  qu'elle soit dans le même lot ou au début du lot suivant de la file. Apple, mot à mot : « The
  GPU pauses before running the commands you encode in the consuming pass after the wait command
  until the GPU runs all update commands you encode for the same fence in the other **relevant**,
  producing passes » ; « A fence resolves access conflicts between commands in different passes
  that you submit to the same command queue, including the passes you commit in other command
  buffers » ; « the GPU can run multiple commands at the same time, including those from: Multiple
  passes » (*Synchronizing passes with a fence*, lue le 2026-11-28). **Lu, interprété** : une
  attente attend les mises à jour de la fence encodées dans les passes d'avant de la file, chaque
  passe étant « pertinente » parce qu'elle la met à jour ; la page ne décrit que le réemploi d'une
  fence « après une attente », rien d'une fence mise à jour N fois avant une attente : **non
  vérifié**. **Voie prudente si cette lecture tombe** : chaque passe attend aussi, à son ouverture,
  la fence qu'elle met à jour à sa fermeture ; les passes d'une file forment alors une chaîne, au
  prix du recouvrement des passes sur la carte (un message de plus par passe, et le parallélisme
  entre passes perdu). Sans coupure, deux passes, même d'un même command buffer, ne sont ordonnées
  par rien. Une passe qui produit est encodée, ou son command buffer validé, **avant** celle qui
  consomme (fiche `MTLFence` : « commit the command buffers with the producing passes before those
  with the consuming passes »), ce que l'ordre de `SubmitTask` donne ; une fence reprise dans une
  même passe s'attend d'abord, puis se met à jour. **Une coupure au milieu d'une passe de rendu ou
  de copie la ferme** : la passe fermée met à jour la fence, la suivante l'attend (un encodeur de
  copie de Metal 3 n'a pas de barrière dans la passe). **Dans un encodeur de calcul**, la frontière
  pose l'attente de la fence **à la coupure**, puis la barrière mémoire : « the commands you encode in
  the consuming pass after the wait command » attendent (même page), et les commandes d'avant la
  coupure gardent leur recouvrement ; lot `metal-pont-L2`, essai
  `compute_cut_orders_every_pass_before_it`. **Deux encodeurs de deux fils** mettent à jour
  la même fence de file en même temps (encodage parallèle, §3.10) : la fence est déclarée
  `Sendable` par Apple, la règle d'un encodage concurrent qui la nomme n'est pas écrite : non
  vérifié ; voie prudente : une fence par worker et par file, attendue toutes par une coupure (un
  message par worker de plus par coupure), prise si l'essai ou le vérificateur de Metal la
  contredit, lot `metal-pont-L1`. Coût : sur le processeur, un message par passe (la mise à jour)
  et un par coupure (l'attente) ; sur la carte, une attente attend toutes les passes d'avant de la
  file, aux étages nommés, ni plus ni moins qu'une barrière de file de Metal 4 ; aucune fence par
  lot. Essais `cut_orders_every_pass_before_it` et `cut_at_batch_start_orders_the_previous_batch`,
  sur les deux chemins ; un essai qui réussit ne prouve pas l'absence d'une course : le
  vérificateur de Metal (validation de l'API) les rejoue au lot ;
- **quelle commande prend une coupure en attente** (amendement 8, ligne 10 ; une coupure posée
  entre deux passes attend la passe qui consomme). « La passe qui consomme » est **la première
  commande dont la sorte (copie, calcul, rendu) a ses étages dans `after`** ; une commande d'une
  autre sorte passe sans la prendre, et la coupure reste en attente. Sous Metal 4, cette passe
  porte la barrière de file, qui nomme **tous** les étages de `after` : elle retient aussi les
  passes suivantes de la file à ces étages (page des barrières consommatrices, ci-dessus), et la
  coupure est alors servie. Sous Metal 3, une attente de fence ne retient que sa passe : la coupure
  garde la liste des sortes de `after` encore à servir (trois bits), chaque passe d'une sorte de la
  liste attend la fence à son ouverture et retire sa sorte, et la coupure est servie quand la liste
  est vide ; une coupure neuve s'ajoute à la liste en cours (une attente de la fence attend toutes
  les mises à jour d'avant, celles de la coupure d'avant comprises). Coût : sous Metal 4, rien de
  plus (une comparaison de bits par commande, sur un mot déjà lu) ; sous Metal 3, un message
  d'attente par sorte de `after` servie, au plus trois par coupure, contre un aujourd'hui, et
  seulement quand des passes de plusieurs sortes suivent la coupure. Une coupure dont aucune
  commande ne vient avant la fin du lot n'est pas écrite : la voie écrite est la coupure de tête du
  lot suivant, que la couche du dessus pose (amendement 5, ligne 18 (a)). **Le contrat, le même sur
  les deux chemins, est le plus étroit** (retouches de l'amendement 8, ligne 27) : une coupure
  ordonne, après tout ce qui la précède, **la première commande de chaque sorte de `after`** qui la
  suit dans le lot ; que la barrière de Metal 4 retienne aussi les passes suivantes est un effet de
  ce chemin, sur lequel la couche du dessus ne compte pas, et le contrôle des accès déclarés
  (§3.9, lot `metal-pont-L2`) juge selon ce contrat sur les deux chemins. Coût : aucun. Que Metal 4 admette une barrière de file qui nomme des étages d'une autre
  sorte que celle de son encodeur n'est pas relu contre sa validation (§13.3). Vulkan et Direct3D 12
  n'ont pas ce cas : leur barrière s'écrit à sa place dans la liste et vaut pour tout ce qui suit.
  Essais `pending_cut_waits_for_a_command_of_its_stages` (Metal 4 et Metal 3) ;
- **la coupure de tête qui remplace l'attente de sa propre file** (amendement 5, ligne 18 (a),
  précisé par l'amendement 8, ligne 10) : le lot « a commencé par une coupure » seulement si la
  coupure de tête a été **prise par sa première commande**, donc écrite avant elle ; un lot vide,
  ou dont la première commande n'est pas d'une sorte de `after`, ou dont le seul encodeur a été
  refusé, ne l'a pas : son attente vers sa propre file est gardée et comptée. Coût : aucun (un
  booléen posé à la prise). Essai `empty_batch_with_a_head_cut_keeps_its_wait` ;
- sous Metal 4, une fence ne vaut que dans une file ; entre files, l'événement de la file (§3.11).

Les ressources sont créées sans suivi (§3.2 P-8) : sans ces coupures, deux commandes d'un même
lot qui touchent la même ressource ne sont ordonnées par rien. **Lot** : l'écriture native des
coupures (F16j, P139) va à la **seconde partie de `metal-pont-L1`** ; le premier aperçu en a
besoin (effacer puis copier la même texture dans un lot). **Non vérifié** : l'étage auquel compte
l'écriture des attaches d'une passe de rendu pour une barrière ou une fence qui suit n'est écrit
dans aucune page lue (P139, §13.3) ; la frontière prend d'ici là l'étage le plus large de la
passe. L'essai `clear_then_copy_is_ordered_by_its_cut` le rejoue sur les deux chemins, mais un
essai qui réussit ne prouve pas l'absence d'une course : il ne remplace pas la règle.
**La coupure due (amendement 29 ligne 1, reporté ici par l'amendement 32).** Une coupure qu'aucune
commande d'une sorte de son `after` ne suit dans son lot est **due** à sa file native : la couche plie
la dette de chaque file native, bande par bande, d'un bloc à l'autre, d'une image à l'autre et vers le
chemin de fond, la publie quand une liste prend sa place dans sa file (soumise ou déposée), et marque
la tête du lot suivant de la file qui la doit, vers les seules sortes dues ; une coupure de trop n'est
jamais fausse, une coupure perdue l'est (`HeadCuts` et `PassKinds` au §4). Une commande qui ne touche
rien ne sert aucune sorte (amendement 29 ligne 1 (a)).

**Pas d'état déduit par ressource en production** (T-GPU-9, EX-12 du graphe) : la couche ne
déduit aucune coupure ; elle exécute celles qu'elle reçoit. Elle ne garde que deux choses, pour
les vérifier : la disposition des images qui en changent, et le dernier accès déclaré de chaque
ressource (contrôle des accès déclarés, ci-dessous, DEC-241). **Aucune ressource n'est
suivie par le pilote** : toutes viennent de tas (non suivies sous Metal 3, et Metal 4 ne suit
jamais, §3.2 P-8). L'ordre d'un encodeur à l'autre sur Metal est donc donné par **nos**
coupures (EX-15) ; leur coût et celui du suivi du pilote se comparent par B-GPU-2.

**Une seule exception, pour la sûreté : la chaîne des dispositions d'image, vérifiée dans la
frontière.** Sous Vulkan et Direct3D 12, utiliser une image dans une disposition autre que
celle qu'elle a est un appel invalide de l'API, quelle que soit la façon dont une fonction sûre
y arrive. La frontière garde donc, **par image qui change de disposition** (cibles,
profondeurs, images de stockage, images de la chaîne d'échange ; pas les tampons, ni les
textures qui ne changent jamais), la disposition courante de chaque sous-ressource qu'une
coupure `Layout` nomme. La chaîne elle-même ne suit pas les accès : ni étage, ni dernier
écrivain, ni barrière déduite ; les accès sont l'affaire du contrôle des accès déclarés,
ci-dessous, qui vérifie sans rien déduire. **Où et quand** : la frontière note les coupures `Layout` de chaque lot dans sa case à l'encodage ; à `submit`,
appelé sous le jeton de soumission de la file, dans son ordre, elle vérifie que chaque `from` est
la disposition courante, puis la remplace par `to`, et refuse sinon la liste entière, ce qu'elle
a écrit pour elle rétabli (amendement 10 ligne 222 (3)) (`gpu.layout_mismatch`, avec la
passe et l'image). Une image employée sur une autre file **sans** coupure `Handoff` n'est pas un
appel invalide : la spécification de Vulkan dit qu'une ressource en partage exclusif « peut être
prise par une autre famille de files sans transfert de propriété », et que son contenu devient
alors « poison » (chapitre des ressources, « Resource Sharing Mode », et chapitre de la
synchronisation, « Queue Family Ownership Transfer », lus le 2026-11-27) ; « poison » désigne
des valeurs sans motif défini, produites par des opérations « qui n'entraînent pas
immédiatement un comportement indéfini » (chapitre « Fundamentals »). C'est une valeur fausse
dans la mémoire de la carte, de la classe « ce que fait la carte » du §10, pas une faute de
sûreté : ce cas n'est donc **pas refusé** en production, et le vérificateur strict le signale en
développement. **Coût** : par coupure `Layout` ou `Handoff`, une lecture d'entrée, une comparaison et
une écriture par sous-ressource nommée, en série dans `SubmitTask` ; rien par commande.
**Sous Vulkan avec la disposition unifiée** (`VK_KHR_unified_image_layouts` : la disposition
générale vaut partout sans perte, hors présentation, proposition de Khronos lue par son
résumé, https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_unified_image_layouts.html),
toutes les images restent en disposition générale, sauf l'image présentée : la chaîne se
réduit aux images de la chaîne d'échange. Metal n'a pas de dispositions : rien à vérifier.
Essai `wrong_layout_is_refused_in_production`.

**Le vérificateur strict** (`gpu.validate.tracking`, allumé par défaut dans un hôte de
développement, éteint dans un jeu livré). Il tient, par sous-ressource, la disposition, le
dernier écrivain (étage, accès, file) et les lecteurs ; il rejoue chaque soumission dans
l'ordre des files, en respectant les attentes de compteur, et juge chaque accès **déclaré**
par la passe (le render graph écrit dans l'en-tête de chaque bande la liste des ressources
de la passe et leurs accès) contre les coupures reçues : une disposition fausse, une coupure
manquante, une ressource lue avant d'être produite, une alias encore vivante, une ressource
retirée encore nommée. Il tourne **sur toutes les réalisations**, Metal et le backend de
référence compris : un oubli invisible sur Metal (qui n'a pas de disposition) est refusé sur
Metal. Il juge les bandes **après** l'enregistrement parallèle, à la soumission : la détection
ne s'éteint jamais parce que l'enregistrement est parallèle (contre RDG-F13). **Ce qu'il ne
voit pas** : un shader qui lit par indice une ressource que la passe n'a pas déclarée ; cela,
seule la validation des shaders par le GPU le voit (étage 2 du diagnostic, §3.21).

**Le contrôle des accès déclarés, gardé en production** (DEC-241, question 8 (b)). Une coupure
`Stages` oubliée ou fausse entre deux accès **déclarés** de la même ressource ne mène plus l'API
hors de ses règles, dans le jeu livré compris : la soumission est refusée. **Ce n'est pas de la
logique du moteur** (`07-conventions-rust.md`) : comme la chaîne des dispositions, il ne déduit
aucune barrière et ne connaît pas le graphe ; il vérifie, sur ce qu'on lui donne, qu'un appel
natif respecte une règle de l'API.

- **Ce qu'il reçoit** *(amendement 62, G-R2)* : sous Metal, l'entrée passe par `submit_declared` (F18), dont `submit` est la forme sans rien de déclaré, une seule écriture de la soumission ; la table est réservée par `reserve_access_check` après l'ouverture, avant toute création (F2). `submit` (F18) prend, pour chaque passe de chaque lot, la liste de ses
  **accès déclarés** (rang de la ressource, étages, accès, lecture ou écriture), les coupures
  posées à la frontière de cette passe et les attentes de l'envoi. `t3dd_gpu` remplit cette
  liste à partir de l'en-tête des bandes (`gpu-L5`, amendement 10 ligne 222 (9)).
- **Ce qu'il garde, par ressource : un enregistrement d'accès.**
  - **Le dernier écrivain** : sa file logique, la valeur soumise de son lot, ses étages et ses
    accès. *(amendement 65, ligne 3)* : sous Metal, les étages et accès de ses écritures, et, à
    part, les étages que sa propre passe lit, gardés dans la moitié haute du mot des étages de la
    ligne de sa file ; les 96 octets ne changent pas.
  - **Les lectrices depuis lui, file par file** : pour chaque file logique, les étages lus et la
    valeur soumise de la dernière lecture, plus un masque des files qui ont lu.
  - **La taille** : 32 octets pour l'écrivain, et 16 octets par file logique. Il y a quatre files
    logiques par construction (`QueueRole`, §3.9), donc 96 octets par enregistrement. Ce sont des
    nombres de forme (table des constantes, §9), pas des réglages.
  - **Où il vit** : dans une table de la crate-frontière réservée à l'ouverture, jamais
    agrandie. Sa capacité suit le réglage `gpu.validate.access_memory_permille` : le budget
    mémoire lu × ce millième ÷ la taille d'un enregistrement, sans dépasser le nombre de
    ressources que l'appareil peut tenir (`gpu.objects.*`). *(amendement 65, lignes 5 et 13)* :
    sous Metal, « la taille d'un enregistrement » est tout ce qu'il tient (lui, sa copie sauvée,
    les quatre mots de l'usage d'une passe, l'index de sa copie et son lien dans le stock :
    232 octets) ; la correspondance des files logiques et natives est donnée à la réservation.
  - **Ce qui reçoit un enregistrement** : seuls les tampons et les textures en ont un, pris à
    leur création. Une table pleine refuse la création par son nom (`gpu.access_records_full`,
    avec la capacité et le réglage qui la fixe). L'enregistrement est rendu avec la ressource,
    après le compteur (§3.12).
  - **Remise à zéro** : il repart à « aucun accès » à chaque acquisition d'une image de la
    chaîne d'échange, puisque l'attente du sémaphore d'acquisition fait alors l'ordre.
    *(amendement 65, ligne 3)* : sans objet sous Metal, les textures de couche n'ayant pas
    d'enregistrement.
  - **Granularité** : il est tenu par ressource entière, pas par sous-ressource. C'est
    conservateur : il peut demander une coupure qu'un suivi par mip jugerait inutile, jamais
    l'inverse.
- **La règle exacte, par accès déclaré A de la passe p, sur la file q.**
  - **Lecture après écriture.**
    - Écrivain sur la même file q : la coupure à la frontière de p doit couvrir ses étages
      (écrivain ⊆ `before`, A ⊆ `after`) et ses accès (écriture ⊆ `before_access`,
      A ⊆ `after_access`).
    - Écrivain sur une autre file : l'envoi doit attendre cette file à une valeur au moins égale
      à celle de l'écrivain.
  - **Écriture après des lectures.** Pour chaque file r du masque des lectrices :
    - si r = q, la coupure doit couvrir les étages lus (étages lus ⊆ `before`, A ⊆ `after` :
      l'ordre suffit, sans masque d'accès) ;
    - sinon, l'envoi doit attendre r à une valeur au moins égale à sa dernière lecture.
  - **Écriture après écriture, sans lectrice depuis.** C'est la règle de la lecture après
    écriture, masques d'accès compris.
  - *(amendement 65, ligne 5)* **Les lectures de la passe de l'écrivain** : une écriture est
    aussi ordonnée après elles (rien ne les ordonne avant ses écritures) ; une lecture, après
    l'écrivain seul. Dans une passe, chaque accès est jugé une fois, dans son ordre, contre
    l'enregistrement d'avant la passe ; chaque enregistrement est écrit une fois, la passe jugée ;
    le refus nomme le premier accès refusé.
  - **Deux lectures** : rien n'est exigé, d'une même file ou de deux.
  - **Puis on écrit l'enregistrement.**
    - Après une lecture : la ligne de la file q prend les étages ajoutés et la valeur du lot, et
      le masque prend q.
    - Après une écriture : l'écrivain devient A, et les lectrices sont vidées.
- **Quelle coupure compte : celle de la passe qui accède.** Le design exige que la coupure soit
  posée **à la frontière de la passe qui lit ou écrit**, du côté de celle qui attend, et le
  §13.6 le demande à `render-graph.md`. C'est aussi la place qui laisse le plus de travail se
  recouvrir. Le contrôle ne compare donc qu'aux coupures de la frontière de p : rien à retenir
  entre deux passes, et rien de plus par image. **Écartée, par écrit** : se souvenir de toutes
  les coupures vues depuis le dernier accès de chaque ressource. Il faudrait, à chaque coupure,
  mettre à jour tous les enregistrements qu'elle couvre, ou garder un journal des coupures par
  file et le relire à chaque accès : un coût par coupure et par ressource vivante, pour rien de
  plus.
- **Les ressources qui partagent une même mémoire (les alias) ne sont pas tenues en
  production.** Deux ressources placées sur la même plage d'un tas ont chacune leur
  enregistrement. Une écriture de l'une après un accès de l'autre, **sans coupure `Alias`**,
  n'est pas vue (P168). Une coupure `Alias` donnée, elle, est vérifiée (P60), et le vérificateur
  strict voit l'oubli en développement. La fermer demanderait de chercher, à chaque accès d'une
  ressource placée, les autres ressources de sa plage. **Le coût de cette recherche se mesure,
  puis se décide** (le mainteneur, DEC-253 ; retouches de l'amendement 7) : le lot qui écrit le
  contrôle (`metal-pont-L2`, et ses pendants `vulkan-pont-L2`, `d3d12-pont-L2`) écrit aussi la
  recherche, derrière le réglage `gpu.validate.aliases` (§9, défaut `false` d'ici la décision),
  et la mesure par `bench/gpu-alias-controle` (§12), dans le jeu livré, avec contre sans. Si
  l'écart par image est dans le bruit de mesure (la règle des bancs du dépôt), un amendement
  ferme la limite : P168 passe à `contrôle`, le défaut à `true`. Sinon la limite reste, dite telle
  quelle avec les quatre autres de la classe « ce que fait la carte », et le chiffre est publié
  au rapport.
- **Ce que l'encodage vérifie en plus.** Chaque ressource que nomme directement une commande
  (cible, tampon de sommets, d'indices ou d'arguments, source ou destination d'une copie) doit
  être déclarée par sa passe, avec un accès compatible. C'est un test de bit dans l'ensemble des
  ressources déclarées de la passe, posé à son ouverture. Sinon la commande est sautée et dite
  (`gpu.access_undeclared`). *(amendement 65, ligne 13 (e))* : sous Metal,
  `NativeBatch::declare_pass` arme la déclaration de la passe suivante ; deux bits par rang de la
  table des objets natifs, dans deux ensembles faits avec les pièces de chaque lot et effacés par
  la liste des mots posés ; l'usage de la ressource est vérifié avant ; la frontière refuse la
  commande, la réalisation la saute et la dit.
- **Son refus** : `gpu.cut_missing { pass, resource, last, declared }`. Le lot est refusé avant
  tout appel natif, comme pour `gpu.layout_mismatch`.
- **Ce qu'il ne voit pas**, limite connue du mainteneur à la validation :
  - un accès **non déclaré** (un shader qui lit ou écrit par indice une ressource que la passe
    n'a pas déclarée), qui reste dans la classe « ce que fait la carte » (§10), avec P16, P47,
    P50 et P144 ;
  - l'alias sans coupure, ci-dessus (P168).

  Le vérificateur strict et la validation des shaders les cherchent en développement.
- **Rien n'est alloué, aucun verrou** : `SubmitTask` est le seul écrivain de la table (nœud
  exclusif ; hors d'une image, le jeton de soumission, §3.11). Le contrôle tourne dans le même
  passage que la chaîne des dispositions sous Vulkan et Direct3D 12 ; sous Metal, qui n'a pas de
  dispositions, il tourne seul.
- **Coût par image.**
  - Par accès déclaré et par passe : une lecture d'enregistrement, au plus quatre comparaisons de
    masques, au plus une comparaison de valeur par file lectrice, et une écriture.
  - Par ressource nommée par une commande : un test de bit.
  - C'est un compte d'opérations, **non mesuré** : de l'ordre de quelques milliers d'opérations
    pour cinquante passes de dix ressources. `bench/gpu-soumission` le chiffre, contrôle allumé
    et éteint.
  - Mémoire : 96 octets par ressource, dans la borne du réglage. *(amendement 65, lignes 5 et
    13)* : sous Metal, 232 octets en tout par enregistrement, dans la borne du réglage ; et, pour le
    test de bit, 2 × ⌈rangs ÷ 32⌉ × 12 octets par jeu de pièces de lot, faits hors de l'image.
- **Est-ce un réglage ?** Oui, `gpu.validate.declared_accesses` (§9), parce que rien n'est en dur
  (règle n°4). Mais son défaut est `true` partout, et l'éteindre n'est **pas un défaut** : c'est
  une exception à la règle « aucune fonction sûre ne mène à un comportement indéfini », que le
  projet choisit en connaissance de cause.
  - Seul l'auteur peut l'écrire, jamais le joueur.
  - Éteint, il est dit au démarrage (`gpu.validate.declared_accesses_off`) et par `gpu.status`.
    La barrière manquante redevient alors la limite d'avant DEC-241, et la table des
    enregistrements n'est pas réservée.
- **Les lots.**
  - **`metal-pont-L1` n'en écrit rien** : ni table, ni entrée de `submit`, ni essai. Son `submit`
    ne prend que les lots et les attentes.
  - *(amendement 62, G-R2)* sous Metal, c'est **`metal-pont-dessin`** qui écrit le contrôle entier ; la recherche des alias reste à `metal-pont-L2`.
  - **`metal-pont-L2`** (et `vulkan-pont-L2`, `d3d12-pont-L2`) écrit le contrôle entier dans la
    frontière : la table des enregistrements, l'entrée des accès déclarés ajoutée à `submit`, la
    règle, les refus, et les essais `missing_cut_is_refused_in_production`,
    `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`,
    `declared_access_check_allocates_nothing` et `access_records_full_is_named`. Ces essais
    tournent sur des listes d'accès écrites à la main, sans bande.
  - **`gpu-L3`** pose la forme : les ressources déclarées et leurs accès dans `PassHeader` et dans
    l'en-tête des bandes, vides dans ce lot ; **`gpu-L5`** remplit l'entrée depuis cet en-tête, et
    porte le test de bit de l'encodage (`undeclared_direct_access_is_skipped`), sur la référence
    d'abord (amendement 10 ligne 222 (9)).
  - **`gpu-L5`** : le vérificateur ne juge plus que ce que ce contrôle ne voit pas.

**Ce qui vient du moteur étudié, et ce qui est ajouté.** La forme du vérificateur (rejeu des
opérations dans l'ordre des files, état par sous-ressource, erreurs dédoublonnées par
empreinte) est celle de la couche de validation du moteur étudié (`rhi.md` §6, « Couche de
validation ») : la technique est connue et juste, elle est reprise en le disant. Ce design y
ajoute ce que cette couche n'a pas : elle tourne **sur chaque réalisation, Metal compris**, et
non en décorateur d'un backend ; elle juge le **modèle le plus exigeant** (dispositions
comprises) même là où l'API n'en a pas ; elle lit les accès **déclarés par l'en-tête de la
bande**, ce qui la garde allumée avec l'enregistrement parallèle ; elle ne rejoue rien par
appel de contexte, mais une fois par soumission, sur des bandes déjà écrites.

