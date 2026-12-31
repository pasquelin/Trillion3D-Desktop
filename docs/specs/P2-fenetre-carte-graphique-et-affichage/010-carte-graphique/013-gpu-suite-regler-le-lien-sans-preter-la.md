# gpu — 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15) (partie 3/4)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

     **Régler le lien sans prêter la surface** (demande de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, dépendance ferme de
     son lot `presentation-L2` ; l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1). Sans cela, chaque pause, reprise,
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
       la vue fille exige déjà (étape 5 ci-dessus) et ce que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` fait (la surface
       prêtée au fil principal n'est pas rendue, et ce fil la détruit) : la destruction
       **invalide le lien** (`invalidate()`, « le retire de toutes les boucles, pour tous les
       modes », fiche lue), lâche le délégué, retire la vue fille (ou la sous-couche) et rend
       l'entrée ; la génération du lien avance. Tout appel d'un contrôle ensuite est refusé par
       son nom (`gpu.surface.link_ended`), sans aucun message. Un second appel de `display_link`
       sur la même surface finit de même le premier lien (ses contrôles sont refusés ensuite)
       avant d'en créer un neuf. `recreate` et `resize_layer` ne touchent pas le lien : il est
       posé sur la couche, que la surface garde, et le contrôle reste valide. **Une surface lâchée
       hors du fil principal** (une faute de l'appelant, que le protocole de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ne
       fait pas) ne peut envoyer aucun message au lien ni à la vue : elle lève le drapeau « fini »
       de son entrée (une écriture atomique) ; dès lors le délégué ne livre plus rien, et le
       premier appel de la frontière sur le fil principal qui suit (un réglage, `display_link`,
       `create_surface`, `resize_layer`) finit d'abord les entrées dont le drapeau est levé : lien
       invalidé, vue fille retirée, entrée rendue. **Ce balayage ne dépend plus d'un appel qui peut ne
       jamais venir** (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 10) : (1) le délégué qui voit le drapeau levé met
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
       `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` en est une. Si la file n'est jamais servie (un outil sans boucle sur le fil
       principal), tout reste jusqu'à la fin du processus, le lien en pause, rien par image ; qu'une
       couche garde son dernier contenu : non vérifié ; qu'un message
       `setPaused` soit permis pendant l'appel du délégué : non vérifié. Essai
       `surface_dropped_off_main_thread_ends_without_a_later_call`.
     - **Le puits** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1, qui remplace le canal borné de la bibliothèque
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
       celle du mode de présentation sans attente que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` choisit. Essai
       `late_present_thread_takes_the_newest_link_update` : deux mises à jour livrées sans lecture,
       la surface rend la seconde, la première est comptée lâchée.
       **Précision du 2026-12-29 (demande 182) : le puits ne porte plus que les deux heures.** Le lien ne donne plus
       d'image (§3.20, demande 2). La mise à jour la plus récente gagne toujours, et `link_replaced` compte
       celle qu'elle remplace. Aucune image n'est donc lâchée, ni tenue par le lien. Le « délégué » de ces
       lignes est la cible du lien (`LinkTarget`), au même rôle.
     - **Le délégué**, à chaque mise à jour, ne fait que ceci, dans une réserve de libération à
       lui (P181) : lire le drapeau « fini » (s'il est levé, rien d'autre) ; prendre l'image et les
       deux heures de la mise à jour ; les mettre au puits par `force_push`, et, si une image
       d'avant y attendait, la lâcher et la compter (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1) ; puis **réveiller le
       fil de présentation** (ci-dessous). Aucune
       allocation, aucun verrou, aucun accès à la table (P189). Essai
       `display_link_delegate_allocates_nothing` (binaire d'essai de la surface, sous `--ignored`).
     - **Le réveil du fil de présentation** (l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive), ligne 1 ; demande de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`,
       dépendance ferme de `presentation-L2`). Le signal de l'écran **est** le réveil du fil de
       présentation : sans lui, ce fil dormirait jusqu'à sa borne. `display_link` reçoit donc de
       l'appelant un **`DisplayLinkSink`**, un type à nous, concret, `Send + Sync`, qui ne porte
       que **le fil à réveiller** (`std::thread::Thread`, la poignée de la bibliothèque standard).
       - **Ce que fait le délégué** : après son dépôt, que l'image ait trouvé la place libre ou
         remplacé une image d'avant (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1), il appelle `unpark()` sur ce fil, sur le fil où le système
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
         plus récente par `pop` (la seule que le puits garde, l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1), garde son
         image dans la surface, **tenue**, et rend ses deux
         heures (`LinkUpdate` : l'échéance de rendu, `targetTimestamp`, « quand l'application doit
         avoir fini de rendre », et l'heure d'affichage estimée, `targetPresentationTimestamp`,
         « l'heure que le système estime jusqu'à l'affichage de l'image suivante », fiche
         `CAMetalDisplayLink.Update`, lue le 2026-11-28), ramenées à l'horloge monotone du moteur
         comme les heures de présentation (leur base de temps n'est pas écrite dans la fiche : non
         vérifié, lot `metal-L1`). `acquire` rend ensuite l'image tenue, sans attente. Une image
         tenue que remplace une mise à jour plus récente est lâchée sans présentation et comptée
         (P157, non vérifiée), comme une image remplacée dans le puits (`link_replaced`, un seul
         compte pour les deux). **Les images présentées se lisent une fois par tour** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 2) : un tour commence à `link_update` (avec un lien) ou à `acquire` (sans lien,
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
         **Une heure revient tard** (demande 179) : l'image d'une couche revient quand les pièces du
         lot qui l'a présentée se rouvrent, soit un tour des pièces de la file plus tard
         (`gpu.pools.max_per_queue`). Les présentations en attente de leur heure ont donc une place
         par pièce, en plus de celles de la couche ; avec moins, chaque heure trouvait sa
         présentation oubliée. Essai `a_time_a_turn_of_the_parts_late_finds_its_image`.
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
         `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, où son B4 est fondu).
       - **Coût par image** : sur le fil principal, un échange atomique, et un signal du sémaphore
         quand le fil de présentation dort ; sur le fil de présentation, un `pop` du puits par tour
         de boucle (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive)). Aucune allocation. Essais : `display_link_delegate_allocates_nothing` (le réveil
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
       un lien, le puits (une place, l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive)). Gain : aucun prêt de la surface pour régler le lien, aucune
       image retenue à une bascule ; non mesuré, `bench/pacing` (le banc de C-6 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`).
     - **Lot** : la seconde partie de `metal-pont-L1`, dans `surface.rs` avec `display_link` (le
       contrôle tient dans la frontière : il ne nomme que la table et le lien) ; le type public
       de `t3dd_gpu` vient avec `gpu-L4` (bloqué, `gpu.path_blocked`, hors de Metal), et la
       réalisation Metal le branche dans `metal-L1`. Essais dans le binaire d'essai de la surface
       (§12) : `display_link_control_refuses_values_out_of_bounds`,
       `display_link_delegate_allocates_nothing` (sous `--ignored`),
       `display_link_wakes_the_present_thread`, `display_link_image_is_never_presented_at_a_time`
       (l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive)),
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
     (`gpu.wait_in_frame`), et `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` choisit son fil. Règles non vérifiées (P109,
     lot du module de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` qui les branche) ;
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
     type commun que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. D'ici cet amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
     `gpu-L1` garde `DisplayId` ; le passage au type commun est une ligne de `gpu-L1`. Lire
     l'écran que pilote chaque adaptateur : DXGI par ses sorties ; Vulkan et Metal : non vérifié,
     lots `*-L1` ;
  10. **tranchée par le mainteneur : la liaison d'OpenXR se fait dans les crates-frontière de
      Vulkan et de Direct3D 12** (réponse 8 au design `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, DEC-251 ; l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive)).
      L'invariant 1 du §10 tient : aucun objet natif de la carte ne sort de la frontière. La
      voie (a), des poignées sorties comme de simples valeurs, est écartée ; la voie (b) est
      prise pour deux crates-frontière, pas trois : OpenXR ne sert pas sous Apple. Ce qui s'écrit
      maintenant est ci-dessous, « La session d'un casque ».

