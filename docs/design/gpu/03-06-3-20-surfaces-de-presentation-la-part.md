# gpu — 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15)
Index : [gpu.md](../gpu.md)

### 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15)

`GpuSurface` est l'objet natif d'affichage (couche Metal, chaîne d'images Vulkan, chaîne
d'échange DXGI), créé à partir d'une **fenêtre que la surface garde en vie** (ci-dessous), ou à
partir des images d'un runtime XR ou du compositeur de visionOS (vues au pluriel, T-XR-1,
T-XR-2). La **politique** (mode, rythme, images en vol, limiteur, HDR choisi) est à
`presentation.md`.

**La surface ne peut pas survivre à sa fenêtre, par construction.** `create_surface` ne prend
pas des poignées empruntées : il prend un objet `SurfaceWindow` (un trait objet qui donne les
poignées de fenêtre et d'écran de `raw-window-handle` 0.6), **possédé par la surface** tant
qu'elle vit. `presentation.md` y met sa fenêtre, ou un objet de sa fenêtre qui la garde en
vie (demande au §13.6). La fenêtre native ne peut donc être détruite qu'après la surface : ce
n'est plus un contrat écrit, c'est la possession, que le compilateur vérifie. Les poignées
natives ne sont lues par la frontière que pendant les appels où l'objet est prêté. **Ce que la
possession ne couvre pas** : un système qui retire lui-même la fenêtre native (Android, quand
l'application passe en arrière-plan ; `raw-window-handle` rend alors une poignée
« indisponible »). Dans ce cas la surface est **détruite** par `presentation.md` dès l'avis du
système, avant de rendre la main, et **recréée** quand la fenêtre revient ; un appel sur une
surface dont la poignée est indisponible est refusé (`gpu.surface.window_unavailable`), jamais
exécuté.

La couche offre :

- les formats, espaces de couleur (SDR, scRGB ou EDR, PQ, HLG) et modes que l'API annonce ;
  **les métadonnées HDR suivent l'espace** (amendement 8, ligne 11) : `configure` qui change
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
  à part, au dernier moment, sur le fil que `presentation.md` choisit. Trois chemins, choisis
  par `gpu.surface.final_copy` :
  - `compose` : une **passe de rendu** dont l'image acquise est la cible, qui lit l'image de
    sortie et applique la passe finale que `presentation.md` décrit (tonalité, espace,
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

  **Ce qui vient du moteur étudié, et ce qui est ajouté.** Rendre dans une image intermédiaire
  puis la copier dans l'image de la chaîne au dernier moment est ce que fait le backend Vulkan
  du moteur étudié par défaut (`rhi.md` §6, « Vulkan : présentation ») : la technique est
  reprise en le disant. Ce design la **généralise à Metal**, où l'acquisition attend et où ce
  moteur acquiert l'image sur le fil qui encode (CL-5), y ajoute la passe finale composée au
  lieu d'une simple copie, et choisit le chemin par mesure ;
- les **horodatages** de présentation que l'API rapporte (Metal : heure de présentation d'une
  image ; DXGI : statistiques d'images et objet d'attente ; Vulkan : identifiants et attente de
  présentation, horloge de présentation quand les extensions sont lues), ramenés à l'horloge
  monotone du moteur : `presentation.md` en fait son `PresentationClock` (`frame.md`) ;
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
  que `presentation.md` déclare à l'ordonnanceur (§13.6), entre deux présentations, jamais sur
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
- **ce que `presentation.md` demande, et ce que la couche offre** (amendement 1 : ses dix
  demandes, §13.6 de ce design-là). La politique (quand acquérir, quel mode, quelle heure
  viser) reste à `presentation.md` ; la couche offre le moyen et en tient la sûreté :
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
     - Sous iOS, iPadOS, tvOS et visionOS (ces deux derniers depuis l'amendement 7, DEC-252),
       seule la sorte UIKit est acceptée : un pointeur vers un `UIView`, même règle (fiche
       `UiKitWindowHandle`, lue), avec la même attache en sous-couche ; les quatre systèmes
       prennent le même code (`cfg` des systèmes d'Apple autres que macOS).
     - Toute autre sorte est refusée par son nom (`gpu.surface.window_kind_unsupported`, avec la
       sorte reçue), avant tout message.
     - **L'attache de la couche à la vue** se fait sur le fil principal (P154 ; `NSView` et `UIView`
       sont déclarées `@MainActor`, fiches lues le 2026-11-27), **par les liaisons sûres des deux
       bibliothèques de vues** : `objc2-app-kit` 0.3.2 sous AppKit (amendement 5, ligne 9) et
       `objc2-ui-kit` 0.3.2 sous UIKit (amendement 7 : `UIView` y est une classe réservée au fil
       principal, et `layer` y est une méthode sûre, source généré lu sur docs.rs le 2026-11-29).
       Avant tout autre message, la frontière vérifie la classe de la vue par une conversion typée,
       sûre (`downcast_ref` d'`objc2` vers `NSView` ou `UIView`) ; seule reste `unsafe` la
       conversion du pointeur de la poignée en référence (P169). Puis, **sans jamais toucher la couche de la vue reçue** (amendement 2,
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
            la taille en pixels de la couche (`drawableSize`) ;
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
         couche** : `winit` 0.30.13, la bibliothèque retenue par `presentation.md`, pose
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
         son cadre et son échelle se reposent à chaque `resize_layer`, **sans animation** (amendement
         8, ligne 11 : une sous-couche qu'aucune vue ne porte anime d'elle-même un changement de
         cadre, sur une durée par défaut non vérifiée (§13.3), pendant que la taille des images change tout de
         suite ; la frontière pose donc toute propriété animable de la couche qu'elle tient elle-même,
         cadre et échelle, sur les deux chemins, dans une transaction de Core Animation sans actions :
         `CATransaction::begin`, `setDisableActions(true)`, `commit`, sûres dans
         `objc2-quartz-core` 0.3.2, option `CATransaction` (fiche docs.rs, lue le 2026-11-29), qui
         n'ajoute aucun paquet : elle ne prend que l'option `NSString` d'`objc2-foundation`, déjà
         prise ; trois messages de classe par recadrage, hors image ; essai
         `layer_resize_closes_its_transaction`) ; elle est retirée de sa
         couche mère à la destruction de la surface.

       **Qui tient la vue fille** (amendement 3, ligne 7). **La table du fil principal** de la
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
       (P177). Lâchée hors du fil principal, la surface lève son drapeau « fini » et demande sa fin
       à la file principale (`exec_async` de `dispatch2`, sans attente ; amendement 5, ligne 10) :
       sa vue fille, sa dernière image visible et son lien, mis en pause par le délégué, vivent
       jusqu'au tour suivant de la file principale, sans attendre un autre appel (amendement 7).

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
     d'Apple, relue le 2026-11-28, amendement 3, ligne 1). La couche le crée sur la couche de la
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
     **Jamais une présentation à une heure tant qu'un lien sert la surface** (amendement 4,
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
     porte l'heure) est écarté ici : `presentation.md` ne passe jamais d'heure avec le lien, donc
     une heure reçue est une faute, qui se voit à son nom au lieu d'être cachée.
     Coût : sur le fil principal, une écriture de case et un réveil par rafraîchissement de
     l'écran tant que le lien n'est pas en pause ; rien sur un worker de frame ; non mesuré,
     `bench/pacing` le chiffre.

     **Régler le lien sans prêter la surface** (demande de `presentation.md`, dépendance ferme de
     son lot `presentation-L2` ; amendement 3, ligne 1). Sans cela, chaque pause, reprise,
     bascule de latence ou changement de plage en jeu prêterait la surface au fil principal, et
     l'image en cours attendrait son retour : une image perdue par réglage. `display_link` rend
     donc, en plus, un **`DisplayLinkControl`**, qui tient **le lien, pas la surface**, et offre
     `set_paused`, `set_latency` et `set_rate_range`.
     - **Où vit le lien.** Ni dans la surface ni dans le contrôle : dans **la table du fil
       principal** de la frontière, un `thread_local!` de la bibliothèque standard (chaque fil a
       la sienne ; la frontière ne touche la table qu'après que `MainThreadMarker::new()` a rendu
       `Some`, donc ne lit jamais que celle du fil principal). Une entrée par surface d'une fenêtre
       (demande 1, « qui tient la vue fille ») : sa vue fille ou sa sous-couche, son lien s'il en
       a un et son délégué (une classe à nous, réservée au fil principal, §10), la génération du
       lien, et le drapeau « fini » partagé avec la surface. Le contrôle ne tient que **le rang de
       l'entrée et la génération de son lien** : deux entiers, donc `Send` et `Sync` par ses
       champs, **sans aucune marque posée par nous** (la recherche d'une voie sans `unsafe` est au
       §10, « Le contrôle du lien d'affichage, sans marque »). Deux surfaces ont deux entrées, et
       rien d'autre n'est partagé entre elles. Le délégué ne touche jamais la table : aucun
       emprunt de la table ne s'imbrique dans un autre.
     - **Sur quel fil.** Chaque réglage se fait **sur le fil principal**, avec le `MainThreadToken`
       de `t3dd_gpu` ; la frontière refait sa vérification par `objc2` et refuse ailleurs par
       `gpu.not_main_thread` (P154). Les fiches lues le 2026-11-28 (`CAMetalDisplayLink`,
       `isPaused`, `preferredFrameLatency`, `preferredFrameRateRange`, `add(to:forMode:)`, et
       celle de `CADisplayLink`) ne disent rien des fils, et la classe n'est déclarée ni
       `@MainActor` ni `Sendable` : qu'un réglage hors du fil principal soit permis est **non
       vérifié** (§13.3), et la voie prudente, le fil principal, où le lien est posé, vaut.
     - **Les bornes** (P155). La latence est 1 ou 2 images (`APPLE_LINK_LATENCY_FRAMES`, imposée
       par l'API, §9), toute autre valeur refusée par `gpu.surface.link_out_of_bounds`. La plage
       n'a pas de bornes écrites dans les fiches lues (`preferredFrameRateRange`,
       `CAFrameRateRange`, son initialiseur) : la frontière refuse par le même code une plage dont
       une valeur n'est pas un nombre fini positif, dont le minimum dépasse le maximum, ou dont la
       cadence préférée sort de la plage (voie prudente, non vérifiée). Les mêmes contrôles valent
       pour la description donnée à `display_link`.
     - **La fin du contrôle.** Le lien finit avec sa surface (hors la faute dite plus bas). La
       surface d'une fenêtre se détruit sous Apple **sur le fil principal**, ce que le retrait de
       la vue fille exige déjà (étape 5 ci-dessus) et ce que `presentation.md` fait (la surface
       prêtée au fil principal n'est pas rendue, et ce fil la détruit) : la destruction
       **invalide le lien** (`invalidate()`, « le retire de toutes les boucles, pour tous les
       modes », fiche lue), lâche le délégué, retire la vue fille (ou la sous-couche) et rend
       l'entrée ; la génération du lien avance. Tout appel d'un contrôle ensuite est refusé par
       son nom (`gpu.surface.link_ended`), sans aucun message. Un second appel de `display_link`
       sur la même surface finit de même le premier lien (ses contrôles sont refusés ensuite)
       avant d'en créer un neuf. `recreate` et `resize_layer` ne touchent pas le lien : il est
       posé sur la couche, que la surface garde, et le contrôle reste valide. **Une surface lâchée
       hors du fil principal** (une faute de l'appelant, que le protocole de `presentation.md` ne
       fait pas) ne peut envoyer aucun message au lien ni à la vue : elle lève le drapeau « fini »
       de son entrée (une écriture atomique) ; dès lors le délégué ne livre plus rien, et le
       premier appel de la frontière sur le fil principal qui suit (un réglage, `display_link`,
       `create_surface`, `resize_layer`) finit d'abord les entrées dont le drapeau est levé : lien
       invalidé, vue fille retirée, entrée rendue. **Ce balayage ne dépend plus d'un appel qui peut ne
       jamais venir** (amendement 5, ligne 10) : (1) le délégué qui voit le drapeau levé met
       lui-même son lien en pause (`setPaused(true)`, sûr dans `objc2-quartz-core`, sur le fil où
       il est appelé) : plus aucun réveil du fil principal ; (2) `Drop`, hors du fil principal,
       demande le balayage à la file principale par `DispatchQueue::main().exec_async(..)` de
       `dispatch2` 0.3.1, sûr et sans attente (son source, `queue.rs`, lu le 2026-11-28 : une
       fermeture `Send + 'static` mise en boîte, une allocation à la fin d'une surface, hors image),
       qui ne porte que le rang et la génération de l'entrée ; le balayage refait sa vérification
       du fil. Ce qui reste en vie d'ici là : la vue fille et sa couche, dont **la dernière image
       reste visible** dans la zone de la vue reçue, et le lien en pause, jusqu'au tour suivant où
       la boucle principale sert la file principale. Apple : l'application exécute les blocs de
       la file principale par « `dispatchMain()` », par « `UIApplicationMain` (iOS) ou
       `NSApplicationMain` (macOS) », ou par « une `CFRunLoop` sur le fil principal », une seule des
       trois (fiche `DispatchQueue.main`, lue le 2026-11-28) ; la boucle de la fenêtre de
       `presentation.md` en est une. Si la file n'est jamais servie (un outil sans boucle sur le fil
       principal), tout reste jusqu'à la fin du processus, le lien en pause, rien par image ; qu'une
       couche garde son dernier contenu : non vérifié ; qu'un message
       `setPaused` soit permis pendant l'appel du délégué : non vérifié. Essai
       `surface_dropped_off_main_thread_ends_without_a_later_call`.
     - **Le puits** (amendement 8, ligne 1, qui remplace le canal borné de la bibliothèque
       standard) est une `ArrayQueue` d'**une place** de `crossbeam-queue` 0.3.14 (déjà une
       dépendance de la frontière), créée une fois par `display_link`, hors image, partagée par le
       délégué et la surface. **L'image la plus récente gagne** : le délégué y met l'image et ses
       deux heures par `force_push`, qui, la place prise, **remplace l'image d'avant et la rend**
       (« si la file est pleine, le plus ancien élément est remplacé et rendu », fiche docs.rs de
       `ArrayQueue::force_push`, lue le 2026-11-29) ; l'image d'avant, dont l'échéance est passée,
       est lâchée sans présentation sur le fil principal, dans la réserve de libération du délégué
       (P181), et comptée (`link_replaced`, ci-dessous ; ce que Metal fait d'une image lâchée : P157,
       non vérifiée, comme avant). La surface la prend par `pop` : aucun des deux n'attend jamais.
       **Ce que le joueur y gagne** : quand le fil de présentation a une mise à jour de retard (un
       pic de travail), il trouve la mise à jour N+1 et rend pour l'échéance qui vient, au lieu de
       la mise à jour N, déjà passée, qui gardait l'image une période d'écran de plus et jetait la
       neuve ; **une image de latence de moins à chaque retard**, aucune de plus ailleurs. Avant,
       avec le canal : la neuve refusée, l'ancienne gardée (le contraire du but du lien). Ni
       allocation (la place est réservée à la création, « elle alloue un tampon de capacité fixe à
       sa construction », fiche docs.rs lue), ni verrou (`force_push` est une boucle de
       comparaisons-échanges, source de la crate 0.3.14 lu dans le cache le 2026-11-29 : un fait du
       code, pas un contrat). Coût sur le fil principal, par mise à jour : une comparaison-échange
       (le canal en faisait autant) et, place prise, la libération de l'image remplacée (un
       message), que le canal payait aussi pour l'image refusée : **le même coût**, pour la latence
       la plus basse. Sur le fil de présentation : un `pop` par tour, au lieu d'un `try_recv`.
       L'image passe du fil principal au fil de présentation sous la marque `Send` de l'image
       (P177) ; `ArrayQueue` est `Sync` pour des éléments `Send` (P189). Vulkan et Direct3D 12
       n'ont pas de lien qui livre des images : sous eux, la règle « la plus récente gagne » est
       celle du mode de présentation sans attente que `presentation.md` choisit. Essai
       `late_present_thread_takes_the_newest_link_update` : deux mises à jour livrées sans lecture,
       la surface rend la seconde, la première est comptée lâchée.
     - **Le délégué**, à chaque mise à jour, ne fait que ceci, dans une réserve de libération à
       lui (P181) : lire le drapeau « fini » (s'il est levé, rien d'autre) ; prendre l'image et les
       deux heures de la mise à jour ; les mettre au puits par `force_push`, et, si une image
       d'avant y attendait, la lâcher et la compter (amendement 8, ligne 1) ; puis **réveiller le
       fil de présentation** (ci-dessous). Aucune
       allocation, aucun verrou, aucun accès à la table (P189). Essai
       `display_link_delegate_allocates_nothing` (binaire d'essai de la surface, sous `--ignored`).
     - **Le réveil du fil de présentation** (amendement 4, ligne 1 ; demande de `presentation.md`,
       dépendance ferme de `presentation-L2`). Le signal de l'écran **est** le réveil du fil de
       présentation : sans lui, ce fil dormirait jusqu'à sa borne. `display_link` reçoit donc de
       l'appelant un **`DisplayLinkSink`**, un type à nous, concret, `Send + Sync`, qui ne porte
       que **le fil à réveiller** (`std::thread::Thread`, la poignée de la bibliothèque standard).
       - **Ce que fait le délégué** : après son dépôt, que l'image ait trouvé la place libre ou
         remplacé une image d'avant (amendement 8, ligne 1), il appelle `unpark()` sur ce fil, sur le fil où le système
         l'appelle (le fil principal, où le lien est posé ; P189). L'appelant n'exécute **aucun
         code à lui** sur le fil principal : le réveil est celui de la bibliothèque standard, qui,
         sous Apple, fait un échange atomique, et un signal du sémaphore de `libdispatch` seulement
         si le fil dort, sans allocation ni verrou (code source de la bibliothèque standard,
         `library/std/src/sys/sync/thread_parking/darwin.rs`, lu le 2026-11-28 : un fait du code,
         pas un contrat). Une forme plus ouverte, un objet de l'appelant appelé à chaque image, est
         écartée : la frontière ne pourrait pas tenir « rien qui alloue, rien qui verrouille, rien
         qui attende » pour du code qu'elle ne connaît pas.
       - **Comment l'image et ses heures arrivent** : par le puits, que lit
         **`GpuSurface::link_update()`** sur le fil de présentation. Elle prend la mise à jour la
         plus récente par `pop` (la seule que le puits garde, amendement 8, ligne 1), garde son
         image dans la surface, **tenue**, et rend ses deux
         heures (`LinkUpdate` : l'échéance de rendu, `targetTimestamp`, « quand l'application doit
         avoir fini de rendre », et l'heure d'affichage estimée, `targetPresentationTimestamp`,
         « l'heure que le système estime jusqu'à l'affichage de l'image suivante », fiche
         `CAMetalDisplayLink.Update`, lue le 2026-11-28), ramenées à l'horloge monotone du moteur
         comme les heures de présentation (leur base de temps n'est pas écrite dans la fiche : non
         vérifié, lot `metal-L1`). `acquire` rend ensuite l'image tenue, sans attente. Une image
         tenue que remplace une mise à jour plus récente est lâchée sans présentation et comptée
         (P157, non vérifiée), comme une image remplacée dans le puits (`link_replaced`, un seul
         compte pour les deux). **Les images présentées se lisent une fois par tour** (amendement
         8, ligne 2) : un tour commence à `link_update` (avec un lien) ou à `acquire` (sans lien,
         ou avec un lien quand `link_update` n'a pas été appelé depuis le dernier `acquire`) ; ce
         premier appel lit les images revenues et l'heure de chaque image gardée (P149) ; les
         autres appels du tour (`acquire` après `link_update`, `present`) ne les relisent pas.
         Avant : deux ou trois lectures par image (`link_update`, `acquire` et `present`), chacune
         un message `presentedTime` par image gardée, à quelques microsecondes d'écart, sans rien
         apprendre de neuf. Ce qui ne change pas : quand une image gardée est lâchée (à sa lecture,
         ou à la borne de la couche), et que `nextDrawable` vient après la lecture du tour. Ce qui
         change : une image revenue entre l'acquisition et la présentation entre dans l'historique
         au début du tour suivant, quand le rythme de l'image suivante se décide, au lieu de quelques
         microsecondes plus tôt. Coût : un booléen de la surface par appel ; **un message par image
         gardée et par image économisé une ou deux fois**. Vulkan et Direct3D 12 suivent la même
         règle pour leurs heures (les statistiques de DXGI, l'attente de présentation de Vulkan) :
         une lecture par tour. Essai `presented_times_read_once_per_turn` (un compte de lectures).
       - **L'entrelacement : aucun réveil n'est perdu.** Le délégué fait (1) `force_push`, puis (2)
         `unpark`. Le fil de présentation tourne en boucle : (a) `link_update()`, (b) ses autres
         sources, (c) `park_timeout` jusqu'à sa borne, puis de nouveau (a). Si (1) et (2) tombent
         entre (a) et (c), le jeton posé par (2) fait revenir (c) tout de suite ; s'ils tombent
         pendant (c), (2) le réveille ; s'ils tombent avant (a), (a) voit l'image. La bibliothèque
         standard le garantit : « `unpark` suivi de `park` fait revenir le second appel tout de
         suite », et « les appels à `unpark` se synchronisent avec les appels à `park` » (ce qui est
         écrit avant `unpark` est vu après `park`), fiche `std::thread::park`, lue le 2026-11-28. Un
         retour sans jeton (« fallacieux », même fiche) ne coûte qu'un tour de boucle. **La règle
         que l'appelant tient** (même fiche : un jeton peut être pris par un autre `park` du même
         fil) : chaque `park` du fil de présentation, son attente précise comprise, est dans une
         boucle qui relit le puits à chaque retour.
       - **Comparé à un fil de présentation qui attendrait sur un canal borné à la place du puits**
         (`recv_timeout`) : un fil qui attend s'inscrit dans le canal sous son verrou, et chaque envoi
         du délégué prendrait alors ce verrou, sur le fil principal, à chaque image (`SyncWaker::notify`, code
         source lu) ; et le fil de présentation ne pourrait plus attendre ses autres sources (les
         avis « image soumise », les demandes) dans la même attente. Le réveil par `unpark` ne prend
         aucun verrou et garde une seule attente : **retenu**, parce qu'il n'ajoute rien entre le
         signal de l'écran et le réveil, ni contention, ni second mécanisme (DEC-080). Non mesuré :
         le retard de réveil et sa régularité sont relevés par `bench/pacing` (le banc de C-6 de
         `presentation.md`, où son B4 est fondu).
       - **Coût par image** : sur le fil principal, un échange atomique, et un signal du sémaphore
         quand le fil de présentation dort ; sur le fil de présentation, un `pop` du puits par tour
         de boucle (amendement 8). Aucune allocation. Essais : `display_link_delegate_allocates_nothing` (le réveil
         compris) et `display_link_wakes_the_present_thread` : le fil d'essai tourne dans la
         boucle « `link_update`, se garer **sans délai** » et en sort avec la mise à jour ; un
         réveil perdu le laisserait garé, et un garde-fou de l'essai, qui n'est pas la mesure, le
         fait alors échouer par son nom.
     - **Coût.** Par réglage, sur le fil principal : la vérification du fil, un emprunt de la
       table, une comparaison de génération et **un message au lien** ; aucune allocation ; et, au
       début de chaque appel de la frontière sur le fil principal, une lecture atomique du drapeau
       « fini » par entrée de la table (une entrée par surface d'une fenêtre). **Rien par image**
       sur les fils de l'image ; sur le fil principal, par mise à jour du lien, le corps du
       délégué ci-dessus. Par surface : une entrée de la table (elle grandit hors image) et, avec
       un lien, le puits (une place, amendement 8). Gain : aucun prêt de la surface pour régler le lien, aucune
       image retenue à une bascule ; non mesuré, `bench/pacing` (le banc de C-6 de `presentation.md`).
     - **Lot** : la seconde partie de `metal-pont-L1`, dans `surface.rs` avec `display_link` (le
       contrôle tient dans la frontière : il ne nomme que la table et le lien) ; le type public
       de `t3dd_gpu` vient avec `gpu-L4` (bloqué, `gpu.path_blocked`, hors de Metal), et la
       réalisation Metal le branche dans `metal-L1`. Essais dans le binaire d'essai de la surface
       (§12) : `display_link_control_refuses_values_out_of_bounds`,
       `display_link_delegate_allocates_nothing` (sous `--ignored`),
       `display_link_wakes_the_present_thread`, `display_link_image_is_never_presented_at_a_time`
       (amendement 4),
       `display_link_control_ends_with_its_surface`,
       `display_link_control_survives_recreate`, `surface_dropped_off_main_thread_is_swept` ;
       et deux essais de compilation, `display_link_control_is_send_and_sync` et
       `display_link_control_needs_the_main_thread` ;
  3. **acceptée : DXGI.**
     - L'objet d'attente de latence est offert à une attente **bornée** du fil de présentation
       (`wait_frame_latency(timeout)`, jamais sur un worker de frame : `gpu.wait_in_frame`), et
       la latence maximale est réglée à k (P159).
     - La présentation peut se faire avec un intervalle et la déchirure permise, quand la chaîne
       a été créée pour cela et que le système le porte (P160).
     - Les statistiques d'images nourrissent `presented_times` (P149).
     - Le statut « occultée » d'une présentation est remonté dans les comptes de la surface.
     - La **chaîne d'échange de composition** de Windows 11 est une option de la surface, à
       heure cible. Elle est écrite et non vérifiée (P161, lot `d3d12-L4`) ; bloquée là où le
       système ne la porte pas.
     - Les luminances et l'identité de la sortie sont lues avec l'adaptateur (F1, P135).
     - Règles DXGI non relues aujourd'hui, lots `d3d12-L1` et `d3d12-L4` ;
  4. **acceptée : Vulkan.** La couche lit et emploie, quand l'appareil les porte (règles non
     relues aujourd'hui, lot `vulkan-L4`) :
     - l'identifiant et l'attente bornée d'une présentation (`present_id2`, `present_wait2`) :
       les identifiants viennent de la frontière, croissants (P162) ; l'attente se fait sur le
       fil de présentation ; et le statut « remplacée sans être montrée » ;
     - les heures de présentation : heure cible par présentation, heures passées, genre et durée
       du rafraîchissement (`present_timing`, P163) ;
     - le mode FIFO « le plus récent prêt », parmi les modes que la surface annonce (P111) ;
     - la maintenance des chaînes : changer de mode sans recréer, parmi les modes déclarés à la
       création (P164) ;
     - les métadonnées HDR, déjà écrites (P112).

     **Rendre une image prise sans la présenter** est écrit et non vérifié (P165) : l'état
     « tenue » reste la règle générale tant que `vulkan-L4` n'a pas lu cette règle, puis la
     remplace là où l'extension est lue ;
  5. **acceptée : `present` à une heure visée.**
     - `present` accepte une heure visée facultative. Elle est traduite par API : heures de
       présentation de Vulkan, présentation à une heure de Metal, chaîne de composition de
       DXGI. Là où rien ne la porte, elle est ignorée, et l'heure rapportée est dite
       « estimée ».
     - Il rend un `PresentTicket` rattaché au numéro de l'image du moteur.
     - `presented_times` dit, pour chaque image, `Displayed`, `Replaced` ou `Estimated`.
     - Coût : une valeur de plus par présentation ; non mesuré, `bench/pacing` ;
  6. **acceptée : F31 étendue.** Outre les marqueurs : le sommeil de l'outil du fabricant (« a-t-on
     attendu ? »), son mode et sa hausse de fréquence, et son rapport, pour les outils de NVIDIA et
     d'AMD (extensions de Vulkan, bibliothèques de Direct3D 12 chargées si présentes, DEC-156). Le
     sommeil bloque le fil qui l'appelle : il est **refusé sur un worker de frame**
     (`gpu.wait_in_frame`), et `presentation.md` choisit son fil. Règles non vérifiées (P109,
     lot du module de `presentation.md` qui les branche) ;
  7. **acceptée : le verrou de la caméra.**
     - (a) Une région de l'anneau d'envoi déjà nommée par une bande enregistrée et encodée peut
       être **réécrite par le processeur avant la soumission**, par
       `rewrite_before_submit(region, bytes)` (F12). La frontière vérifie que la région est
       celle de l'image en cours, que son lot n'est pas encore soumis, et que les octets tiennent
       dans la région. Sur une mémoire non cohérente, la frontière vide la plage avant la
       soumission, alignée comme une invalidation (§3.13). Coût : la copie de quelques octets,
       une comparaison d'état, et ce vidage là où la mémoire n'est pas cohérente (P166). Une
       bande gardée n'emploie pas l'anneau (§3.10) : elle n'est pas concernée.
     - (b) Une **boîte aux lettres** en mémoire visible de la carte, écrite par des écritures
       volatiles **après** la soumission, que la carte lit pendant son travail : la carte peut la
       lire pendant qu'on l'écrit. Au pire, c'est une valeur fausse, de la même nature que
       l'anneau d'envoi (§10, invariant 2), jamais une faute de la mémoire du processeur. Coût :
       une écriture volatile par valeur, sur le fil qui l'écrit, rien sur un worker de frame ;
       non mesuré, `bench/latence`. Ce que
       chaque API dit d'une écriture de l'hôte pendant que la carte lit, et la capacité
       garantie : non vérifiés (P167, lots `*-L2`) ;
  8. **acceptée : la bande de la passe composée est `Send`.** Une bande n'est que des mots dans
     des morceaux, sans objet natif (§3.10) : `CommandTape` est `Send` (pas `Sync`), et le fil de
     présentation la possède et la passe à `present`, ou c'est une bande gardée ;
  9. **acceptée : l'identité des écrans.** `GpuAdapterInfo::displays` porte des `DisplayKey`, le
     type commun que `presentation.md` demande à `core.md`. D'ici cet amendement de `core.md`,
     `gpu-L1` garde `DisplayId` ; le passage au type commun est une ligne de `gpu-L1`. Lire
     l'écran que pilote chaque adaptateur : DXGI par ses sorties ; Vulkan et Metal : non vérifié,
     lots `*-L1` ;
  10. **tranchée par le mainteneur : la liaison d'OpenXR se fait dans les crates-frontière de
      Vulkan et de Direct3D 12** (réponse 8 au design `presentation.md`, DEC-251 ; amendement 7).
      L'invariant 1 du §10 tient : aucun objet natif de la carte ne sort de la frontière. La
      voie (a), des poignées sorties comme de simples valeurs, est écartée ; la voie (b) est
      prise pour deux crates-frontière, pas trois : OpenXR ne sert pas sous Apple. Ce qui s'écrit
      maintenant est ci-dessous, « La session d'un casque ».

**La session d'un casque (OpenXR ; amendement 7, DEC-251).** Le module `xr` de `presentation.md`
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
   même dans `t3dd_gpu_d3d12`). **L'accès à la réalisation** (retouches de l'amendement 7) :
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
   (retouches de l'amendement 7) : le point d'entrée du chargeur Vulkan passé au runtime, que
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
   l'amendement 7). La liaison elle-même ne passe que des pointeurs pris par des appels sûrs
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
     `presentation.md`, demandés au §13.6 ; rien n'est ajouté au chemin d'une soumission, donc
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
6. **Ce qui reste bloqué : le verrou, carte par carte** (retouches de l'amendement 7). Chaque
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
7. **Le casque d'Apple : les services de composition** (retouches de l'amendement 7 ; DEC-251
   appliquée par analogie, précision sans question, DEC-233). visionOS n'a pas d'OpenXR : un
   espace immersif s'y dessine par les services de composition d'Apple, dont chaque image donne
   des **textures Metal natives** (`cp_drawable_get_color_texture` et
   `cp_drawable_get_depth_texture` rendent un `id<MTLTexture>`, en-tête des images des services de composition, dans le SDK
   visionOS 27.2 de la machine, lu le 2026-11-29). Comme pour OpenXR, les objets natifs de la
   carte restent dans la frontière de `gpu.md` (invariant 1 du §10) : la fonction **F34** est à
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
     rend à `presentation.md` les heures prédites et les vues comme de simples valeurs ;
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

