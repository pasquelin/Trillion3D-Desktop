# presentation — 3. Architecture … 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres (partie 4/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres

**Le fil principal va à la boucle des événements, sur toutes les plateformes, par choix.**
winit exige le fil principal sous macOS, iOS et Android, et le permet ailleurs par une option
(W3) ; sous macOS et iOS, tout appel à une fenêtre venu d'un autre fil s'y exécute en bloquant
l'appelant (W4). Le design prend une règle unique, la même sur chaque plateforme : **seul le fil
principal parle au système de fenêtres** ; les autres fils envoient des demandes par une file.
Dès que le module `window` est présent, la façade crée le conducteur sur un fil dédié
(`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 le recommande ; amendement demandé pour qu'il le dise, §13.6) et donne le fil
principal à la boucle (demande à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.6). La boucle sur un autre fil, là où winit le
permet, est écartée au §11 avec son coût.

| Fil | Créé par | Rôle et occupation (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.11, §3.19) | Classe | Plateformes | Ce qu'il fait | Au repos |
|-----|----------|------------------------------------------------------|--------|-------------|---------------|----------|
| `t3dd-window` (le fil principal) | le système ; attaché par le module `window` | `Main`, `Sleeping` | `window.pump_class` (`critical`) | toutes (Android : le fil d'`android_main`) | la boucle de winit : reçoit et date chaque événement, l'écrit dans son anneau ; applique les demandes de fenêtre ; relit les écrans sur avis ou sur événement ; **sous Apple, aussi** : les gestionnaires de GameController, le délégué du lien d'affichage que le système y appelle (code de la frontière Metal, aucun code de ce design : un dépôt dans le puits par `force_push`, qui remplace et lâche l'image d'avant si elle y attendait, puis l'`unpark` du fil de présentation, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 demande 2, les anciens textes `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive), ligne 1, et 8, ligne 1 ; P189 ; l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive) de ce design), les appels de la couche sur la surface que le fil de présentation lui prête (création et pose du lien, taille, destruction : `MainThreadToken`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` P154), les réglages du lien par son `DisplayLinkControl`, **sans prêt** (pause, reprise, latence, plage ; appliqués par `crates/t3dd_present/src/source/display_link.rs` de `presentation-L2`, appelé par `handoff.rs`, §3.6), les observateurs des écrans et de l'accessibilité ; **n'exécute aucune tâche du moteur** (sa boîte de réception reste vide). Ce partage retarde la réception d'un événement qui arrive pendant l'un de ces travaux : B6 publie le temps passé par genre de travail sur ce fil et l'écart qu'il ajoute à l'heure de réception | dort dans la boucle du système |
| `t3dd-conductor` | `spawn_dedicated`, puis attaché | `Conductor`, `Sleeping` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5) | `critical` (`002-boucle-d-image/001-frame-sommaire-et-validation.md`) | toutes, dès que `window` est présent | celui de `002-boucle-d-image/001-frame-sommaire-et-validation.md` | son attente (`ConductorWaiter`) |
| `t3dd-present-<n>` | `spawn_dedicated`, un par sortie qui a une surface (fenêtre, hors écran ; la sortie d'un casque est servie par `t3dd-xr-frame`, ci-dessous, l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)) | `Service`, `Sleeping` | `present.thread_class` (`critical`) | toutes | possède la `GpuSurface` (la prête au fil principal sous Apple pour les appels de la couche, et la reprend) ; attend le signal de l'écran, borné (sous Apple, le délégué du lien le réveille par `unpark`, et chaque `park` de ce fil relit le puits par `link_update`, ci-dessous) ; calcule le départ de l'image ; appelle le sommeil de l'outil du fabricant quand il sert (`010-carte-graphique/001-gpu-sommaire-et-validation.md` F31, refusé sur un worker de frame : ce fil est celui que `011-presentation-sommaire-et-validation.md` choisit, l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 15) ; publie l'heure de son prochain départ (un mot atomique, que lit le fil des entrées brutes pour caler sa lecture de XInput en repli, ou de GameInput quand un seuil de réveil est posé (pas par défaut) ou que sa poignée est déclarée bloquée, §3.9) ; réveille le conducteur ; reçoit « image soumise », acquiert, présente, lit les heures d'affichage, écrit les marqueurs ; recrée la surface hors de l'image | attend son signal ou son réveil, borné ; signal en pause au repos : aucun réveil |
| `t3dd-input-pad` | `spawn_dedicated`, **seulement quand gilrs sert** (Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS s'il est forcé) | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | Linux ; Windows et macOS à la demande | possède l'objet de gilrs ; attend son événement suivant (borné par `input.pad.idle_wait_ms`, qui ne sert qu'à lire son jeton d'arrêt), le date, l'écrit dans son anneau | attend dans gilrs ; un réveil par `input.pad.idle_wait_ms` (table des réveils au repos, §6) |
| `t3dd-input-raw` | `spawn_dedicated` | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` | Windows | la boucle de messages d'une **fenêtre cachée de niveau supérieur** (une fenêtre de messages seulement ne reçoit pas les messages diffusés, M7) : inscrite aux entrées brutes de la souris et du clavier, lues par lots (M2), datées, écrites ; reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` (écrans et accessibilité) et l'avis d'arrivée d'un appareil de jeu ; **seul lecteur de GameInput** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) : il charge son moteur d'exécution, prend son répartiteur et attend sa poignée avec ses messages ; réveillé par elle seulement, il exécute les rappels de GameInput sur lui-même, parcourt les lectures neuves de chaque manette et les écrit, datées par le système ; **en repli seulement** (GameInput absent), **seul lecteur de XInput** : tant qu'une manette XInput est branchée, il la lit juste avant chaque frontière de pas et chaque départ d'image (sa boucle attend ses messages avec un délai qui tombe à la lecture suivante), et au repos toutes les `input.pad.rest_poll_ms` ; **lancé dès que `window` est présent sous Windows**, et, sans `window`, seulement si le chemin des manettes est **nommé** (`native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, si bien qu'un serveur dédié ne charge ni GameInput ni fil (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 17 ; §3.19) ; même quand le chemin natif de la souris n'est pas pris (`input.mouse.path = winit` : il ne s'inscrit alors pas aux entrées brutes et ne reçoit que les avis) ; `input` éteint : le fil n'existe pas, et `window` relit écrans et accessibilité aux événements de la fenêtre et au réveil, comme sous Linux (§3.8) | dort dans la boucle de messages et la poignée de GameInput ; avec GameInput, aucun réveil sans lecture neuve ; en repli, ceux de XInput, s'il y a une manette (§6) |
| `t3dd-android-vsync` | `spawn_dedicated` | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` (`critical`) | Android | prépare son `Looper` du NDK, y reçoit les rappels du chorégraphe (D1), recopie la chronologie choisie dans la case du fil de présentation et le réveille | dort dans son `Looper` ; aucun rappel posé au repos |
| `t3dd-os-dialog` (l'ancien texte `014-les-surfaces-du-systeme-dec-275` (archive)) | `spawn_dedicated`, à la demande d'une alerte ou d'une boîte de fichiers ; fini à la réponse | `Service`, `Sleeping` | `system_ui.os_dialog_class` (`prompt`) | Windows | **l'exception écrite à la règle « seul le fil principal parle au système de fenêtres »** : fait l'appel bloquant de la boîte du système, avec le numéro de la fenêtre parente, que Windows contrôle à chaque appel, et non un porteur qui la garde vivante ; écrit la réponse sous le numéro de la demande, puis finit (14.7 ; spec 405, `fenetre-alertes-et-notifications`, précisions 9 et 30). La réponse passera par l'anneau d'entrée quand il existera | n'existe pas au repos |
| `t3dd-os-notifier` (spec 405) | `spawn_dedicated`, à la première notification ou à la première lecture du choix de la personne ; fini à l'arrêt du module | `Service`, `Sleeping` | `system_ui.os_dialog_class` (`prompt`) | Windows, Linux | remet les notifications au service du système, lit le choix de la personne et reçoit les demandes du fil principal par une file ; ne touche aucune fenêtre | endormi sur sa file |
| `t3dd-x11-watch` (demande 418) | un fil du système, hors de l'ordonnanceur : la boucle des fenêtres vit plus longtemps qu'un moteur ; de la première fenêtre à la dernière | aucun rôle : aucun travail du moteur n'y passe | celle du système | Linux, sous X11 seulement | lit, par sa propre connexion au serveur X11, ce que winit ne transmet pas : l'ordre des fenêtres, le bureau virtuel montré, le bureau et l'état agrandi de chaque fenêtre ; le dit au fil principal par une file ; ne touche aucune fenêtre du moteur | dort dans la lecture de sa connexion ; l'ordre des fenêtres se suit seulement tant qu'un menu ou une bulle est ouvert |
| `t3dd-xr-frame` | `spawn_dedicated`, à la création d'une session de casque | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` | là où un runtime OpenXR sert ; sous visionOS (et macOS 26), les services de composition (§3.17) | **le fil de présentation de la sortie du casque** (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)) : il charge le chargeur, crée l'instance et la session (`create_xr_session` de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, ou `create_compositor_session` sous visionOS), qui ne quittent jamais ce fil, avec l'attente d'image, le flot (`XrFrameGate`) ou la boucle de la couche (`CompositorFrameGate`) et la surface du runtime ; attend le signal d'image du runtime, en fait la source d'horloge `XrRuntime` de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, relit la pose prédite, commence l'image, acquiert, présente, finit l'image ; refait un appel refusé par `gpu.queue_busy` jusqu'à sa borne (§3.17) | attend le runtime ; le module `xr` éteint : le fil n'existe pas |

**Les fils qui ne sont pas les nôtres**, listés pour le rapport de chantier comme `010-carte-graphique/001-gpu-sommaire-et-validation.md` §5
liste ceux des pilotes : les fils `gilrs` de la bibliothèque de manettes (macOS : la boucle de
l'IOHIDManager ; Windows, en repli seulement : l'interrogation toutes les 8 ms ; Linux : le branchement), d'après
son source (G2, GI10), **seulement là et tant que gilrs est lancé** — **un écart à la règle « les
bibliothèques tierces utilisent l'ordonnanceur du moteur »**, déclaré au §13.1 avec ce qui le
réduit (gilrs lancé à la demande, les chemins natifs sous Windows et Apple) ; ceux du moteur
d'exécution de GameInput (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) : **aucun pour ses rappels**, que le répartiteur rend à
`t3dd-input-raw` (GI8), et ceux qu'il garde pour lui-même, que la documentation ne dit pas (GI12 :
seul son fil de travail par défaut, de priorité au-dessus de la normale, est écrit ; il n'exécute pas
nos rappels tant que notre répartiteur est tenu, et GameInput y revient quand le répartiteur est
rendu) : le lot `entrees-gameinput` les compte sur la CI de Windows (`task.thread.list`, fils vus),
sans en faire un fil caché ; comme la bibliothèque n'est jamais déchargée avant la fin du processus
(§10, invariant 1), ces fils peuvent rester après l'arrêt d'`input` ; **un écart à la même règle que
les fils de gilrs, déclaré au §13.1** ; l'aide `GameInputRawInputProxy.exe` ne sert que le clavier et la souris (GI4), que ce
design ne demande jamais à GameInput ; les fils des
runtimes OpenXR et des services de composition ; ceux du système (libdispatch sous Apple, le
compositeur).

**Les rappels du système et le fil où ils tombent.** Les gestionnaires de GameController sont
posés avec la **file principale** du système comme file de rappel (le défaut de l'API,
non vérifié mot à mot, lot `apple-pont-L1`) : ils tombent donc sur `t3dd-window`, et aucun fil de
plus n'est créé. Le lien d'affichage de Metal est créé par `010-carte-graphique/001-gpu-sommaire-et-validation.md` sur la couche de la surface
et posé sur la boucle du fil principal, dans les modes communs (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, demande 2
acceptée), pour être servi aussi pendant un redimensionnement à la souris ; il livre chaque mise à
jour par un **délégué** de la frontière (pas par un bloc : `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1) ; le
choix d'une boucle sur le fil de présentation est écarté au §11.

**Le réveil du fil de présentation par le lien, sous Apple** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 demande 2, « Le
réveil du fil de présentation », §4, l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive), ligne 1 ; P156, P189 ; la demande de ce
design, **tenue**). Ce qui suit est propre à Metal : ailleurs il n'y a pas de lien, et le signal
vient de la source de la plateforme (table des chemins, ligne `[clock]` : objet d'attente de
DXGI, attente de présentation de Vulkan, chorégraphe recopié par `t3dd-android-vsync`, minuteur
de repli), chacune avec sa règle au §3.12 et son lot (`presentation-L2`).
- **Ce que ce design donne à `display_link`** : un `DisplayLinkSink { wake }`, le type de
  `010-carte-graphique/001-gpu-sommaire-et-validation.md` §4, qui ne porte que la poignée `std::thread::Thread` du fil de présentation de la
  sortie. Ce fil existe avant sa surface (le cycle de vie du §3.7 : « demande de surface au fil de
  présentation ») ; sa demande de création, poussée dans la file des demandes, porte cette
  poignée (`PresentHandle::link_sink`, §4 ; une copie de la poignée, hors de l'image), et le fil
  principal la passe à `display_link(desc, sink, main)` à la création. Un fil de présentation
  neuf (rechargement de `present`, réouverture après une perte de la carte, §3.7) crée une
  surface neuve, donc un lien neuf, avec sa poignée à lui : aucun lien ne réveille un fil fini
  (s'il en restait un, le réveil s'y perd sans effet, P156).
- **Ce que le réveil a le droit de faire** : rien qui soit à nous. Le délégué, code de la
  frontière, fait (1) `force_push` de l'image et de ses deux heures dans le puits (une
  `ArrayQueue` d'une place, partagée avec la surface, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1 ; l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive)
  de ce design) : **l'image la plus récente gagne**, et, si la place était prise, l'image d'avant,
  dont l'échéance est passée, est lâchée sans présentation et comptée (`link_replaced`), puis (2)
  `unpark` du fil de la poignée. **Aucun code de ce design ne tourne
  sur le fil principal à chaque image** : ni allocation, ni verrou, ni attente ne peuvent donc
  venir d'ici (sous Apple, `unpark` est un échange atomique, et un signal du sémaphore de
  `libdispatch` si le fil dort, sans allocation ni verrou : code source de la bibliothèque
  standard lu par `010-carte-graphique/001-gpu-sommaire-et-validation.md`, un fait du code, pas un contrat ; essai
  `display_link_delegate_allocates_nothing`, réveil compris, à `metal-pont-L1`).
- **Comment l'image et ses deux heures arrivent** : le fil de présentation appelle
  `GpuSurface::link_update()`, qui fait un `pop` du puits, garde l'image de la mise à jour, **tenue**
  dans la surface, et rend `LinkUpdate { render_deadline, target_display }` (l'échéance de rendu,
  `targetTimestamp`, et l'heure d'affichage estimée, `targetPresentationTimestamp`, ramenées à
  l'horloge monotone ; leur base de temps : non vérifiée, `010-carte-graphique/001-gpu-sommaire-et-validation.md`, lot `metal-L1`). La source de
  rythme du lien (`src/source/display_link.rs`, `presentation-L2`) en fait le `DisplaySignal` de
  l'image (§4) : V = `target_display`, E = `render_deadline` (§3.12) ; `acquire` rend ensuite
  l'image tenue, sans attente (§3.13). Une image tenue que remplace une mise à jour plus récente
  est lâchée sans présentation et comptée par la surface (P157, non vérifiée).
- **Précision du 2026-12-29 (demande 182)** : le lien ne donne que ses deux heures (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, demande 2).
  Le puits et `link_update` ne tiennent plus d'image. `acquire` prend l'image à la couche, une fois par
  signal. Tout ce qui est écrit ici du réveil, de la mise à jour la plus récente et de son compte vaut.
- **L'entrelacement « regarder puis dormir »**, qui prouve qu'aucun réveil ne se perd de ce côté.
  Sous Apple, **toutes les attentes que ce design fait sur le fil de présentation** sont des
  `park_timeout` (le seul moyen que `present.wait.method` offre sous Apple, §9 : `park`). Deux
  appels du système y attendent autrement : l'acquisition bornée de la voie « le lien ne sert que
  de signal » (`acquire(timeout)`, §3.13) et l'appel `present` lui-même (table des attentes,
  §3.13). Ce sont des appels de Metal, qui ne passent pas par `park` : ils ne prennent pas le
  jeton du fil (seul `park` le prend, U1). Un `unpark` fait pendant l'un d'eux laisse son jeton,
  et le `park_timeout` suivant revient tout de suite, puis (a) relit : rien ne se perd, au plus la
  durée de l'appel. La boucle de son attente est : (a) `link_update()` ; (b) ses autres sources (l'anneau des avis « image soumise », la
  case de prêt, les demandes, l'arrêt), dont chaque écrivain fait lui aussi `unpark` après son
  écriture ; (c) `park_timeout` jusqu'à la borne du moment ; puis de nouveau (a). Si (1)(2)
  tombent entre (a) et (c), le jeton posé par (2) fait revenir (c) tout de suite ; s'ils tombent
  pendant (c), (2) le réveille ; s'ils tombent avant (a), (a) voit l'image (U1 : « `unpark` suivi
  de `park` fait revenir le second appel tout de suite » ; « `unpark` se synchronise avec
  `park` » : ce que (1) a écrit est vu après (c)). Un retour fallacieux ne coûte qu'un tour. **Les
  deux règles que ce design tient** (U1 : un jeton peut être pris par un autre `park` du même
  fil) : chaque `park` du fil, **l'attente précise du départ comprise** (§3.12), est suivi d'une
  relecture du puits avant toute autre attente ; et **aucun autre `park` ne se fait sur ce fil** :
  ni canal de la bibliothèque standard attendu, ni verrou (il n'y en a aucun sur ce fil, §3.13).
  Une mise à jour lue pendant l'attente précise remplace celle qui attendait son départ (son
  image tenue, l'ancienne lâchée et comptée par la surface) et le départ se recalcule sur ses
  heures. **Pendant un prêt** (création, taille, échelle), la surface est sur le fil principal et
  le puits ne se lit pas : chaque mise à jour qui arrive remplace celle qui attendait dans sa place
  (la plus récente gagne ; l'ancienne est lâchée sur le fil principal et comptée, `link_replaced`,
  P157 ; l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive)), et le retour de la surface, qui fait lui aussi `unpark`, ramène le
  fil en (a), qui la lit : rien ne se perd sans être compté. Essai de ce côté :
  `present_thread_rereads_the_link_after_every_park` (§12).
- **Ce que paie une image** : sur le fil principal, le corps du délégué (un `force_push`, une
  comparaison-échange, et, place prise, la libération de l'image remplacée ; un échange atomique, et
  un signal du sémaphore quand le fil de présentation dort, ce qui est le cas ordinaire) ; sur le
  fil de présentation, un réveil et un `pop` par tour de boucle ; aucune allocation, aucun verrou
  (le même coût que le canal d'avant, l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive)). Non mesuré : le retard du réveil et sa régularité sont relevés par B2
  (`bench/modes-de-presentation`) et `bench/pacing`. Comparé à un fil qui attendrait sur un canal
  borné à la place du puits (`recv_timeout`) : le verrou du canal pris à chaque image sur le fil principal, et une
  seule source attendue ; écarté par `010-carte-graphique/001-gpu-sommaire-et-validation.md` (l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive), ligne 1), et ce design s'y tient.

**Sous Apple, la surface se prête au fil principal** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 : tout appel de la couche,
sa création, sa taille, son échelle et le lien d'affichage, prend le `MainThreadToken`, voie
prudente tant que `metal-L1` n'a pas lu lesquels l'exigent vraiment ; hors du fil principal, la
frontière refuse par son nom, `gpu.not_main_thread`, refus que le prêt ne fait jamais naître :
essai `apple_surface_loan_round_trip`).

Le fil de présentation possède la `GpuSurface` (`Send`, pas `Sync`) ; pour un appel de la couche,
il la **déplace** dans la case de prêt de sa fenêtre et envoie la demande au fil principal par
la file des demandes ; le fil principal fait l'appel avec son jeton, puis remet la surface dans
la case de retour et réveille le fil de présentation. Pendant le prêt, le fil de présentation
n'attend pas le fil principal (il reprend sa boucle bornée) et ne touche plus à la surface : la
possession le prouve. **Un prêt ne jette aucune image rendue** : l'avis « image soumise » qui
arrive pendant le prêt **reste dans l'anneau** (il compte dans la borne des images en vol, §3.12),
et l'image est présentée au retour de la surface, en retard d'un aller-retour, comptée
`present.loan_delayed` et non perdue. Seule exception : un changement de **taille** de la couche
sur le chemin `copy`, qui demande une image de sortie à la taille de la couche (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20,
A12) : l'image rendue à l'ancienne taille n'y entre pas, et elle se compte `Lost(Recreating)` ;
sur le chemin `compose`, la passe finale la met à la nouvelle taille, et elle est présentée. Une
**image de la couche** prise avant le changement (tenue, ou donnée par le lien) et dont la taille ou
le format ne correspondent plus est lâchée par `present`, jamais tenue ni copiée
(`gpu.surface.image_stale`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 15 ; P84, P150) : ce design en prend une
autre et présente l'image rendue sur le chemin `compose` ; une seule reprise par tour (le fil
possède la surface : aucun changement de taille ne vient entre la reprise et la présentation) ;
sans lien, par une acquisition bornée, dans le même tour ; avec le lien, à sa mise à jour suivante,
une période plus tard ; sur `copy`, l'image rendue se compte `Lost(Recreating)` comme ci-dessus.
Essai `stale_layer_image_is_replaced_once` (§12).

**Quand un prêt arrive** : à la création de la surface, à chaque changement de taille ou
d'échelle, et à la destruction ; **jamais pour régler le lien d'affichage** (pause, reprise,
latence k, plage) : ces réglages passent par le **`DisplayLinkControl`** que rend
`display_link(desc, sink, main)` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 demande 2, §4, l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1 : la demande
de ce design, **tenue**), sans la surface. Ses règles, que ce design suit :
- **le fil** : `set_paused`, `set_latency`, `set_rate_range` se font **sur le fil principal**, avec
  le `MainThreadToken` (`gpu.not_main_thread` ailleurs). Le contrôle (`Send + Sync`) est rangé dans
  la case de la fenêtre, côté fil principal ; le fil de présentation qui veut un réglage pousse une
  demande dans la file des demandes, sans attendre, et le fil principal l'applique au tour suivant.
  **Qui l'écrit** : **tout ce qui touche au lien est à `presentation-L2`**, dans
  `crates/t3dd_present/src/source/display_link.rs` : sa pose à la création de la surface, la
  décision et l'envoi des réglages, et leur application sur le fil principal, avec le jeton ;
  `presentation-L1` ne pose aucun lien (sa seule source de rythme est le minuteur, `Timer`). Le
  fil principal atteint ce code par `crates/t3dd_present/src/handoff.rs` (`presentation-L1`), que
  la boucle appelle à chaque lot de demandes (`PumpHost::take_requests`, §4) et qui applique les
  prêts : `presentation-L2` y inscrit son traitement des demandes du lien et sa pose du lien par
  **une ligne d'enregistrement** dans `src/module.rs`, l'exception de partage du §14 ;
- **ce qui se règle, et quand** : la **pause** quand le conducteur a mis l'étage **au repos**
  (`OutputStage::rest(true)`, un refus faute de neuf ; §3.12, « Le repos de l'étage », l'ancien texte `011-les-retouches-de-la-seconde-conformite-du-controle-des-specs` (archive))
  sans demande datée en attente, ou quand la fenêtre est occultée, cachée ou réduite, ou en veille ;
  la **reprise** quand le conducteur l'en sort (`rest(false)`, au premier neuf, quel qu'il soit), à
  une demande datée en attente, ou à l'exposition. Le fil principal applique **l'état voulu le plus
  récent** (le mot d'état de l'étage), jamais une suite de bascules ; la **latence** à
  chaque bascule de k (§3.12) ; la **plage** à chaque changement de plafond (`present.cap_hz`,
  `present.vrr.mode`) ou d'écran (§3.8) ;
- **les bornes** : la latence n'admet que **1 ou 2 images** (`APPLE_LINK_LATENCY_FRAMES`, constante
  imposée par l'API, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §9) : c'est exactement k, que `present.images_in_flight` borne déjà à
  1 ou 2 (constante « nombre maximal d'images en vol », §9) ; une plage dont une valeur n'est pas
  finie et positive, ou dont le minimum dépasse le maximum, ou dont la préférée sort de la plage, est
  refusée (`gpu.surface.link_out_of_bounds`) : ce design la bâtit du haut de la plage lue de l'écran
  (§3.8) et du plafond, et ne la pose qu'après ce contrôle ;
- **la fin** : un second `display_link` finit le premier : ce design ne l'appelle **qu'une fois
  par surface**, à sa création, et seulement quand la ligne `[clock]` prend le lien ;
  `recreate` comme `resize_layer` ne touchent pas le lien (le contrôle reste valide) ;
- **chaque refus, et ce qui suit** (tous comptés dans `present.status`, compte
  `link_setting_refused`, par code, et dits au journal) :
  - `gpu.surface.link_ended` (un réglage arrivé après la fin de sa surface, une course permise
    avec la destruction) : la demande est jetée ; rien d'autre, la surface n'existant plus ;
  - `gpu.surface.link_out_of_bounds` **en marche** (une plage bâtie d'un écran qui donne une
    valeur non finie, ou une latence hors de 1 ou 2 : un défaut, puisque ce design contrôle avant
    de poser) : le lien **garde la valeur d'avant**, et c'est dit (`present.status` : la valeur
    voulue et la valeur gardée) ; le plafond reste tenu par notre pilote, qui choisit la cadence
    visée (§3.12) : seul le choix de l'instant par le système en souffre ;
  - un **refus de `display_link` à la création** (quel qu'en soit le code, dont
    `gpu.surface.target_time_with_link` tant qu'une présentation à une heure attend : le lien et la
    présentation à une heure s'excluent, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 15 ; ce design n'appelant
    `display_link` qu'à la création, avant toute présentation, ce code n'y vient pas) : la surface reste
    **sans lien**, la sortie prend la source de repli `Timer` de la ligne `[clock]`, l'image
    s'acquiert bornée (§3.13), et la présentation à une heure redevient permise (aucun lien ne
    sert, §3.13) ; dit par `present.path.list` (`clock: timer (link_refused: <code>)`) et
    `present.mode_changed` ; aujourd'hui, `present.status` le dit pour chaque fenêtre (`clock`,
    `clock_reason`, `link_refusal`), et `present.path.list`, commun à toutes, pas encore (`presentation-L2`) ;
  - une **file des demandes pleine** (`window.request_capacity`) au moment d'un réglage : le fil
    de présentation garde la dernière valeur voulue de chaque réglage (pause, latence, plage : une
    case chacun, la plus récente l'emporte) et réessaie à son tour de boucle suivant, compté
    (`link_setting_retried`) ; d'ici là, un lien qui devait se mettre en pause tourne encore et
    réveille le fil de présentation, ce qui fait justement revenir le réessai dans la période
    suivante. Le code n'a pas de file : un seul mot garde la dernière valeur voulue (§3.12, précision du
    2026-12-28).
Coût : un message au lien par réglage, rien par image ; un prêt de la surface (un aller-retour
entre deux fils) seulement à la création, au redimensionnement et à la destruction, jamais en jeu à
taille fixe ; non mesuré, B2 le chiffre.

**Où vit la couche, sous AppKit** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 17 ; P170). Ce design donne à
`create_surface` la vue de contenu de la fenêtre de winit, et **ne pose rien sur elle**. La frontière
Metal crée **sa propre vue fille**, au cadre de la vue reçue, qui héberge la couche, et l'ajoute
**sous toutes les sous-vues déjà là** : la vue reçue n'est jamais modifiée, une vue qui a des
sous-vues n'est pas refusée, et un clic sur la zone de la vue fille remonte à la vue reçue, donc aux
événements que winit lit (§3.9). `resize_layer` repose le cadre de la vue fille et la taille de la
couche, sur le fil principal, à chaque changement de taille ou d'échelle (rien par image) ; la vue
fille est retirée à la destruction de la surface, sur le fil principal, avant que ce fil lâche la
fenêtre (§3.7). Sous UIKit, la couche est une sous-couche de la couche de la vue, reposée de même.
**La vue que donne winit 0.30.13** : son code, lu le 2026-11-28, pose `setWantsLayer(true)` sur la vue
de contenu (`window_delegate.rs`) et ne lui donne aucune couche à lui (`view.rs` n'a aucun appel de
couche) : c'est une vue **adossée** à une couche, pas une vue qui en **héberge** une, ce qui est le cas
que la vue fille couvre ; le reste du code de winit n'est pas relu (non vérifié), et l'essai
`metal_child_view_hosts_the_layer_on_winit_view` le vérifie sur la vraie vue (§12, lot
`presentation-L1`). **La limite que `010-carte-graphique/001-gpu-sommaire-et-validation.md` laisse au mainteneur** (sa question 11) : une vue qui
héberge déjà une couche posée par son propriétaire ne doit pas recevoir de sous-vue, et rien ne la
reconnaît ; d'ici sa réponse, la limite est acceptée (son option (a)). Pour ce design, cela veut
dire : **aucun de ses ponts natifs ne pose de couche sur une vue** (la frontière d'Apple ne lit que
GameController, des notifications et des marges sûres) ; la seule vue donnée à `010-carte-graphique/001-gpu-sommaire-et-validation.md` est celle de
winit, adossée ; une vue d'éditeur (P3b) qui hébergerait sa couche ne doit pas être donnée à une
surface. La question est rappelée au §13.4.

**Qui crée, recrée et détruit la surface.**

| Opération | Fil | Pourquoi |
|-----------|-----|----------|
| créer la `GpuSurface` d'une fenêtre, et son lien d'affichage | partout par `create_surface(target, desc)` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §4, l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 16 (c)) : la taille de l'historique des heures d'affichage de la surface y est mise par `t3dd_gpu` depuis `gpu.timing.history_images`, dont la règle lit notre fait `display.max_refresh_hz` (§3.8), et la surface la garde jusqu'à sa fin ; Apple : `t3dd-window`, avec son `MainThreadToken` (sous AppKit, la frontière Metal crée sa vue fille sous les sous-vues de la vue reçue ; sous UIKit, une sous-couche ; puis `configure`, `display_link(desc, sink, main)` avec le `DisplayLinkSink` du fil de présentation, quand la ligne `[clock]` prend le lien, à partir de `presentation-L2` : `presentation-L1` ne pose aucun lien), puis la surface passe au fil de présentation ; ailleurs : `t3dd-present-<n>` | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 (P154, P155 ; l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive), ligne 1) ; `GpuSurface: Send` (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 10) |
| acquérir, présenter, lire les heures et les comptes | `t3dd-present-<n>` | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 : `GpuSurface` n'est pas `Sync`, ses méthodes prennent `&mut self` |
| recréer (taille, échelle, écran, chaîne périmée) | **toujours en deux temps sous Apple** : `resize_layer(extent, main)` sur `t3dd-window` (surface prêtée : il repose le cadre de la vue fille et la taille de la couche), puis `recreate` sur `t3dd-present-<n>` ; ailleurs : `t3dd-present-<n>` seul, entre deux présentations | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, « Recréer, sur quel fil, sans attente », et sa demande 1 acceptée |
| régler le lien d'affichage (pause, reprise, latence k, plage) | Apple : `t3dd-window`, par le `DisplayLinkControl` (`set_paused`, `set_latency`, `set_rate_range`), **sans prêt de la surface** | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, §4, l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive) ligne 1 ; P154, P155 |
| détruire | Apple : **`t3dd-window` détruit lui-même la surface, quelle que soit la cause** : la fermeture de la fenêtre et l'arrêt du moteur ou de `window`, qui ferment la fenêtre, et les quatre fins qui la **gardent** (la perte de la carte, l'arrêt de `present`, son rechargement, la fin du fil de présentation sur une erreur ou une panique : §3.7, « Les fins de la surface qui gardent la fenêtre »). Le fil de présentation lui prête la surface sans la reprendre, par la case de prêt de la fenêtre (lot `presentation-L1`, `loan.rs`) ; si le fil de présentation finit pendant un prêt, le fil principal, qui tient alors la surface, la détruit au lieu de la rendre (le mot « orpheline », §3.7) ; sous iOS, à l'arrêt du moteur, le fil principal la détruit directement, sans remise (§3.7) ; la destruction, sur le fil principal, **invalide d'abord le lien** (`invalidate()` : plus aucun appel du délégué), lâche son délégué, retire la vue fille (ou la sous-couche) et rend son entrée de la table du fil principal de la frontière (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), lignes 1 et 7 ; P154, P170) ; **puis** la surface lâche son porteur de la fenêtre ; puis, seulement si la fenêtre se ferme, le fil principal lâche le sien, et la fenêtre native est détruite. **Ce design ne lâche pas une surface d'Apple sur un autre fil**, avec une seule limite, dite : un processus qui s'arrête net (profils `panic = "abort"` des outils et des bancs, `07-conventions-rust.md` ; ou une panique pendant une panique) ne détruit rien, et le système reprend tout à la fin du processus. Hors de cette limite, celle que `010-carte-graphique/001-gpu-sommaire-et-validation.md` dit pour une surface lâchée ailleurs (le lien et la vue fille finis au premier appel suivant de la frontière sur le fil principal, la dernière image visible d'ici là) n'arrive pas par ce design (essais `apple_surface_destroyed_on_main_thread`, `failed_present_thread_hands_its_surface_to_the_main_thread`) ; ailleurs : `t3dd-present-<n>`, toujours **avant** que le fil principal lâche la fenêtre native (§3.7) | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, invariant 4 de son §10 |

**Aucun fil de l'image n'attend.** Les workers de frame n'appellent ni le système de fenêtres,
ni une acquisition, ni une présentation, ni GameInput, ni XInput : ils lisent des anneaux et des mots
atomiques. Les seules attentes de ce design sont sur `t3dd-window` (le système),
`t3dd-present-<n>` (bornées, §3.13), `t3dd-input-pad`, `t3dd-input-raw`, `t3dd-android-vsync`,
`t3dd-xr-frame` (le système, bornées par leur arrêt).

