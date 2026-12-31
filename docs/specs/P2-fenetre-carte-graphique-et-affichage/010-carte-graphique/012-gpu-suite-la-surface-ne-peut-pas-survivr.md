# gpu — 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15) (partie 2/4)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**La surface ne peut pas survivre à sa fenêtre, par construction.** `create_surface` ne prend
pas des poignées empruntées : il prend un objet `SurfaceWindow` (un trait objet qui donne les
poignées de fenêtre et d'écran de `raw-window-handle` 0.6), **possédé par la surface** tant
qu'elle vit. `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` y met sa fenêtre, ou un objet de sa fenêtre qui la garde en
vie (demande au §13.6). La fenêtre native ne peut donc être détruite qu'après la surface : ce
n'est plus un contrat écrit, c'est la possession, que le compilateur vérifie. Les poignées
natives ne sont lues par la frontière que pendant les appels où l'objet est prêté. **Ce que la
possession ne couvre pas** : un système qui retire lui-même la fenêtre native (Android, quand
l'application passe en arrière-plan ; `raw-window-handle` rend alors une poignée
« indisponible »). Dans ce cas la surface est **détruite** par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` dès l'avis du
système, avant de rendre la main, et **recréée** quand la fenêtre revient ; un appel sur une
surface dont la poignée est indisponible est refusé (`gpu.surface.window_unavailable`), jamais
exécuté.

La couche offre :

- les formats, espaces de couleur (SDR, scRGB ou EDR, PQ, HLG) et modes que l'API annonce ;
  **les métadonnées HDR suivent l'espace** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 11) : `configure` qui change
  l'espace de couleur ou la plage étendue **retire** les métadonnées posées avant (sous Metal,
  `setEDRMetadata(None)`, sûre ; le défaut d'Apple est nul, « le système n'applique aucune
  adaptation de tonalité », fiche `edrMetadata` de `CAMetalLayer`, lue le 2026-11-29), avant de
  poser l'espace neuf : des métadonnées HDR10 ne restent jamais sur un espace qu'elles ne décrivent
  pas, l'état que P112 refuse déjà à `set_hdr_metadata`. L'appelant les redonne pour l'espace neuf.
  Coût : un message par changement d'espace, hors image ; et, sur un espace sans métadonnées, la
  passe d'adaptation de tonalité du système en moins (« elle demande beaucoup de mémoire et de
  travail de la carte », même fiche). Vulkan et Direct3D 12 : même règle (les métadonnées de la
  chaîne sont reposées ou retirées à chaque changement d'espace), à leurs lots `*-L4`. Essai
  `color_space_change_clears_hdr_metadata` ;
- `acquire(timeout)` : sans attente là où l'API le permet (Vulkan : délai nul ; DXGI : objet
  d'attente déjà signalé), à délai borné sous Metal, où l'acquisition attend (§3.2 P-12) ;
  **jamais pendant l'encodage natif ni le rendu** : l'image se rend dans une **image de sortie du
  moteur**, et `present(output)` la fait entrer dans l'image acquise, en une petite soumission
  à part, au dernier moment, sur le fil que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` choisit. Trois chemins, choisis
  par `gpu.surface.final_copy` :
  - `compose` : une **passe de rendu** dont l'image acquise est la cible, qui lit l'image de
    sortie et applique la passe finale que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` décrit (tonalité, espace,
    transfert, interface) ; demande un shader ; sous Metal, la couche reste en **cible de rendu
    seule** (`framebufferOnly` vrai, son réglage le plus rapide, A12) ;
  - `copy` : une **copie** de l'image de sortie dans l'image acquise, sans shader. Sous Metal,
    elle exige la couche réglée avec `framebufferOnly` faux, ce qu'Apple dit coûter (A12), et
    une image de sortie au **même format de pixels** et au même nombre d'échantillons que la
    couche (A12) : `create_surface` règle la couche ainsi et crée l'image de sortie au format de
    la couche quand ce chemin est choisi. Sous Vulkan, l'usage « destination de transfert »
    doit figurer dans les usages permis de la surface, lus et demandés à la création ; sous
    Direct3D 12, la copie dans une image de la chaîne d'échange : à vérifier par le lot
    Direct3D 12 (non relu aujourd'hui) ; un chemin refusé par la surface le dit
    (`gpu.surface.copy_unsupported`) et `auto` prend `compose` ;
  - `direct` : rendre dans l'image acquise elle-même, là où l'acquisition n'attend pas
    (Vulkan, DXGI) ;
  `auto` prend `compose` quand `present` reçoit une passe finale, `copy` sinon (le premier
  aperçu, la mire), et `direct` là où l'acquisition ne peut pas attendre et où la présentation
  le demande. Le coût de chacun se mesure (`bench/gpu-presentation-copie` : `compose` contre
  `copy` avec `framebufferOnly` faux, à la résolution native).
  **Une image acquise qui n'est pas présentée est tenue, jamais rendue par un appel non lu ni
  présentée avec un contenu faux.** Cela n'arrive pas pour une image sautée faute de réserve,
  qui n'acquiert rien (§3.10) ; cela arrive en chemin `direct`, où l'image est acquise avant le
  rendu, si une soumission de l'image est refusée (`gpu.layout_mismatch`, appareil perdu), et sur
  tout chemin si `present` est refusé **par la frontière, avant l'appel natif** (génération de
  la surface, disposition, perte déjà lue) : l'image est alors encore à nous. L'image est alors **tenue** par sa surface, et l'image
  suivante la reprend au lieu d'en acquérir une autre ; l'abandon d'un `SurfaceImage` sans
  `present` (sa destruction, en Rust sûr) la remet dans cette case. Par API :
  - Vulkan : l'image reste acquise, avec son sémaphore d'acquisition, dont le signal reste en
    attente ; ce sémaphore n'est pas réemployé pour une acquisition tant que la première
    soumission qui rend dans l'image ne l'a pas attendu (une acquisition exige un sémaphore « non
    signalé » et « sans opération de signal ou d'attente en attente »,
    VUID-vkAcquireNextImageKHR-semaphore-01286 et -01779, fiche lue le 2026-11-27). La frontière
    note sur l'image tenue si l'attente de ce sémaphore a déjà été **soumise** (une partie de
    l'image envoyée avant le refus) : l'image suivante ne la pose que si elle ne l'a pas été,
    jamais deux fois ; sinon l'ordre est celui de la file qui l'a attendu, et, si l'image suivante
    rend sur une autre file, une attente du compteur de cette file. Les refus de la frontière se
    font **avant** la soumission qui signale le sémaphore de fin de rendu : une image tenue n'a
    jamais ce sémaphore signalé sans attente, et il peut servir à l'image suivante ; seule une
    perte de l'appareil sépare cette soumission de l'appel, et toute soumission est alors refusée.
    Aucune extension de libération
    d'image sans présentation n'est employée ;
  - Direct3D 12 : le tampon arrière courant reste le courant tant que rien n'est présenté, et
    l'attente de l'objet de latence n'est pas refaite pour l'image tenue (règles non relues
    aujourd'hui, lot `d3d12-L1`) ;
  - Metal : même règle, le drawable est gardé et repris ; ce que Metal ferait d'un drawable
    relâché sans présentation n'est pas vérifié, et le design ne s'en sert pas (lot `metal-L1`).

  **Une image que l'API a reçue n'est jamais tenue, ni présentée de nouveau.** Une fois l'appel
  natif de présentation fait, l'image n'est plus à nous, quel que soit son résultat :
  - Vulkan : une présentation rejetée par le moteur de présentation (chaîne périmée, surface
    perdue, perte du plein écran exclusif, file de temps pleine) « est quand même considérée
    comme mise en file » : ses attentes s'exécutent et l'image est relâchée ; une image présentée
    « ne doit pas être employée de nouveau avant d'avoir été réacquise » (fiche
    `vkQueuePresentKHR`, lue le 2026-11-27), et présenter une image non acquise est un appel
    invalide (VUID-VkPresentInfoKHR-pImageIndices-01430, lue). Sur un manque de mémoire, la
    fiche dit seulement que l'état des ressources n'est pas changé, sans dire que l'image reste
    acquise : la voie prudente est prise. L'image passe à l'état **perdue** : elle sort du compte
    des images prises à l'appel, n'est plus jamais présentée, et aucune acquisition neuve ne se
    fait sur cette chaîne, qui est recréée ; le sémaphore de fin de rendu que cette présentation
    devait attendre est **vidé** puis rendu, comme le dit le cycle de vie ci-dessous ;
  - Direct3D 12 : ce que devient le tampon arrière quand la présentation échoue : non vérifié,
    lot `d3d12-L1` ; voie prudente : il n'est pas présenté de nouveau, et la chaîne est recréée
    (ou l'appareil rouvert sur une perte) ;
  - Metal : une fois le command buffer qui présente le drawable engagé, le drawable est au
    système ; ce qui se passe sur une erreur : non vérifié, lot `metal-L1` ; même voie prudente.

  Dans les trois cas, la chaîne est marquée à recréer (hors de l'image), ou l'appareil perdu suit
  sa politique (§3.21). **Ce que voit le joueur** : l'image rejetée peut s'afficher ou non, selon
  le moteur de présentation ; l'image suivante vient d'une acquisition neuve, sur la chaîne
  recréée ; l'écran garde la dernière image présentée entre les deux. Tenu par la possession :
  `present` consomme le `SurfaceImage`, et après l'appel natif la frontière ne le remet jamais
  dans la case « tenue » (P153). Essai `rejected_present_image_is_never_presented_again`.

  Le compte des images acquises (P86) compte l'image tenue : il ne grandit pas d'une image
  manquée à l'autre. **Ce que voit le joueur** : l'image précédente une période de plus, jamais
  l'ancien contenu de l'image tenue, qui n'est présentée qu'après avoir été rendue en entier par
  l'image suivante. À la recréation de la chaîne, l'image tenue sort du compte et part avec
  l'ancienne chaîne, comme le dit le cycle de vie ci-dessous. Ligne P150 de l'annexe du §10 ;
  essai `unpresented_image_is_held_and_reused`.

  **La forme retenue.** Rendre dans une image intermédiaire, puis la copier dans l'image de la
  chaîne au dernier moment, est une technique connue. Ce design la **généralise à Metal**, où
  l'acquisition attend et ne doit jamais se faire sur le fil qui encode (CL-5). Il y ajoute la passe finale composée au
  lieu d'une simple copie, et choisit le chemin par mesure ;
- les **horodatages** de présentation que l'API rapporte (Metal : heure de présentation d'une
  image ; DXGI : statistiques d'images et objet d'attente ; Vulkan : identifiants et attente de
  présentation, horloge de présentation quand les extensions sont lues), ramenés à l'horloge
  monotone du moteur : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` en fait son `PresentationClock` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ;
- les **comptes** : acquisitions manquées ou expirées, présentations rejetées, surface perdue
  (EX-15 de la spec de présentation) ;
- la recréation sur changement de taille ou d'écran, sur chaîne périmée ou après une image
  perdue, **toujours permise**, et le cycle de vie complet d'une image de la chaîne, qui suit.

  **Le cycle de vie d'une image de la chaîne.** Chaque surface tient, par image, un état, et un
  seul compte : celui des images **prises** (P86). Chaque état a sa sortie et ce qui la fait :

  | État | On y entre par | Compte des prises | On en sort par, et ce qui la fait |
  |------|----------------|:-----------------:|-----------------------------------|
  | au système | le départ ; un appel natif de présentation réussi, ou rejeté « mis en file » (Vulkan) : la valeur de la dernière soumission qui a employé l'image est notée sur la chaîne | non compté | `acquire` réussi → prise (+1) ; recréation → retirée |
  | prise | `acquire` | compté | appel natif de présentation réussi ou rejeté « mis en file » → au système (−1) ; appel natif en manque de mémoire (Vulkan) ou échec de présentation (Direct3D 12, Metal) → perdue (−1) ; refus de la frontière avant l'appel, ou abandon du `SurfaceImage` → tenue ; recréation → retirée (−1) |
  | tenue | refus avant l'appel ; abandon sans `present` | compté | reprise par l'image suivante → prise ; recréation → retirée (−1) |
  | perdue | appel natif en manque de mémoire (Vulkan) ; échec de présentation (Direct3D 12, Metal, voie prudente) | sort du compte à l'appel (−1) | recréation demandée tout de suite → retirée |
  | retirée | recréation | non compté | rendue avec l'ancienne chaîne, par le point de service, quand ses conditions sont remplies (ci-dessous) |

  Aucun état ne garde donc une image comptée sans sortie : une image tenue ou perdue n'empêche
  jamais une recréation, et une recréation ne compte plus les images de l'ancienne chaîne. Un
  `SurfaceImage` d'une chaîne retirée, présenté ou abandonné ensuite, est refusé par sa
  génération et reste **retiré** : il n'est jamais tenu ni présenté.

  **Recréer, sur quel fil, sans attente.** La recréation se fait sur le **fil de présentation**
  que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` déclare à l'ordonnanceur (§13.6), entre deux présentations, jamais sur
  un worker de frame ni dans l'encodage : une `GpuSurface` n'est pas `Sync` et ses méthodes
  prennent `&mut self`. Sous Vulkan, la chaîne neuve est créée avec l'ancienne en « ancienne
  chaîne » : l'ancienne est alors **retirée**, ses images non prises peuvent être libérées par
  l'implémentation, et ses images prises pourraient encore être présentées (fiche
  `VkSwapchainCreateInfoKHR`, lue le 2026-11-27) ; ce design ne présente plus aucune image d'une
  chaîne retirée. L'ancienne chaîne, ses images et ses sémaphores passent à la **file de
  retrait** (§3.12) ; la création de la chaîne neuve n'attend rien d'elle. La file de retrait
  applique la règle des époques du §3.12 : une image de l'ancienne chaîne encore nommée par un lot
  ouvert (chemin `direct`) n'est pas rendue avant que ce lot soit soumis ou jeté. Direct3D 12
  (redimensionner ou recréer la chaîne d'échange une fois les références aux tampons arrière
  rendues) et Metal (taille de la couche, drawables relâchés) : règles non relues aujourd'hui,
  lots `d3d12-L1` et `metal-L1` ; voie prudente : la même file de retrait, la même règle de
  rendu. **Ce que voit le joueur** pendant la recréation : la dernière image affichée. Aucune
  attente sur le chemin de l'image : en chemins `compose` et `copy`, l'image se rend dans
  l'image de sortie du moteur et sa présentation est sautée et comptée (compte des présentations
  sautées de la surface) tant que la chaîne neuve
  n'est pas prête ; en chemin `direct`, l'image dont l'acquisition tombe pendant la recréation
  est sautée au début de l'image, comme une image sans réserve (§3.10), sans rien prendre.

  **Rendre l'ancienne chaîne, toujours.** Le point de service la rend (F11) quand deux
  conditions sont remplies, et aucune ne dépend du compte des prises :
  1. **tous les usages soumis de ses images sont finis** : la valeur notée de la dernière
     soumission qui a employé chacune est atteinte. Vulkan : « tous les usages des images
     présentables prises de la chaîne doivent avoir fini de s'exécuter » avant sa destruction
     (VUID-vkDestroySwapchainKHR-swapchain-01282, lue le 2026-11-27) ;
  2. **ses sémaphores sont vidés, choisis au rendu de la chaîne, pas à sa recréation.** Chaque
     sémaphore de la chaîne porte deux notes que la frontière pose : « signal en attente »
     (acquisition faite, ou soumission qui le signale envoyée) et « attente soumise ». Ce sont
     des mots atomiques séquentiellement cohérents. Une note de soumission est écrite par
     `SubmitTask` après l'appel natif et **avant la fermeture du jeton d'époque** de son lot,
     comme la valeur soumise (§3.12 point 3, entrelacement « clôture d'une époque contre
     fermeture d'un jeton ») ; une note d'acquisition ou de présentation est écrite sur le fil de
     présentation **avant** qu'il remette l'ancienne chaîne à la file de retrait (marque, compteur
     de retraits, époque, dans cet ordre), et aucune acquisition ni présentation ne vise plus
     ensuite une chaîne retirée. Le point de service ne lit les notes qu'après avoir vu closes
     les époques de ce retrait : il voit donc toutes les notes écrites. Le choix se
     fait quand la règle des époques est résolue, donc quand **chaque lot qui nommait une image de
     la chaîne est soumis ou jeté** : sont à vider tous les sémaphores dont le signal est en attente
     et dont l'attente n'a pas été soumise, chacun une fois. Cela prend celui d'une image tenue
     jamais attendue, celui d'une image **prise par un lot jeté après la recréation** (chemin
     `direct`), et celui de fin de rendu d'une image perdue ; un sémaphore déjà attendu n'y est
     jamais, il n'est donc jamais attendu deux fois. La fiche de destruction d'un sémaphore n'exige
     que la fin des soumissions qui le nomment (VUID-vkDestroySemaphore-semaphore-05149, lue le
     2026-11-27), et ne dit rien d'un signal venu d'une acquisition, encore en attente : non
     vérifié, et la voie prudente est prise. La frontière soumet **un envoi vide qui n'attend que
     ces sémaphores** (aucun command buffer), sur la file qui présente, par le jeton de soumission
     (§3.11) ; quand sa valeur est atteinte, chaque sémaphore n'a plus aucune opération en
     attente, et il est détruit avec la chaîne. Rien à vider : pas d'envoi. Ces sémaphores ne sont
     jamais réemployés. Direct3D 12 et Metal n'ont pas de sémaphores de chaîne : seule la première
     condition s'y applique.

  **Après une perte de l'appareil**, la première condition n'arrive jamais et l'envoi vide est
  refusé, comme toute soumission : l'ancienne chaîne et ses sémaphores suivent alors la règle
  générale, gardés et rendus à la destruction de l'appareil (§10, entrelacement « perte de
  l'appareil contre rendu », et ce qui n'est pas fermé, point 1).

  **Coût** : au plus un envoi vide par chaîne rendue, et une comparaison de valeur par image au point de
  service ; sur le chemin de l'image, une écriture de note par sémaphore soumis, dans `SubmitTask`
  (compte d'opérations, non mesuré ; `bench/gpu-soumission` le chiffre), et rien d'autre. Essai
  `swapchain_always_recreates_and_old_chain_is_released` (backend de référence et Vulkan sous
  lavapipe : une image tenue jamais attendue, une image perdue, une image prise en chemin
  `direct` par un lot jeté après la recréation ; la chaîne
  neuve présente, aucune attente sur un worker de frame, l'ancienne chaîne et ses sémaphores
  sont rendus, aucune image comptée ne reste) ;
- **ce que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` demande, et ce que la couche offre** (l'ancien texte `001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4` (archive) : ses dix
  demandes, §13.6 de ce design-là). La politique (quand acquérir, quel mode, quelle heure
  viser) reste à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; la couche offre le moyen et en tient la sûreté :
  1. **acceptée : la surface passe d'un fil à l'autre.** `GpuSurface` est `Send`, et reste non
     `Sync`. Sous Apple, ce qui touche la couche d'affichage (sa création attachée à la vue, sa
     taille, son échelle, et le lien d'affichage) demande **le fil principal**, et la frontière
     prend un `MainThreadMarker` d'`objc2` (une valeur qui n'existe que sur le fil principal : « rend
     `None` si le fil courant n'est pas le fil principal », fiche docs.rs d'`objc2` 0.6.5, lue le
     2026-11-27 ; P154). Quels appels de la couche Apple l'exigent vraiment : non vérifié, lot
     `metal-L1`, et la voie prudente met sur le fil principal tous ceux-là. **Recréation en deux
     temps** : `resize_layer(extent, main)` sur le fil principal, puis `recreate` de la chaîne
     sur le fil de présentation (cycle de vie ci-dessus). Hors d'Apple : aucun marqueur.
     **Le marqueur dans l'API de `t3dd_gpu`** : `t3dd_gpu` ne nomme aucun type d'Apple. Il offre
     `MainThreadToken`, un type à lui, ni `Send` ni `Sync`, présent sur toutes les plateformes
     (DEC-117 : aucune option propre à une plateforme). `MainThreadToken::new()` rend `Some` sur
     le fil principal sous Apple (la réalisation Metal le demande à la frontière, qui pose la
     question à `objc2`), et toujours `Some` ailleurs. La frontière ne se fie pas à ce jeton :
     elle refait elle-même `MainThreadMarker::new()` à chaque appel concerné, et refuse par son
     nom (`gpu.not_main_thread`) s'il rend `None` ;

     **La poignée de fenêtre que reçoit la frontière Metal.** La frontière ne prend jamais une
     poignée brute : elle prend une `WindowHandle<'_>` empruntée de `raw-window-handle` 0.6.2,
     pour la seule durée de l'appel. Construire une telle poignée depuis une valeur brute est
     **marqué `unsafe` par la crate elle-même** (`pub unsafe fn borrow_raw(raw: RawWindowHandle)
     -> Self`), et la crate garantit que « tous les pointeurs de ce type sont valides, et non
     pendants, pour la durée de vie de la poignée » (fiche `WindowHandle` de docs.rs, lue le
     2026-11-27). Du code sûr ne peut donc pas lui donner un pointeur inventé. `t3dd_gpu` la tire
     du `SurfaceWindow` que la surface possède (`HasWindowHandle::window_handle()`), et une poignée
     « indisponible » rend `gpu.surface.window_unavailable`.
     - Sous macOS, seule la sorte AppKit est acceptée : un pointeur vers un `NSView`, que la crate
       dit accessible « seulement depuis le fil principal » (fiche `AppKitWindowHandle`, lue).
     - Sous iOS, iPadOS, tvOS et visionOS (ces deux derniers depuis l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive), DEC-252),
       seule la sorte UIKit est acceptée : un pointeur vers un `UIView`, même règle (fiche
       `UiKitWindowHandle`, lue), avec la même attache en sous-couche ; les quatre systèmes
       prennent le même code (`cfg` des systèmes d'Apple autres que macOS).
     - Toute autre sorte est refusée par son nom (`gpu.surface.window_kind_unsupported`, avec la
       sorte reçue), avant tout message.
     - **L'attache de la couche à la vue** se fait sur le fil principal (P154 ; `NSView` et `UIView`
       sont déclarées `@MainActor`, fiches lues le 2026-11-27), **par les liaisons sûres des deux
       bibliothèques de vues** : `objc2-app-kit` 0.3.2 sous AppKit (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 9) et
       `objc2-ui-kit` 0.3.2 sous UIKit (l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive) : `UIView` y est une classe réservée au fil
       principal, et `layer` y est une méthode sûre, source généré lu sur docs.rs le 2026-11-29).
       Avant tout autre message, la frontière vérifie la classe de la vue par une conversion typée,
       sûre (`downcast_ref` d'`objc2` vers `NSView` ou `UIView`) ; seule reste `unsafe` la
       conversion du pointeur de la poignée en référence (P169). Puis, **sans jamais toucher la couche de la vue reçue** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive),
       ligne 17 ; P170) :
       - **sous AppKit**, la frontière crée **sa propre vue fille**, qui héberge la couche de
         Metal. La procédure, sur le fil principal, une fois à la création de la surface :
         1. lire `bounds` de la vue reçue ; créer la vue fille (`NSView`, initialisée à ce
            cadre : sa taille de départ est celle de la vue reçue) ;
         2. sur cette vue neuve, dont `wantsLayer` vaut faux (« la valeur par défaut est faux »,
            fiche `NSView.wantsLayer`), poser `layer` à la `CAMetalLayer` **d'abord**, puis
            `wantsLayer` à vrai (« l'ordre est crucial », même fiche) ;
         3. poser son masque de redimensionnement à « largeur et hauteur variables » : AppKit
            la redimensionne avec la vue reçue (`autoresizingMask` et
            `resize(withOldSuperviewSize:)`, fiche lue), tant que la vue reçue garde
            `autoresizesSubviews` à vrai (sa valeur par défaut) ; comme la frontière ne le
            garantit pas, `resize_layer` repose aussi le cadre de la vue fille à celui de la vue
            reçue, sur le fil principal, à chaque changement de taille (rien par image), avec
            la taille en pixels de la couche (`drawableSize`) ; le cadre, l'échelle et la taille
            des images partent dans une seule transaction de Core Animation (`Host::fit`) ;
         4. l'ajouter par `addSubview(_:positioned:relativeTo:)` avec « en dessous » et sans vue
            de référence : elle passe **sous toutes les sous-vues déjà là** (« si l'autre vue
            est nulle, la vue est ajoutée en dessous de toutes ses nouvelles sœurs », fiche lue).
            Elle ne cache donc rien. Le test des clics rend la vue la plus profonde qui contient
            le point (`hitTest(_:)`, fiche lue) ; que, entre deux sœurs, il essaie d'abord celle
            posée au-dessus n'est pas écrit dans la fiche lue (non vérifié, §13.3) : l'essai
            `child_view_stays_under_existing_subviews` montre qu'aucun clic destiné à une autre
            vue ne lui arrive. Un clic sur une
            zone qu'elle seule couvre remonte à la vue reçue, qui devient son répondeur suivant
            (même fiche) : le comportement par défaut d'un répondeur est de passer l'événement
            le long de la chaîne (fiche `NSView`, lue) ;
         5. à la destruction de la surface, `removeFromSuperview()` (la vue mère la rend, fiche
            `addSubview`), sur le fil principal.

         **Coût** : une vue de plus dans la hiérarchie, créée une fois ; rien par image. Son
         effet sur la composition et sur la latence de présentation n'est écrit nulle part (non
         vérifié, §13.3) : `bench/gpu-presentation-copie` le mesure, vue fille contre couche
         posée sur la vue reçue dans un essai de comparaison. **Ce que voit l'éditeur** dans sa
         hiérarchie : une sous-vue de plus sous la vue reçue, la première de ses sous-vues
         (`subviews[0]`), à la taille de la vue. Cette voie couvre **la vue déjà adossée à une
         couche** : `winit` 0.30.13, la bibliothèque retenue par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, pose
         `wantsLayer` à vrai sur sa vue de contenu, sans lui donner de couche
         (`src/platform_impl/macos/window_delegate.rs`, code lu le 2026-11-27) : c'est une vue
         adossée, pas une vue qui héberge. La voie écartée, faire de la vue reçue elle-même la
         vue qui héberge la couche, ne marche que si `wantsLayer` est encore faux (ce n'est pas
         le cas avec `winit`), interdit ensuite toute sous-vue (même fiche), et prend la couche
         de la vue de la bibliothèque. La sous-couche posée sur la couche d'une vue adossée est
         écartée aussi : la fiche demande de ne pas toucher directement la couche d'une vue
         adossée ;
       - **sous UIKit**, `layer` est en lecture seule, jamais nul, et son délégué ne se change
         jamais (fiche `UIView.layer`) : la couche de Metal s'ajoute par `addSublayer(_:)`, et
         son cadre et son échelle se reposent à chaque `resize_layer`, **sans animation** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 11 : une sous-couche qu'aucune vue ne porte anime d'elle-même un changement de
         cadre, sur une durée par défaut non vérifiée (§13.3), pendant que la taille des images change tout de
         suite ; la frontière pose donc toute propriété animable de la couche qu'elle tient elle-même,
         cadre et échelle, sur les deux chemins, dans une transaction de Core Animation sans actions :
         `CATransaction::begin`, `setDisableActions(true)`, `commit`, sûres dans
         `objc2-quartz-core` 0.3.2, option `CATransaction` (fiche docs.rs, lue le 2026-11-29), qui
         n'ajoute aucun paquet : elle ne prend que l'option `NSString` d'`objc2-foundation`, déjà
         prise ; trois messages de classe par recadrage, hors image ; essai
         `layer_resize_closes_its_transaction`) ; elle est retirée de sa
         couche mère à la destruction de la surface.

       **Qui tient la vue fille** (l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 7). **La table du fil principal** de la
       frontière (demande 2, « où vit le lien »), sans marque : l'entrée de la surface y garde la
       vue fille (AppKit) ou la référence de la sous-couche à retirer (UIKit), créée à
       `create_surface`, recadrée par `resize_layer` et retirée à la destruction, tout sur le fil
       principal ; la surface ne tient que le rang et la génération de son entrée, et le drapeau
       « fini » qu'elle partage avec elle. `NSView` étant réservée au fil principal (P170), la tenir
       dans la surface, qui passe au fil de présentation, demanderait une marque `Send` sans règle
       d'Apple : elle n'est pas posée. **La surface garde la couche**, pour `nextDrawable` et la
       présentation depuis le fil de présentation (chemin sans lien), et c'est pourquoi **la
       marque `Send` de la couche (P177) reste** : `objc2-quartz-core` 0.3.2 marque
       `CAMetalLayer` ni `Send` ni `Sync` (fiche docs.rs, lue le 2026-11-28), alors qu'Apple la
       déclare `Sendable` (lu le 2026-11-27) ; la marque repose sur cette déclaration. La forme
       « rang et génération » ne s'en passerait qu'en faisant de chaque acquisition un aller-retour
       par le fil principal, avec `nextDrawable` qui y attend jusqu'à une seconde : un coût et une
       attente sur le chemin de chaque image, écartés. Avec le lien, l'image vient du délégué, sur
       le fil principal, et passe au fil de présentation par le puits, sous la marque de l'image
       (P177) ; depuis le 2026-12-29 (demande 182), le lien ne donne que l'heure, et l'image vient toujours de
       `nextDrawable` sur le fil de présentation (demande 2). Lâchée hors du fil principal, la surface lève son drapeau « fini » et demande sa fin
       à la file principale (`exec_async` de `dispatch2`, sans attente ; l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 10) :
       sa vue fille, sa dernière image visible et son lien, mis en pause par le délégué, vivent
       jusqu'au tour suivant de la file principale, sans attendre un autre appel (l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive)).

       `CAMetalLayer` est déclarée `Sendable` et n'est pas `@MainActor`. `nextDrawable` se fait
       dans une réserve de libération (P181), comme la fiche de `CAMetalLayer` le demande.
       **Limite dite** : sous AppKit, une vue reçue qui **héberge** déjà une couche posée par son
       propriétaire ne doit pas recevoir de sous-vue (fiche `NSView.wantsLayer`), et aucune API
       publique lue ne distingue une telle vue d'une vue adossée. `winit` 0.30.13 n'en fait pas
       (code lu, ci-dessus) ; une autre bibliothèque, ou une vue d'éditeur, pourrait en faire :
       non vérifié (§13.3). La limite est posée au mainteneur par la **question 11 du §13.4**.
       Essais
       `apple_layer_calls_need_the_main_thread`, `metal_child_view_hosts_the_layer`,
       `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews` (une
       sous-vue posée avant la surface reste visible et reçoit ses clics) ;
  2. **acceptée : le lien d'affichage de Metal** (macOS 14, iOS 17 ; fiche `CAMetalDisplayLink`
     d'Apple, relue le 2026-11-28, l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1). La couche le crée sur la couche de la
     surface (`init(metalLayer:)`), le pose sur la boucle du fil principal dans les modes
     communs (`add(to:forMode:)`), règle sa latence (le nombre d'images en vol : « les seules
     valeurs admises sont 1.0 et 2.0 », fiche `preferredFrameLatency`, lue ; P155) et sa plage de
     cadences (`preferredFrameRateRange`), le met en pause (`isPaused`), et livre chaque mise à
     jour (l'image donnée, l'heure visée, l'heure de présentation visée) à un **puits** que la
     présentation donne : une case atomique d'une image. Le lien livre par un **délégué**, pas par
     un bloc (fiche lue : `metalDisplayLink(_:needsUpdate:)`), et ne le retient pas (propriété
     `delegate` faible, fiche lue) ; le délégué est créé une fois avec le lien (P156). `acquire`
     rend alors l'image du lien quand il sert, sans attente. **Une image donnée par le lien et non
     présentée** suit la table ci-dessus (tenue, reprise à la mise à jour suivante) ; ce que Metal
     en ferait autrement n'est pas vérifié (P157, lot `metal-L1`). Sans lien : la présentation à
     une heure, ou après une durée minimale, que Metal offre au command buffer (non relue, P158).
     **Jamais une présentation à une heure tant qu'un lien sert la surface** (l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive),
     ligne 2) : la fiche de `metalDisplayLink(_:needsUpdate:)`
     (https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:),
     lue le 2026-11-28) dit, en avertissement : « employer, à la place de `present()`, des méthodes
     qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec
     un `CAMetalDisplayLink` ». Elle ne dit pas si la règle vaut aussi pour une image prise par
     `nextDrawable` sur une couche qui a un lien, ni pour la présentation après une durée minimale
     (non vérifié, §13.3) : voie prudente, **la frontière refuse toute heure visée et toute durée
     minimale tant que la surface a un lien vivant**, quelle que soit l'origine de l'image. Le
     refus se fait dans `present` (F21), **avant tout appel natif** : la surface sait si elle a un
     lien (un booléen qu'elle tient, posé par `display_link`, baissé à la fin du lien), et une
     image refusée est **tenue** (table ci-dessus), jamais perdue. Code
     `gpu.surface.target_time_with_link`. Coût : une comparaison par présentation. Du code sûr ne
     peut donc pas provoquer cette assertion. Essai `display_link_image_is_never_presented_at_a_time`
     (P158). Ignorer l'heure et présenter tout de suite (la règle de la demande 5 là où rien ne
     porte l'heure) est écarté ici : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ne passe jamais d'heure avec le lien, donc
     une heure reçue est une faute, qui se voit à son nom au lieu d'être cachée.
     Coût : sur le fil principal, une écriture de case et un réveil par rafraîchissement de
     l'écran tant que le lien n'est pas en pause ; rien sur un worker de frame ; non mesuré,
     `bench/pacing` le chiffre.

     **Précision du 2026-12-29 (demande 182) : le lien est celui de la vue, et l'image vient de la couche.** Elle
     remplace, ci-dessus, le lien d'affichage de Metal et l'image qu'il donne. Tout le reste vaut.

     - **La faute.** `t3dd-editor --self-test` s'arrêtait en six secondes. Metal lève une exception :
       « `-nextDrawable` should not be called when using CAMetalDisplayLink ». Rust ne peut pas l'attraper,
       et le programme finit. L'image de secours d'un signal manqué passait par `nextDrawable`, le lien
       toujours attaché.
     - **La règle.** La fiche d'Apple `CAMetalDisplayLink` ne l'écrit pas (relue le 2026-12-29,
       https://developer.apple.com/documentation/quartzcore/cametaldisplaylink). Un petit essai l'a montrée
       (Apple M2 Max, macOS 27.2.1). `nextDrawable` est refusé dès que le lien existe : posé sur aucune
       boucle, en pause, ou retiré de sa boucle. Il l'est aussi quand le lien est lâché sans
       `invalidate()`. Seul `invalidate()` rend la couche, tout de suite.
     - **D'autres projets l'ont vue.** UTM a la même exception au démarrage et a retiré ce lien
       (https://github.com/utmapp/UTM/issues/8204). Zed l'a pris (https://github.com/zed-industries/zed/pull/65472),
       puis l'a remplacé par `CADisplayLink` : trop d'images d'avance, et une fenêtre figée après un
       changement d'écran (https://github.com/zed-industries/zed/pull/67486). Aucun code n'en est copié.
     - **La forme prise** : `CADisplayLink`, celui de la vue fille
       (`NSView.displayLink(target:selector:)`, macOS 14 ;
       https://developer.apple.com/documentation/quartzcore/cadisplaylink), et celui de la classe sous iOS.
       Il dit quand l'écran se rafraîchit, et ne donne pas d'image. `acquire` prend toujours l'image par
       `nextDrawable`. Une image part donc sans signal, sans toucher au lien, même quand le fil principal
       est occupé. Le système suit l'écran de la vue.
     - **La forme écartée** : garder le lien de Metal, l'invalider quand le signal manque, puis le refaire.
       L'invalidation demande le fil principal. S'il est occupé, la fenêtre reste figée. Il faudrait
       aussi refaire le lien sans cesse pour savoir si le signal revient.
     - **La faute est impossible par construction.** Le `Cargo.toml` de la racine ne prend plus l'option
       `CAMetalDisplayLink` d'`objc2-quartz-core` : aucune crate ne peut nommer cette classe. Aucun appelant
       n'a plus de règle à suivre : `GpuSurface::follow_link` est retiré.
     - **La latence**, sur le même essai, du signal à l'écran (médiane, 120 Hz) : 41,6 ms avec le lien de
       Metal, 41,6 ms avec le lien de la vue et trois images, 33,3 ms avec deux. L'essai n'est pas un banc :
       `bench/pacing` publiera le chiffre.
     - **L'attente.** `nextDrawable` attend une image libre : 8,3 ms en médiane, 46 ms au plus dans l'essai,
       une seconde au pire (P177). Elle est sur le fil de présentation, jamais sur le fil principal.
     - **Les heures.** L'échéance de rendu est `targetTimestamp`, plus une période quand la latence est 2.
       L'heure d'affichage estimée est une période après. La vraie heure vient de l'écran, une ou deux
       périodes plus tard dans l'essai ; `presented_times` la donne. La latence reste 1 ou 2 images (P155) :
       elle ne règle plus que ces heures.
     - **Une vue cachée, ou dans aucune fenêtre, n'a pas de signal** (fiche de `displayLink(target:selector:)`).
       Le signal revient dès que la fenêtre se montre. Une fenêtre couverte garde son signal.
     - **Refaire le lien** : `DisplayLinkControl::renew(main)` fait un lien neuf sur la même vue, avec la
       même cible, la même cadence et la même pause, puis invalide l'ancien. Il sert quand un écran a dormi
       ou a été rebranché : le lien peut rester sur l'écran d'avant
       (https://github.com/zed-industries/zed/pull/67878).
     - **Comptes.** `link_replaced` compte une mise à jour remplacée avant qu'une image soit prise pour elle. Une image tenue, redonnée, prend elle aussi la mise à jour la plus récente et son heure.
     - Essais `a_layer_gives_its_images_while_its_link_lives` (vraie couche, vrai lien, sans fenêtre) et
       `a_link_made_anew_gives_its_updates_again`.

