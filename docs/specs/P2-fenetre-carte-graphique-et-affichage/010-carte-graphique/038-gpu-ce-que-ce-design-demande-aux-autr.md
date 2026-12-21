# gpu — 13.6 Ce que ce design demande aux autres designs
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 13.6 Ce que ce design demande aux autres designs

**`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`** (P2, juste après celui-ci) :

- créer la fenêtre et donner à `GpuDevice::create_surface` un objet qui réalise
  `SurfaceWindow` (poignées de fenêtre et d'écran de `raw-window-handle` 0.6) **et garde la
  fenêtre native en vie** tant que la surface le possède (§3.20, §10 invariant 4) : sa fenêtre
  elle-même, ou un objet de sa fenêtre qui la retient ;
- détruire la surface dès que le système retire la fenêtre native (Android en arrière-plan,
  poignée « indisponible »), avant de lui rendre la main, et la recréer au retour (§3.20) ;
- publier la plus haute cadence des écrans lus, comme fait du registre (par exemple
  `display.max_refresh_hz`, nom à son choix), que lit la règle de `gpu.timing.history_images` ;
- choisir le fil qui acquiert et présente, l'heure de l'acquisition (au dernier moment), le
  mode, le nombre d'images en vol (au plus `gpu.images_in_flight_capacity` − 1), et appeler
  `GpuSurface::present` avec l'image de sortie ; décrire la passe finale de sortie (tonalité,
  espace, transfert, interface) que `present` compose (chemin `compose`, qui demande un shader
  et laisse la couche Metal en cible seule) ; le premier aperçu, sans shader, passe par le
  chemin `copy` (§3.20) ;
- bâtir son `PresentationClock` à partir de `presented_times` et de l'horloge GPU étalonnée ;
  lire les comptes de la surface (images perdues) ;
- borner les images en vol par `GpuDevice::completed` et `arm_wake`, jamais par une attente ;
- (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 212, écrit le 2026-12-01 après la troisième lecture de sa conformité ; validé par DEC-233) lire la valeur d'une
  image dont `SubmitTask` a déposé les lots par le ticket de sa case (`background_state` : `Pending`,
  pas atteinte ; case reprise, atteinte) ; et refaire `present` après `gpu.queue_busy`, comme après un
  jeton tenu, quand la présentation vide d'abord les lots déposés de son image et trouve le drapeau
  ou le jeton tenu ;
- porter l'exemple `examples/p2-fenetre`, qui montre l'image de `p2-image-d-essai` dans une
  fenêtre ;
- porter le module `xr` (T-XR-1, T-XR-2) : il ouvre l'appareil avec les contraintes du runtime
  (`DeviceOptions`) et crée des surfaces faites des images du runtime ;
- savoir qu'une image sautée faute de réserve n'acquiert aucune image de la chaîne (§3.10), et
  qu'une image acquise non présentée est tenue par la surface et reprise à l'image suivante
  (§3.20) : la présentation n'a rien à rendre au système ;
- déclarer son fil de présentation à l'ordonnanceur avec son occupation ;
- (amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md), ligne 1) sous Apple, régler le lien d'affichage par le `DisplayLinkControl` que
  rend `display_link`, sur le fil principal, sans prêter la surface (sa demande restante 1, tenue),
  et détruire la surface d'une fenêtre sur le fil principal, ce que son protocole fait déjà (la
  surface prêtée n'est pas rendue) : c'est ce qui finit le lien avec elle ;
- (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 13) porter à `bench/pacing` (le banc de C-6 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) le cas « garde des images présentées contre
  sans garde » sous Metal : `maximumDrawableCount` à 2 puis à 3, avec et sans lien,
  `gpu.metal.presented_times` à `keep` puis à `estimate` ; il relève les acquisitions qui attendent
  ou qui expirent et les mises à jour du lien sans image ;
- (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), la liaison d'OpenXR, DEC-251 ; à porter dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` par l'agent qui
  conduit, DEC-233) accorder le module `xr` et `t3dd_openxr_bridge` à ce qui est écrit au §3.20,
  « la session d'un casque » :
  - la session se crée par `create_xr_session` de la réalisation Vulkan ou Direct3D 12 de
    l'appareil ouvert (sous l'option `xr` de ces crates, que seule `t3dd_xr` active), pas par une
    méthode de `GpuDevice` : `t3dd_gpu` ne nomme aucun type d'OpenXR ;
  - `XrSessionParts` donne une **enveloppe de la session** (`XrSession` : commencer et finir la
    session, demander la sortie, jeux d'actions, espaces, vues situées ; pas de création de
    chaîne d'images), **l'attente d'image** telle quelle (`openxr::FrameWaiter`), **le flot
    d'images derrière le jeton de soumission** (`XrFrameGate` : `begin`, `end(display_time,
    views, blend)`, qui construit les couches de projection sur les chaînes que la frontière
    tient ; `gpu.queue_busy` si le jeton est tenu, l'appel se refait sur `t3dd-xr-frame`) et la
    surface du runtime ; FX4 de `t3dd_openxr_bridge` garde l'attente d'image et ne reçoit
    plus le flot de la crate ; une crate-frontière n'employant aucune crate du moteur, c'est
    `t3dd_xr` qui commence et finit l'image sur `XrFrameGate` (`presentation.md` amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](../011-affichage-a-l-ecran-et-latence/amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md),
    §3.17) ;
  - l'instance d'OpenXR active `XR_KHR_vulkan_enable` quand le runtime l'offre, et
    `XR_KHR_vulkan_enable2` sinon (FX2) : la première laisse la frontière Vulkan créer seule son
    instance et son appareil ;
  - les exigences du runtime passent à `t3dd_gpu` comme de simples valeurs
    (`DeviceOptions::runtime`, `RuntimeConstraints`) ; l'allumage du module `xr` peut rouvrir une
    fois le module `gpu` ;
  - PX6 : la session de la crate tient son instance (`SessionInner`, source de `openxr` 0.22.0, lu
    le 2026-11-29) ; l'essai `xr_session_refused_until_audited` est à `gpu.md` (§12) ;
  - (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) **la reprise après `gpu.queue_busy`** de `XrFrameGate` et
    d'une surface de runtime (§3.20, point 4) : `t3dd-xr-frame` cède son tour et refait
    l'appel, jusqu'à une borne tirée de l'heure d'affichage prédite moins une marge, qui est un
    réglage de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, à nommer par son amendement, avec son défaut et sa provenance ;
    l'image perdue à la borne, et les reprises, sont des comptes de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ;
  - (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 212, écrit le 2026-12-01 après la troisième lecture de sa conformité ; validé par
    DEC-233) après chaque appel de `XrFrameGate`, `t3dd-xr-frame` appelle
    `GpuDevice::after_queue_call(QueueRole::Main)`, qui relit les dépôts de la file et les vide :
    un dépôt d'image fait pendant cet appel n'attend pas le point de service ;
  - (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) `create_xr_session` se fait sur `t3dd-xr-frame` lui-même, où
    vivent ensuite l'attente et le flot (leurs marques `Send` ne sont pas vérifiées, §13.3) ;
    la session est bloquée, carte par carte, tant que la liste du verrou de sa frontière n'est
    pas vide (§3.20, point 6) ;
- (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), DEC-252 ; repris par ses retouches) le chemin visionOS : la couche graphique
  s'ouvre sous tvOS 18 et visionOS 2 ; la surface d'une fenêtre UIKit y est celle d'iOS ; pour
  l'espace immersif, les textures des services de composition sont dans la frontière Metal (F34,
  §3.20 point 7, lot `metal-pont-xr`), pas dans une crate-frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; le
  reste est écrit par le amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) de `presentation.md` (§3.17, « Le casque d'Apple » ; lot
  `xr-L2`) : boucle sur `t3dd-xr-frame`, heures et vues en simples valeurs ; comment une
  application en Rust reçoit la couche n'y est **pas établi** (Apple ne documente qu'une scène
  SwiftUI), et le chemin est bloqué par son nom d'ici là ;
- (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), ligne 11 : deux demandes de `presentation.md` amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](../011-affichage-a-l-ecran-et-latence/amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md), §13.6, reçues ;
  leurs lignes d'audit s'écrivent au lot `metal-pont-xr`, `non vérifiées`, bloquées par leur
  nom comme P204 à P206) **la couche reçue** : la couche que donne la scène va tout droit à
  `t3dd_metal_bridge`, qui l'enveloppe (`CompositorRenderer`) et la tient ; le point d'entrée
  qui la reçoit est dans cette frontière, sous l'option `xr`, et sa forme suit la voie que le
  mainteneur retiendra pour la scène ; `t3dd_gpu_metal` en offre un accès sûr ; la passer du
  fil principal, où la scène la donne, à `t3dd-xr-frame` demande une ligne d'audit, de
  structure ou de possession. **La pose de l'appareil sous visionOS** : Apple veut la pose
  posée sur chaque image comme un objet de sa bibliothèque de suivi, prédit pour l'heure de
  présentation ; cet objet reste dans `t3dd_metal_bridge`, qui le prend, le pose sur l'image
  par `CompositorFrameGate` et rend la pose en nombres avec les vues.
- *(ajouté le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 218 (5) ; écrit par l'architecte en brouillon, sa
  validation revient à l'agent qui conduit, DEC-233)* donner l'`Arc<GpuDevice>` à qui construit
  le graphe de l'image, qui fait hors image `NativeEncodeTask::new` et `SubmitTask::new` et tient
  son `ImageTapes` (`GpuDevice::new_image_tapes`) ; ordonner dans ce graphe le prêt des bandes
  (`lend_image_tapes`) avant `NativeEncodeTask`, `SubmitTask` après lui, et la reprise
  (`take_back_image_tapes`) après `SubmitTask` ; ne jamais faire se recouvrir, du prêt à la
  reprise, deux images du même appareil, même avec plusieurs étages de sortie ou plusieurs
  fenêtres (une image en recouvrement est refusée, `gpu.usage_mismatch`, et comptée, jamais un
  plantage) ; à trancher avec `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`. Le premier lot qui pose `SubmitTask` dans un
  graphe d'image est `presentation-L1` (`PresentStage::graph`, `presentation.md` §4, un graphe par
  sortie) : la demande vaut dès lui.

**`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`** (P2) :

- (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 11) placer ses ressources transitoires dans des tas, comme il le fait déjà
  (§3.8) : sous Metal, elles sont nommables tout de suite. Pour une ressource **de son allocation
  propre**, lire son état (`GpuDevice::buffer_state` ou `texture_state`, `Ready` ou `AwaitingResidency`) avant de
  la nommer ; nommée en attente, la commande est sautée et comptée (`gpu.not_resident_yet`) ; une
  vue de texture sur elle tient la texture neutre jusqu'au point de service suivant ; une vue de
  tampon sur elle est refusée (`gpu.not_resident_yet`, rien de pris) et se refait quand
  `buffer_state` dit `Ready` (`002-boucle-d-image` A8, ligne 9, et ses retouches, ligne 18) ;
- appeler `reserve_frame_pools` au début du graphe de chaque image, avant d'enregistrer, et, juste avant, `GpuDevice::claim_image_cases` avec la région de l'image (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 212), et
  sauter l'image sur son refus (`gpu.pool_exhausted`, §3.10) ;
- poser chaque coupure **à la frontière de la passe qui lit ou écrit** la ressource, du côté de
  celle qui attend (le contrôle des accès déclarés ne compte qu'elles, §3.9, DEC-241) ;
- émettre les coupures (`SyncCut`) par frontière de passe, et l'en-tête de chaque bande (passe,
  ressources déclarées et accès) que lit le vérificateur ;
- choisir les recouvrements des transitoires (placement et coupures d'alias, §3.8), la fusion
  en passes à phases sur un GPU à tuiles (§3.16), la table de politique de l'asynchrone par
  paire mesurée (§3.9) ;
- enregistrer en tâches parallèles par `PassRecorder`, garder les bandes des passes
  inchangées, poser `NativeEncodeTask` et `SubmitTask` dans le graphe de l'image ; découper une
  passe longue en plusieurs bandes (l'encodage ne coupe jamais une bande, §3.10) ; sauter et
  dire une passe dont la bande est refusée (`gpu.tape_full`) ;
- poser une portée de temps et un marqueur par passe ; lire « rayons et mesh dans un même
  pipeline de rendu » (§3.18) ;
- proposer le seuil de C-5 côté graphe, à côté de celui de la couche (§12).
- *(ajouté le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 218 (5) ; écrit par l'architecte en brouillon, sa
  validation revient à l'agent qui conduit, DEC-233)* tenir, avec `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, la demande
  ci-dessus : l'appareil reçu par qui construit le graphe de l'image, le prêt et la reprise des
  bandes autour de `NativeEncodeTask` et `SubmitTask`, et une seule image à la fois par appareil,
  du prêt à la reprise ; une image en recouvrement est refusée (`gpu.usage_mismatch`) et
  comptée, jamais un plantage.

**`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`** (P2) :

- donner à `create_pipeline` les artefacts par API (forme intermédiaire de Metal ou binaire,
  SPIR-V, DXIL) et la réflexion ; compiler les shaders contre `gpu.push_data_bytes` et le modèle
  de tables (§3.7) ;
- décider la politique d'un pipeline non prêt (`gpu.pipeline_not_ready`), tenir l'inventaire,
  le cache sur disque (clé : `DriverIdentity`), le préchauffage et leurs commandes (domaine
  `shader`) ; dire l'usage des pipelines en morceaux ; le cache du pilote sur la machine du
  joueur n'est pas à lui : la frontière le tient seule (§3.14) ;
- écrire et compiler les noyaux communs de `t3dd_gpu_kernels` (§3.15) ;
- **ne donner à la couche que des artefacts scellés** (§3.14) : valider chaque artefact avec le
  validateur de son API (SPIR-V, DXIL, bibliothèque Metal), écrire pour chaque paquet la table
  des empreintes BLAKE3 de ses artefacts, et **signer cette table** (Ed25519) **hors du
  processus du jeu**, avec une clé privée qui ne quitte pas la machine de préparation (en
  développement, par un service de compilation qui tourne dans un processus à part, avec la
  clé de développement) ; fournir au build du jeu la clé publique, réglage de build
  `gpu.shader.trust_key` ; sceller de même les archives de pipelines produites à la
  préparation. Le mécanisme (format des paquets, découpe en paquets, rotation des clés) est à
  ce design-là ; la règle, le type `SealedArtifact` et la forme « une signature par paquet, une
  empreinte par artefact » sont ici ;
- **écrire dans la table signée ce que chaque artefact exige de l'appareil** (§3.14), sous les
  noms de la table des chemins : sous Vulkan, les capacités et extensions SPIR-V que le module
  déclare (le compilateur les émet dans le module ; l'annexe « SPIR-V Environment » de la
  spécification dit la fonction de l'appareil qui répond à chacune) ; sous Direct3D 12, le modèle
  de shader visé et les fonctions optionnelles que le compilateur rapporte pour l'artefact ;
  sous Metal, la famille et la version du langage visées, et ce que la réflexion dit des
  fonctions employées. Le moyen de lire ces exigences dans la sortie de chaque compilateur est à
  lui, non relu ici ;
- appeler `mark_loading_done` n'est pas son rôle : c'est la façade (ci-dessous).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (P1, `VALIDÉ`) : **deux amendements à faire** par l'agent qui conduit (DEC-233),
avant les lots qui en dépendent (`gpu-L8`, `offload-L1`) :

- **amendement « réouverture en cascade »** : `module.disable` a déjà son argument `cascade`
  (`core.md` §9) ; la politique `reopen` (§3.21) demande en plus de **rallumer le même
  ensemble dans l'ordre**, en une seule opération que le module `gpu` pose lui-même (une
  commande interne, posée depuis le fil de veille, appliquée à la frontière), avec un événement
  par étape ;
- **amendement « table des modules »** (DEC-241, question 6), à écrire mot pour mot dans la table
  « Pris par défaut dans un nouveau projet (hôte « jeu ») » de `core.md` §3.2, après la ligne
  « carte graphique et son backend de la plateforme » : une ligne dont la première cellule est
  « répartiteur entre processeur et carte graphique (`offload`) », la deuxième « `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` » et la
  troisième « P2 ». Le module `gpu_work_graphs` (crate `t3dd_gpu_work_graphs`, éteint, DEC-158)
  n'y entre pas : il n'est pas pris par défaut ;
- la façade appelle `GpuDevice::mark_loading_done` quand la première scène est prête (C-3) ;
- un `MemoryAccount` déclaré par un module sert aussi à compter sa mémoire GPU (aucun
  changement attendu : ce sont des rangs ; à confirmer).

**`deny.toml`** (à écrire par l'agent qui conduit, DEC-241, question 1) : `tracel-ash` 0.39.5 est
sous licence MIT OR Apache-2.0, toutes deux dans la liste blanche, et vient de crates.io : **rien
n'est à admettre pour sa licence ni pour sa source**. Ce qui est demandé : une entrée `[bans]` qui
**refuse `ash`** tant que `tracel-ash` sert (un seul jeu de liaisons Vulkan dans l'arbre), retirée
le jour du retour à `ash` ; et la vérification, au premier lot de `t3dd_vulkan_bridge`, que la
chaîne de `tracel-ash` (dont `libloading`, ISC) passe `cargo deny`. **`arc-swap` 1.9.5**
(amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md), ligne 25 ; MIT OR Apache-2.0, crates.io) : rien à admettre non plus ; sa
dépendance `rustversion` est à vérifier par `cargo deny` au premier lot de `t3dd_metal_bridge`.

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** (P1) :

- **une tâche d'amorçage par worker** (amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md), ligne 28) : lancer une fois, hors image, une
  tâche donnée sur chaque worker de frame et de service, et sur tout worker ajouté en marche avant
  qu'il reçoive du travail. La frontière y fait le premier `load()` d'`arc-swap`, qui alloue le nœud
  du fil (§10, invariant 5), et, sous Apple, ouvre et ferme une réserve de libération où passe un
  objet, pour faire la page de la réserve du fil (§3.11, amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) ;
- **une réserve de libération englobante par fil, demande conditionnelle, non encore faite**
  (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) : si `bench/gpu-enregistrement` ou `bench/gpu-soumission` voit une allocation
  du système par réserve ouverte, la boucle de chaque fil de l'ordonnanceur ouvrira une réserve
  qui englobe son travail, et ce sera un amendement demandé à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ;

- **amendement « choix de la version d'un nœud »** (à faire par l'agent qui conduit, DEC-233,
  avant `offload-L1`) : DEC-173 n'a posé que la déclaration (`gpu_variant`, « jamais choisie
  en P1 ») ; il faut une opération au point de service,
  `Scheduler::select_variant(slot, node, Option<GpuVariantId>)`, refusée sur un nœud au
  déterminisme exigé ; demandée par le répartiteur et par `offload.variant.set` (§3.22) ;
- le partage de l'encodage lit le nombre de workers de frame appliqué (`Scheduler::worker_counts()`, existant) à chaque image : rien à
  ajouter ; *(précisé le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 218 ; écrit par l'architecte, validé par DEC-233 après sa conformité : un module ne tient pas `Scheduler` ; le nœud `NativeEncodeTask` lit le nombre de participants de l'exécution par son plan, `PlanInput::participants` (les workers de frame appliqués, plus ceux de service quand leur famille aide la frame ; retouché le 2026-12-02, m4 de la seconde conformité, écrit par l'architecte, validé par DEC-233 après sa conformité), que l'ordonnanceur lui donne à chaque exécution ; toujours rien à ajouter à l'ordonnanceur)*
- lire les temps par nœud (`task.node_timing`) depuis le répartiteur, au point de service,
  sans allocation ;
- le fil de veille passe par `spawn_dedicated` (rôle `Service`, `Sleeping`) : rien à ajouter.
- *(ajout du 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 214 ; écrit par l'architecte, validé par DEC-233 après sa conformité)* **la lecture du fil appelant** : `t3dd_tasks::calling_thread() -> CallingThread` (un worker de frame, le conducteur, une tâche des bandes de l'image jouée par un autre fil, ou un autre fil), sans écriture ni verrou ni allocation ni appel au système après le premier accès du fil à ses cases locales (`ordonnanceur.md` amendement [`035-la-lecture-publique-du-fil-appelant-pour-l-image`](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/amendements/035-la-lecture-publique-du-fil-appelant-pour-l-image.md) point 4 ; retouche du 2026-12-02, m1), rien par tâche ; **demande tenue** par `ordonnanceur.md` amendement [`035-la-lecture-publique-du-fil-appelant-pour-l-image`](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/amendements/035-la-lecture-publique-du-fil-appelant-pour-l-image.md), lot `tasks-fil-image`.

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** (P1) :

- (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 11) la **demande d'image du système** sert à `gpu` de deux façons : un
  réveil par `WakeHandle` pour obtenir un point de service quand une ressource de son allocation
  propre est créée au repos, et, au point de service qui a rendu une ressource prête, une demande
  d'image. **Demande tenue** par `002-boucle-d-image` A13.91 (`002-boucle-d-image` A3, ligne 5) :
  `ImageRequestHandle::request_all()`, appelée par `gpu-L3` au plus une fois par point de service
  qui a rendu une ressource prête ; la poignée vient de `FrameConductor::image_requests`, donnée au
  module à son installation, hors image ; l'image demandée porte `redraw` vrai sans pas neuf, et
  la boucle n'en dessine qu'une par étage entre deux images. Sans poignée, rien n'est demandé, et
  la ressource est nommable à l'image suivante, quand elle vient. Le lot `frame-demande-image` se
  fusionne **avant `gpu-L3`** (§14) ;
- le graphe de l'image accueille `NativeEncodeTask` et `SubmitTask` (posés par le render graph et
  la présentation) ; `FrameLoad::gpu_ns` et `PresentationClock::last_gpu_end` sont nourris par
  les portées de temps (§3.21) ; réponse à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6 : l'étage GPU n'utilise pas le port de
  fin des lots, dont la capacité ne change pas ;
- *(ajout du 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 214 ; écrit par l'architecte, validé par DEC-233 après sa conformité)* le fil du conducteur, que `gpu` refuse pour ses attentes et ses soumissions hors image, est celui de son attache de rôle `Conductor` : rien à coder dans `t3dd_frame` ; **demande tenue** par `002-boucle-d-image` A27 ;
- les voies « visibles de la carte graphique » des emplacements (P3) : la couche offre la
  mémoire `DeviceVisible` et `Upload` ; la forme reste à `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`.
- *(ajouté le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 218 (5) ; écrit par l'architecte en brouillon, sa
  validation revient à l'agent qui conduit, DEC-233)* avec plusieurs étages de sortie (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
  §3.16 point 5), chacun à sa cadence, ne jamais faire se recouvrir sur un même appareil, du prêt des
  bandes à leur reprise, les graphes de deux images (demande de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ci-dessus) ;
  une image en recouvrement est refusée (`gpu.usage_mismatch`) et comptée, jamais un plantage.
- *(ajouté le 2026-12-17, amendement [`074-le-temps-de-la-carte-contrat-etalonnage-appariement`](amendements/074-le-temps-de-la-carte-contrat-etalonnage-appariement.md) ; écrit par l'implémenteur de `gpu-L7` en brouillon, sa
  validation revient à l'agent qui conduit, DEC-233)* l'entrée de chaque image dit la génération
  de la place de son étage, `ImageInput::output_generation()`, à côté de `output()` : le temps de
  la carte se garde par sortie, et un étage neuf repris sur la place d'un étage retiré ne doit pas
  hériter du sien. **Demande portée** par `002-boucle-d-image` A68 (brouillon), codée par
  `gpu-L7` dans `t3dd_frame` (`conductor/lot.rs`, `conductor/cycle.rs`).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** (P1) : la ligne `gpu.*` des faits est remplie au §3.6 ; l'exemple de
`reglages.md` §3.3 lit `gpu.memory_bytes`, le fait publié s'appelle `gpu.memory.budget_bytes`
(et `gpu.memory.device_bytes`) : à aligner si l'exemple devient un vrai réglage (P3c).

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** (P1) : rien de neuf : domaines `gpu` et `offload` par la règle du nom de
module ; tous les verbes employés sont dans la liste fermée (`status`, `list`, `get`, `read`,
`reread`, `open`, `close`, `wait`, `trim`, `export`, `clear`, `simulate`, `set`) ; `gpu.crash.clear`
garde une copie de chaque rapport qu'elle retire (`undo = recoverable`, `backup.restore`) ;
`gpu.crash.simulate` porte la marque « ne peut pas être annulée » de DEC-270, sans retour par
nature ; chaque commande destructrice du §9 dit son retour ou sa marque (amendement [`012-ce-que-la-conformite-des-precisions-de-commandes-md-scene`](amendements/012-ce-que-la-conformite-des-precisions-de-commandes-md-scene.md) et amendement [`013-la-reponse-du-mainteneur-a-la-question-11-de-commandes`](amendements/013-la-reponse-du-mainteneur-a-la-question-11-de-commandes.md) ;
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../../P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)).

**`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`** (P0) : les chronologies GPU du profileur (`GpuTimeline`) sont tenues par
chaque réalisation, une par file native ; le coût des verrous du client du profileur avec de
vraies zones GPU se mesure ici (DEC-093), dans `bench/gpu-soumission` en build instrumenté.
**Demande du amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)** (ligne 23) : nommer l'étape `bridge-alloc` dans la liste des
étapes de `tools/check.sh` et l'ajouter à `.github/workflows/ci.yml` ; accepter que la seconde
partie de `metal-pont-L1` écrive l'étape dans `tools/check.sh` et le profil `bridge-alloc` dans
le `Cargo.toml` racine. Sur les machines hébergées, ses essais Metal disent « skipped ».
**Demande tenue** par `workspace.md` amendement [`017-essais-d-allocation-des-crates-frontiere-de-la-carte`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/017-essais-d-allocation-des-crates-frontiere-de-la-carte.md) (`002-boucle-d-image` A3, ligne 3) : la ligne de la table
des étapes ; l'étape et le profil écrits par la seconde partie de `metal-pont-L1`, en dernier, dans
un commit à part ; **la ligne de `.github/workflows/ci.yml` et celle de `--help` écrites par
`levee-tooling`**, ou par `metal-pont-L1`, dans le même commit que l'étape, s'il fusionne après
`levee-tooling` ; l'étape dit combien d'essais ont tourné et combien ont été sautés. Ce que ce
design y ajoute, sans rien demander de plus : l'étape ne nomme que les crates-frontière qui
existent, et chaque lot qui en crée une y ajoute son paquet (§12, §14).


