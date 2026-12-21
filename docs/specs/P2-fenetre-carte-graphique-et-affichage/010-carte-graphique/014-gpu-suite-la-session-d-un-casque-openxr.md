# gpu — 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15) (partie 4/4)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**La session d'un casque (OpenXR ; amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), DEC-251).** Le module `xr` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`
(crate `t3dd_xr`, éteint par défaut, DEC-182) tient le chargeur et l'instance d'OpenXR par
`t3dd_openxr_bridge` ; tout ce qui nomme un objet natif de la carte vit ici.

1. **Où vit le code, et ce qu'il coûte non choisi.** Une option Cargo `xr` de
   `t3dd_vulkan_bridge` et de `t3dd_d3d12_bridge` (la fonction F33 et ses types, la dépendance
   `openxr` 0.22.0 sans ses options par défaut), et la même option de `t3dd_gpu_vulkan` et de
   `t3dd_gpu_d3d12`, qui l'active chez leur frontière. Seule `t3dd_xr` active ces options ; le
   module `xr` non choisi, ni `openxr` ni la liaison ne sont compilés (DEC-101). **`t3dd_gpu` ne
   nomme aucun type d'OpenXR** : la proposition d'une méthode `GpuDevice::create_xr_session` qui
   prendrait une `openxr::Instance` est écartée, parce qu'elle ferait de `openxr` une dépendance
   de tout jeu qui prend le module `gpu`, et mettrait le code de la liaison dans la table
   virtuelle de chaque réalisation, donc dans le binaire de tout jeu Vulkan ou Direct3D 12. La
   voie retenue n'est **pas** celle des graphes de travail (§3.3), qui donnent un objet de trait
   à la réalisation à l'installation de leur module : ici, aucune table virtuelle ne porte la
   liaison ; c'est une **fonction libre de la réalisation**, que `t3dd_xr` appelle avec l'appareil
   ouvert, `t3dd_gpu_vulkan::create_xr_session(device: &GpuDevice, instance: &openxr::Instance,
   system: openxr::SystemId, desc: &XrSessionDesc) -> Result<XrSessionParts, GpuError>` (et la
   même dans `t3dd_gpu_d3d12`). **L'accès à la réalisation** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) :
   `t3dd_gpu` offre `GpuDevice::realization(&self) -> &dyn core::any::Any` et
   `GpuSystem::realization(&self) -> &dyn core::any::Any` (§4), qui rendent `as_any` de leur
   backend et **rien d'autre** : jamais le trait `DeviceBackend` ni `GpuBackend`. Le type concret
   de l'appareil d'une réalisation est privé à sa crate (`pub(crate)`) : seule elle peut le
   nommer, donc le retrouver par `downcast_ref` ; aucune autre crate n'atteint la réalisation
   sans passer par les contrôles de `GpuDevice`. Rust sûr, sans générique public. Coût pour un
   jeu qui ne prend pas le casque : une case de plus dans la table virtuelle de chaque backend,
   et deux fonctions de quelques instructions jamais appelées, que l'éditeur de liens retire s'il
   ne les voit pas appelées (`realization`) ; rien au démarrage, rien par image. Un appareil
   d'une autre réalisation est refusé par `gpu.path_blocked { capability: "xr_session" }`. Sous
   Metal, OpenXR n'existe pas : `t3dd_metal_bridge` ne prend pas `openxr` ; le casque d'Apple
   passe par les services de composition (point 7). C'est l'exception, dite aussi à la règle de
   l'annexe du §10 qui écrit chaque fonction dans les trois crates-frontière : DEC-251 ne fait
   entrer OpenXR que dans deux, et les services de composition n'existent que sous Metal.
2. **L'appareil s'ouvre sous les contraintes du runtime.** `t3dd_xr` lit les exigences par
   `t3dd_openxr_bridge` (appels sûrs de la crate : versions de l'API, extensions d'instance et
   d'appareil sous `XR_KHR_vulkan_enable`, adaptateur imposé et niveau minimal sous Direct3D 12)
   et les passe à `t3dd_gpu` comme de simples valeurs, `DeviceOptions::runtime`
   (`RuntimeConstraints` : noms d'extensions, bornes de version, adaptateur imposé), sans type
   d'OpenXR. Sous Vulkan, l'appareil physique que le runtime impose ne se lit qu'avec une instance
   Vulkan vivante : la réalisation le demande par `t3dd_gpu_vulkan::xr_adapter(system: &GpuSystem,
   instance: &openxr::Instance, system_id: openxr::SystemId) -> Result<AdapterId, GpuError>`
   (F33, sur l'instance de F1 ; appel non sûr, P199). Les extensions d'instance entrent à la
   création de l'instance : si celle du module `gpu` ne les a pas, le module **se rouvre une
   fois** avec elles, par le chemin de la réouverture (§3.21), quand le module `xr` s'allume ; la
   coupure de l'image que cela coûte est celle d'une réouverture, mesurée par
   `device_lost_reopens_modules`. `XR_KHR_vulkan_enable` est préférée quand l'instance d'OpenXR
   l'a : la frontière crée alors elle-même son instance et son appareil (F1, F2) avec les noms
   reçus, sans appel non sûr de plus ; sous `XR_KHR_vulkan_enable2` seule, le runtime crée
   l'instance et l'appareil Vulkan par nos fonctions (`create_vulkan_instance`,
   `create_vulkan_device`, non sûres, P199) ; laquelle l'instance a activée est le choix de
   `t3dd_openxr_bridge` (§13.6). Cette voie demande deux `unsafe` de plus, chacun avec sa ligne
   (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) : le point d'entrée du chargeur Vulkan passé au runtime, que
   `tracel-ash` donne sous son type de pointeur de fonction et la crate `openxr` sous le sien
   (P202 : une conversion de pointeur de fonction, justifiée à part), et les tables de fonctions
   de l'instance et de l'appareil que le runtime a faits, chargées par `Instance::load` et
   `Device::load`, non sûres (P203). Elle se verrouille seule : la voie `XR_KHR_vulkan_enable`
   s'ouvre sans P202 ni P203.
3. **La fonction de la frontière, F33.** `create_xr_session(&BridgeDevice, instance:
   &openxr::Instance, system: openxr::SystemId, desc: &XrSessionDesc) -> Result<BridgeXrSession,
   BridgeError>`, hors image. Elle remplit la liaison graphique de la session dans la frontière
   (Vulkan : instance, appareil physique, appareil, famille et rang de la **file principale** ;
   Direct3D 12 : appareil et file principale), appelle `Instance::create_session_with_guard`
   (non sûre, P196) en mettant dans la garde une part du cœur natif de l'appareil (P198), crée
   les chaînes d'images du runtime (une par vue, ou une chaîne en tableau de couches quand le
   runtime et la capacité `[multiview]` le portent : choix du lot), et inscrit leurs images
   dans la table comme des textures que la frontière ne détruit jamais elle-même. Sous Vulkan,
   une image du runtime est une poignée non répartie (`VkImage`), que `tracel-ash` reprend par
   une conversion sûre ; sous Direct3D 12, la crate `openxr` rend chaque image comme un pointeur
   brut (`type SwapchainImage = *mut ID3D12Resource`, source de `openxr` 0.22.0,
   `src/graphics/d3d.rs`, lue le 2026-11-29), qui ne devient un objet de `windows` que par une
   reprise non sûre (`from_raw_borrowed`, puis une copie comptée) : P201 (retouches de
   le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)). La liaison elle-même ne passe que des pointeurs pris par des appels sûrs
   (`as_raw` de `windows`, `handle` de `tracel-ash`).
   `XrSessionDesc` dit la configuration des vues, les formats demandés par ordre de préférence,
   la taille, le nombre d'échantillons et le nombre d'images.
4. **Ce que `XrSessionParts` porte** (un type par réalisation, concret, sans générique : celui
   de `t3dd_gpu_vulkan` et celui de `t3dd_gpu_d3d12`) :
   - `session: XrSession`, une enveloppe de la frontière autour de `openxr::Session` de son API,
     qui n'expose que ce dont le module `xr` a besoin et qui ne touche pas la file : commencer et
     finir la session, demander la sortie, attacher et synchroniser les jeux d'actions, créer les
     espaces, situer les vues. **La session elle-même ne sort pas** : dans la crate `openxr`,
     `Session::create_swapchain` est sûre et rend une chaîne dont `acquire_image` et
     `release_image` sont sûres (docs.rs, lu le 2026-11-29), alors que la spécification dit que
     ces appels peuvent toucher la file de la liaison, qui doit être synchronisée de l'extérieur
     (P197) : donnée telle quelle, du code sûr du module `xr` pourrait faire une course sur la
     file contre `SubmitTask` ;
   - `waiter: openxr::FrameWaiter`, tel quel : l'attente d'image du runtime ne touche pas la file
     (elle n'est pas dans la liste de la spécification) ;
   - `frames: XrFrameGate`, type de la frontière qui tient le flot d'images de la crate et en
     donne `begin()` et `end(display_time, views: &[XrViewLayer], blend)` : la fin construit les
     couches de projection sur les chaînes d'images que la frontière tient (le module `xr` n'a pas
     ces chaînes, il donne pose, champ et rectangle de chaque vue) ; les deux appels prennent le
     **jeton de soumission de la file principale** (invariant 6), comme une soumission ; tenu,
     l'appel est refusé par `gpu.queue_busy` sans rien faire, et l'appelant le refait sur son fil
     (`t3dd-xr-frame`, jamais un worker de frame). **La reprise** (retouches de l'amendement 7) :
     le jeton n'est tenu que le temps de l'appel natif d'une soumission, sans aucune attente
     dedans (invariant 6) ; l'appelant cède donc son tour (`std::thread::yield_now`, sans
     sommeil ni verrou) et refait l'appel, jusqu'à une borne qu'il tient de l'échéance que le
     runtime lui a donnée (l'heure d'affichage prédite, moins une marge) ; la borne passée,
     l'image est perdue et comptée. La marge et le compte sont des réglages et des comptes de
     `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, demandés au §13.6 ; rien n'est ajouté au chemin d'une soumission, donc
     rien à un jeu sans casque. La même reprise vaut pour `acquire` et `present` d'une surface de
     runtime ;
   - `surface: GpuSurface`, de `SurfaceTarget::Runtime` : les images du runtime, vues au pluriel ;
     `acquire` y prend l'image (jeton de la file principale), puis attend que le compositeur l'ait
     rendue (`wait_image`, borné par le délai d'`acquire`, refusé sur un worker de frame :
     `gpu.wait_in_frame`) ; `present` y passe l'image dans la disposition que le runtime attend,
     sur la file principale, puis la rend au runtime (`release_image`, sous le même jeton) (P200).
5. **L'ordre de destruction** (P198, P113), tenu par la possession : (1) la surface du runtime
   finit : ses images sortent de la table à leur époque, par la file de retrait, puis ses chaînes
   d'images sont détruites ; (2) l'enveloppe de la session, le flot et l'attente se lâchent dans
   n'importe quel ordre : la dernière copie de la session détruit la session native (la session
   de la crate tient aussi son instance d'OpenXR, `SessionInner`, source de `openxr` 0.22.0 lu le
   2026-11-29) ; (3) la garde, lâchée **après** la destruction de la session (« la garde est
   lâchée après la destruction de la session, et peut servir à la sûreté », fiche de
   `create_session_with_guard`, lue), rend sa part du cœur ; (4) le dernier détenteur du cœur,
   l'appareil, une surface ou une session, le rend sans rien attendre (P194).
6. **Ce qui reste bloqué : le verrou, carte par carte** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)). Chaque
   crate-frontière tient la liste des lignes d'audit que **sa** fonction engage et qui ne sont
   pas encore lues pour **son** API, une constante de la crate :
   - `t3dd_vulkan_bridge` : P113, P196, P197, P199 ; et, pour la seule voie
     `XR_KHR_vulkan_enable2`, P202 et P203 en plus ;
   - `t3dd_d3d12_bridge` : P113, P196, P197 (la règle de Direct3D 12 sur la file), P200 (l'état
     attendu d'une image rendue au runtime : « le runtime peut avoir un comportement indéfini »
     s'il est faux) et P201 ;
   - `t3dd_metal_bridge` : P204, P205 et P206 (F34, point 7).

   Tant que la liste de sa carte n'est pas vide, la fonction refuse par `gpu.path_blocked {
   capability: "xr_session", reason: "liaison non auditée" }`, **avant de toucher à ses
   arguments** : `xr_adapter`, `create_xr_session` et F34 commencent par la même fonction de leur
   frontière, `xr_audit_gate() -> Result<(), BridgeError>`, qui ne lit que la constante ; la
   ligne `[xr_session]` de la table des chemins le dit. Une ligne ne sort de la liste que lue en
   entier pour cette carte, par le lot qui la lit (`vulkan-pont-xr`, `d3d12-pont-xr`,
   `metal-pont-xr`, §14), qui écrit au même commit la ligne de l'annexe ; une carte ne s'ouvre
   jamais par la lecture d'une autre. **L'essai** `xr_session_refused_until_audited` appelle
   `xr_audit_gate` sans instance ni runtime, sur toute machine où la crate a du contenu (DEC-117),
   et la fonction interne de la réalisation qui juge l'appareil (`realization` puis
   `downcast_ref`), sur un appareil du backend de référence, sans instance non plus ; l'essai de
   bout en bout, avec une instance d'OpenXR, tourne sur le runtime de simulation là où il tourne,
   sinon il est sauté et dit (§12). Coût : rien par image ; une session se crée hors image, une
   fois.
7. **Le casque d'Apple : les services de composition** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) ; DEC-251
   appliquée par analogie, précision sans question, DEC-233). visionOS n'a pas d'OpenXR : un
   espace immersif s'y dessine par les services de composition d'Apple, dont chaque image donne
   des **textures Metal natives** (`cp_drawable_get_color_texture` et
   `cp_drawable_get_depth_texture` rendent un `id<MTLTexture>`, en-tête des images des services de composition, dans le SDK
   visionOS 27.2 de la machine, lu le 2026-11-29). Comme pour OpenXR, les objets natifs de la
   carte restent dans la frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (invariant 1 du §10) : la fonction **F34** est à
   `t3dd_metal_bridge`, sous son option `xr`, avec la liaison `objc2-compositor-services` 0.3.2
   (Zlib OR Apache-2.0 OR MIT, crates.io lu le 2026-11-29 ; toutes ses fonctions sont non sûres :
   elles prennent des pointeurs bruts, docs.rs lu). Ce qu'elle fait :
   - `compositor_adapter(renderer)` : l'appareil que la couche impose (`cp_layer_renderer_get_device`,
     « the system uses the returned device to create the textures », en-tête lu), passé à
     `t3dd_gpu` comme l'adaptateur imposé de `RuntimeConstraints` ; sous Metal 4, la file que la
     couche impose (`cp_layer_renderer_get_mtl4_command_queue`) devient la file principale de
     l'appareil ouvert, parce qu'Apple demande de valider le command buffer « to the layer
     queue » avant de présenter (en-tête lu ; que cette file puisse être adoptée à l'ouverture :
     P206) ;
   - `create_compositor_session(&BridgeDevice, renderer, desc)` : la surface de runtime de la
     couche et `CompositorFrameGate`, qui tient la boucle d'une image de la couche (prendre
     l'image suivante, commencer et finir sa mise à jour et sa soumission, demander ses
     images), un fil à la fois (« isn't safe to be called concurrently », en-tête de l'image des services de composition, lu) ; elle
     rend à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` les heures prédites et les vues comme de simples valeurs ;
   - `acquire` d'une telle surface inscrit les textures de l'image dans la table comme des
     images de runtime ; `present` encode la présentation dans le dernier command buffer de la
     file principale avant sa validation (Metal 3 : `cp_drawable_encode_present`, qui « aborts
     your app » si le command buffer est déjà validé) ou, sous Metal 4, après la validation sur
     la file de la couche (`cp_drawable_mtl4_encode_present`) ; les textures sortent de la table
     avant la fin de la soumission de leur image.

   Le système : visionOS 2 et plus ; l'en-tête la donne aussi sous macOS 26 (rendu d'un Mac vers
   un casque, `API_AVAILABLE(visionos(1.0), macosx(26.0))`) : même fonction, même verrou, refusée
   par son nom sous un macOS plus ancien. Lignes d'audit **P204** (la couche reçue), **P205** (les
   appels de la boucle et leur ordre), **P206** (les textures, la file et la présentation), toutes
   `non vérifiée` ; F34 est bloquée par son nom jusqu'à leur lecture (point 6). Comment une
   application en Rust reçoit la couche (Apple la donne par une scène SwiftUI, `CompositorLayer`)
   est à `presentation.md` (§13.6). Lot `metal-pont-xr`, après la porte de P1 (§14).

