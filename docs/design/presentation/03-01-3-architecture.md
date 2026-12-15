# presentation — 3. Architecture … 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres
Index : [presentation.md](../presentation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 fil principal (t3dd-window, attaché « Main ») ── la boucle des événements du système (winit), et seulement ce que le système y exige
   │  chaque événement : daté, copié dans un enregistrement de 64 octets, poussé dans son anneau (aucune allocation à nous)
   │  demandes de fenêtre (créer, régler, détruire) reçues par une file, appliquées entre deux tours
   │  sous Apple, aussi : rappels de GameController, mises à jour du lien d'affichage (le délégué de la frontière Metal :
   │  dépôt dans le puits, puis unpark du fil de présentation), appels de la couche (création et pose du lien, taille,
   │  destruction) sur la surface prêtée par le fil de présentation, réglages du lien par son contrôle, sans prêt
   ▼
 anneaux d'entrée, un par producteur, un seul écrivain chacun ◄── fil des manettes (t3dd-input-pad, là où gilrs sert : Linux ; le repli de Windows)
   │                                                              ◄── fil des entrées brutes (Windows, t3dd-input-raw)
   │                                                              ◄── GameInput (Windows), lu par le fil des entrées brutes à l'arrivée de chaque lecture, datée par le système
   │                                                              ◄── en repli seulement (GameInput absent) : XInput, lu par ce fil juste avant chaque frontière de pas et chaque départ d'image
   │                                                              ◄── rappels de GameController (Apple, sur le fil principal)
   │                                                              ◄── injection par commande (input.event.simulate, file à plusieurs écrivains)
   │  + sommes monotones des axes et tableau des derniers états (lecture sans verrou, sans consommer)
   ├────────────► frontière de chaque pas (nœud 1 de frame.md) : la carte d'entrées → commandes de jeu datées du pas
   └────────────► début de chaque image (lot d'image) : InputSinceBoundary → présentation tardive (caméra, visée)

 fil de présentation d'une fenêtre (t3dd-present-<n>, dédié, « Sleeping »)
   attend le signal de l'écran (borné) ─► départ tardif (dort seulement si l'attente mesurée le permet) ─► réveille le conducteur
   reçoit « image N soumise » ─► acquiert (borné) ─► GpuSurface::present ─► lit les heures d'affichage ─► marqueurs
   possède la GpuSurface (gpu.md) ; la recrée hors de l'image ; la prête au fil principal pour les appels de la couche d'Apple

 conducteur (frame.md, fil dédié dès qu'il y a une fenêtre) ── demande à l'étage de sortie (PresentStage) si une image est due
```

Cinq idées portent le design.

1. **Le fil principal reçoit, et ne fait que ce que le système y exige.** Sur toutes les
   plateformes, la boucle des événements du système tourne sur le fil principal. C'est un
   **choix**, pour une règle unique : winit l'impose sous macOS, iOS et Android, et le permet
   ailleurs sur un autre fil par une option (W3) ; une seule règle partout évite deux manières de
   parler aux fenêtres (l'autre voie est au §11, avec son coût). Ce fil ne fait aucun travail du
   jeu : un événement est daté à sa réception par un fil qui dormait. Il partage pourtant son
   temps avec ce que le système met sur lui (sous Apple : rappels de GameController, lien
   d'affichage, appels de la couche ; partout : demandes de fenêtre, relectures des écrans) ; la
   table du §3.6 le dit, et B6 mesure le temps qu'il passe hors de la réception. Le moteur étudié
   traitait une partie des événements **après** la simulation de l'image (LAT-F3).
2. **Des anneaux à un seul écrivain, deux lecteurs à curseurs distincts.** Chaque producteur
   écrit dans son anneau, sans verrou ; la frontière des pas consomme les événements (chacun
   agit une fois sur la simulation) ; le début de l'image lit **sans consommer** les sommes
   des axes et les derniers états (la caméra). Deux lecteurs, aucune contention.
3. **L'entrée est échantillonnée là où elle sert.** Pas de « pompage » unique en début
   d'image : la simulation lit à **sa** frontière, juste avant d'appliquer les actions du pas ;
   l'affichage relit au début de l'image, puis juste avant la soumission.
4. **Le rythme vient de l'écran, pas d'un sommeil.** Le fil de présentation attend le signal
   que donne la plateforme (lien d'affichage, objet d'attente, attente de présentation,
   chorégraphe), décale le départ de l'image du travail prévu, et réveille le conducteur ; le
   conducteur ne dort jamais sur un minuteur pour une image quand un signal de l'écran existe.
5. **Tout ce qui attend est borné, compté, et sur un fil qui a le droit d'attendre.** Aucun
   worker de l'image n'attend ; le fil de présentation attend, toujours avec un délai, et le
   dit quand il dépasse.

### 3.2 Ce que la documentation établit (vérifié le 2026-11-27)

Chaque affirmation dit sa source ; ce qui n'a pas pu être établi est écrit « non établi »,
avec le lot qui le lèvera. Un fil de forum n'est jamais une source d'autorité.

**Sources lues** (consultées le 2026-11-27 ; aucune requête n'a porté le nom du projet) :

| Repère | Source | Adresse |
|--------|--------|---------|
| W1 | crates.io, versions de `winit` (0.30.13 du 2026-03-02, dernière stable ; 0.31.0-beta.4 du 2026-10-24), licence Apache-2.0 | https://crates.io/api/v1/crates/winit |
| W2 | crates.io, dépendances de `winit` 0.30.13 (48 dépendances normales, par cible) | https://crates.io/api/v1/crates/winit/0.30.13/dependencies |
| W3 | docs.rs, `EventLoopBuilder::build` de `winit` 0.30.13 : créer la boucle hors du fil principal panique **par défaut** ; sous Windows, X11 et Wayland, une option de la plateforme (`with_any_thread`) la permet sur un autre fil ; sous macOS et iOS, le fil principal est exigé ; Android : construite avec l'`AndroidApp` de `android_main` | https://docs.rs/winit/0.30.13/winit/event_loop/struct.EventLoopBuilder.html |
| W4 | docs.rs, `Window` de `winit` 0.30.13 : `Send + Sync` ; sur macOS, iOS et le Web, un appel venu d'un autre fil s'exécute sur le fil principal et **le fil appelant peut être bloqué** ; `pre_present_notify` n'agit que sous Wayland | https://docs.rs/winit/0.30.13/winit/window/struct.Window.html |
| W5 | docs.rs, `WindowEvent` de `winit` 0.30.13 : `Occluded` absent sous Android, Wayland, Windows ; `Touch` absent sous macOS ; `Ime` absent sous iOS, Android, Web | https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html |
| W6 | docs.rs, `DeviceEvent` de `winit` 0.30.13 : `MouseMotion` est « le mouvement physique brut, non filtré », en unités non précisées ; livré quel que soit le focus | https://docs.rs/winit/0.30.13/winit/event/enum.DeviceEvent.html |
| W7 | demande de fusion n° 4562 de `winit` (ouverte, à l'état de brouillon, dernière activité le 2026-07-04) : ajout d'un horodatage aux événements, venu du système sous AppKit, X11 et Wayland, **pris à la réception** sous Windows, Android, iOS et le Web | https://github.com/rust-windowing/winit/pull/4562 |
| G1 | crates.io, `gilrs` 0.11.2 du 2026-05-30, Apache-2.0/MIT ; docs.rs : `next_event`, `next_event_blocking(timeout)` (panique sur le Web), `Gilrs` est `Send` mais pas `Sync` | https://crates.io/api/v1/crates/gilrs ; https://docs.rs/gilrs/0.11.2/gilrs/struct.Gilrs.html |
| G2 | source de `gilrs-core` (dernière version publiée) : macOS, un fil `gilrs` qui fait tourner la boucle de l'IOHIDManager ; Windows (Windows.Gaming.Input), un fil `gilrs` qui interroge **toutes les 8 ms** (constante du source) et date chaque événement par l'heure murale ; Linux, un fil `gilrs` pour le branchement (udev ou inotify), la lecture des appareils sur le fil appelant (epoll), datée par l'heure du noyau ; ce qui arrête ces fils quand l'objet de gilrs est lâché n'a **pas** été lu | https://docs.rs/crate/gilrs-core/latest/source/src/platform/macos/gamepad.rs ; `…/windows_wgi/gamepad.rs` ; `…/linux/gamepad.rs` |
| G3 | `gilrs-core` 0.6.8 : options `wgi` (par défaut) et `xinput` (qui tire `rusty-xinput` et `winapi`) ; le chemin XInput lance lui aussi un fil `gilrs` qui interroge toutes les **10 ms** (`EVENT_THREAD_SLEEP_TIME`) et sonde les cases vides une fois sur cent tours (`ITERATIONS_TO_CHECK_IF_CONNECTED`), soit environ chaque seconde | https://docs.rs/crate/gilrs-core/latest/source/Cargo.toml.orig ; https://docs.rs/crate/gilrs-core/latest/source/src/platform/windows_xinput/gamepad.rs |
| G4 | crates.io, `rusty-xinput` 1.3.0 du 2023-12-17, Zlib OR Apache-2.0 OR MIT : « chargement dynamique sûr de XInput » ; un appel quand la bibliothèque manque rend une erreur ; le numéro de paquet de l'état dit si l'état a changé entre deux lectures ; dépend de `winapi` 0.3 | https://crates.io/api/v1/crates/rusty-xinput ; https://docs.rs/crate/rusty-xinput/1.3.0/source/src/lib.rs |
| L1 | crates.io, `evdev` 0.13.2 du 2025-09-15, Apache-2.0 OR MIT : l'interface evdev de Linux | https://crates.io/api/v1/crates/evdev |
| L2 | `libudev-zero` : remplaçant de `libudev` sans démon, licence ISC (fiche du paquet d'Alpine) ; l'auteur dit qu'il ne porte pas tout `libudev` | https://github.com/illiliti/libudev-zero ; https://pkgs.alpinelinux.org/package/v3.21/community/x86_64/libudev-zero |
| A1 | docs.rs, `objc2-app-kit` 0.3.2, `NSScreen` : `maximumFramesPerSecond`, `minimumRefreshInterval`, `maximumRefreshInterval`, `displayUpdateGranularity`, les trois marges EDR sont des fonctions **sûres** ; `screens` demande le marqueur du fil principal | https://docs.rs/objc2-app-kit/latest/objc2_app_kit/struct.NSScreen.html |
| A2 | docs.rs, `objc2-game-controller` 0.3.2, `GCMouseInput` : `setMouseMovedHandler` et les lectures des boutons sont **non sûres** | https://docs.rs/objc2-game-controller/latest/objc2_game_controller/struct.GCMouseInput.html |
| A5 | Apple, `NSApplication.didChangeScreenParametersNotification` : postée quand la configuration des écrans change (branchement, résolution, disposition), « sur l'acteur principal », sans dictionnaire | https://developer.apple.com/documentation/appkit/nsapplication/didchangescreenparametersnotification.md |
| A3 | Apple, `CAMetalDisplayLink` (macOS 14, iOS 17, tvOS 17, visionOS 1 ; donc présent sur tout le plancher d'Apple du moteur, macOS 15, iOS et iPadOS 18, DEC-241, tvOS 18 et visionOS 2, DEC-252, que `gpu.md` ouvre depuis son amendement 7) : le système appelle le délégué selon `preferredFrameRateRange` et `preferredFrameLatency` ; lien posé sur une boucle d'exécution ; le texte demande d'engager le travail de la couche avant de présenter l'image ; `CAMetalDisplayLink.Update` donne `drawable`, `targetTimestamp` (échéance de rendu) et `targetPresentationTimestamp` (heure d'affichage estimée) | https://developer.apple.com/documentation/quartzcore/cametaldisplaylink.md ; https://developer.apple.com/documentation/quartzcore/cametaldisplaylink/update.md |
| A4 | docs.rs, `objc2-quartz-core`, `CAMetalDisplayLink` : création, délégué, latence, plage, pause sûrs ; `addToRunLoop_forMode` non sûr | https://docs.rs/objc2-quartz-core/latest/objc2_quartz_core/struct.CAMetalDisplayLink.html |
| A6 | Apple, `metalDisplayLink(_:needsUpdate:)` du délégué du lien (lue le 2026-11-28, ici et par `gpu.md` amendement 4, ligne 2), en avertissement : « employer, à la place de `present()`, des méthodes qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec un `CAMetalDisplayLink` » ; la page ne nomme pas ces méthodes, et ne dit pas sur quel fil le délégué est appelé | https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:) |
| U1 | bibliothèque standard de Rust, `std::thread::park` (lue le 2026-11-28) : un jeton par fil ; « `unpark` suivi de `park` fait revenir le second appel tout de suite », à condition que cet `unpark` vienne après tout `park` fait par d'autres structures sur le même fil ; retours fallacieux possibles ; « les appels à `unpark` se synchronisent avec les appels à `park` » (relâcher, puis acquérir) ; `park_timeout` borne l'attente | https://doc.rust-lang.org/std/thread/fn.park.html |
| A7 | Apple, `maximumDrawableCount` de `CAMetalLayer` (lue le 2026-11-28) : « on ne peut lui donner que 2 ou 3 ; une autre valeur est ignorée par Core Animation, qui lève une exception » ; défaut 3 | https://developer.apple.com/documentation/quartzcore/cametallayer/maximumdrawablecount |
| K1 | Khronos, `VK_EXT_present_timing` (n° 209, révision 3, ratifiée, modifiée le 2024-10-09 ; dépend de `VK_KHR_present_id2`, `VK_KHR_calibrated_timestamps`) : durée de rafraîchissement, fixe ou variable, retours d'heures de présentation, heure cible « pas avant » | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_timing.html |
| K2 | Khronos, `VK_KHR_present_wait2` (n° 481, ratifiée, modifiée le 2025-05-30) : attente de la fin d'une présentation par son identifiant, avec délai ; une attente réussie pour N vaut pour tout identifiant ≤ N | https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_present_wait2.html |
| K3 | Khronos, `VK_KHR_swapchain_maintenance1` (n° 488, ratifiée, modifiée le 2025-03-31) : clôture par présentation, changement de mode à chaque présentation **sans recréer la chaîne**, mise à l'échelle, rendu d'images acquises sans les présenter | https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_swapchain_maintenance1.html |
| K4 | Khronos, `VK_EXT_present_mode_fifo_latest_ready`, promue en KHR (étude, S34) | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_mode_fifo_latest_ready.html |
| M7 | Microsoft, « Window Features » (mise à jour le 2026-02-21) : une fenêtre de messages seulement « ne reçoit pas les messages diffusés » ; `WM_DISPLAYCHANGE` (mise à jour le 2024-01-06) : envoyé quand la résolution d'un écran change, « seulement aux fenêtres de niveau supérieur » | https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features ; https://learn.microsoft.com/en-us/windows/win32/gdi/wm-displaychange |
| M1 | Microsoft, `RegisterRawInputDevices` (page mise à jour le 2025-07-01) : « **une seule fenêtre par classe d'appareil d'entrée brute** peut être inscrite dans un processus (celle du dernier appel) » | https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices |
| M2 | Microsoft, entrée brute, lecture tamponnée pour les appareils à haute fréquence (étude, S31, mise à jour le 2026-03-18) | https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input |
| M3 | Microsoft, `SetTargetTime` du gestionnaire de présentation de Windows (l'interface `PresentationManager` de l'API de composition) (Windows 11, build 22000) : heure cible de la présentation suivante, gardée d'une présentation à l'autre ; page d'ensemble : la chaîne d'échange de composition vise une heure, ce que DXGI n'offre pas ; WDDM 2.0, Windows 11 22000.194 ; WDDM 3.0 pour le chemin le plus rapide ; prévoir un repli DXGI | https://learn.microsoft.com/en-us/windows/win32/api/presentation/nf-presentation-ipresentationmanager-settargettime ; https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain |
| M4 | Microsoft, `DCompositionWaitForCompositorClock` (Windows 11, build 22000) : arrête un fil jusqu'au signal suivant de l'horloge du compositeur ; écran éteint : retour immédiat, « présentation occultée » | https://learn.microsoft.com/windows/win32/api/dcomp/nf-dcomp-dcompositionwaitforcompositorclock |
| M5 | Microsoft, objet d'attente de latence de DXGI et modèle à bascule (étude, S4 mise à jour le 2025-06-10, S5 le 2026-04-15, S6 le 2025-04-15) | adresses de l'étude, §11 |
| M6 | NuGet, `Microsoft.GameInput` : redistribuable sous la licence de redistribution de Microsoft (version 3.2.134) ; en-tête public et bibliothèque statique passés sous MIT (version 3.5.268) ; le redistribuable doit être livré avec le jeu (version 4.0.302) ; **relue le 2026-11-30 (amendement 12) : GI1 à GI5 la remplacent** | https://www.nuget.org/packages/microsoft.gameinput ; https://feed.nuget.org/packages/Microsoft.GameInput/3.2.134/License |
| GI1 | NuGet, `Microsoft.GameInput` (lu le 2026-11-30, amendement 12) : dernière version **4.1.315 du 2026-11-23** (4.0.300 du 2026-10-15, 3.5.268 du 2026-08-04) ; « une API d'entrée qui expose les appareils de tout genre par une seule interface », par lecture courante ou par rappels, vibrations et retour de force ; notes de version : 3.3 (palettes, ARM), 3.5 (en-tête public et bibliothèque statique passés sous **MIT**, en-tête compagnon de la manette DualSense), 4.0 (le moteur d'exécution livrable **à côté du jeu**, manette Switch Pro, écrans tactiles), 4.1 (une interface d'automatisation pour des entrées synthétiques en essai, la manette Steam) ; PC : Windows 10 19H1 (mai 2019) et après, x64 et Arm64 (x86 limité) ; Xbox par le GDK 2510 et après | https://www.nuget.org/packages/Microsoft.GameInput |
| GI2 | NuGet, la licence du paquet 4.1.315 (lue le 2026-11-30) : « Microsoft Software License Terms » du redistribuable GameInput ; copier et distribuer le code distribuable avec ses applications, à condition d'y ajouter une fonction principale importante, de faire accepter aux distributeurs et aux joueurs des termes qui protègent ce code au moins autant, de garantir Microsoft contre les réclamations liées à l'application, de ne pas employer ses marques, de ne pas mettre ce code sous une licence qui en exigerait la publication des sources ; ni ingénierie inverse, ni distribution seule ; le logiciel peut envoyer des données d'usage à Microsoft et se mettre à jour de lui-même | https://www.nuget.org/packages/Microsoft.GameInput/4.1.315/License |
| GI3 | Microsoft, versions de l'API GameInput (page du 2026-10-29) : chaque version dans son espace de noms (v1 à v4), une interface par version, un moteur d'exécution récent sert toutes les versions plus anciennes ; sur PC, le redistribuable le plus récent doit accompagner le jeu, **ou, depuis 4.0, le moteur d'exécution livré à côté de l'exécutable** ; v4 : propriétés de l'appareil par accesseurs, avis d'appareil (`GameInputDeviceEvent`), boutons du système en lectures, `UnregisterCallback` permis dans un rappel | https://learn.microsoft.com/en-us/gaming/gdk/_content/gc/input/overviews/input-versioning |
| GI4 | Microsoft, le moteur d'exécution livré à côté du jeu (page du 2026-10-29) : `GameInputRedist.dll` et l'aide `GameInputRawInputProxy.exe` (clavier et souris) par architecture ; **le chargeur prend, de trois moteurs (celui de Windows, `GameInput.dll` du dossier du système ; le redistribuable installé ; celui du dossier de l'exécutable), celui de la plus haute version de fichier** ; une copie de la mauvaise architecture rend `0x800700D8` ; limites sans le redistribuable installé : le focus n'est pas géré par le service (un appareil peut livrer hors du focus), pas d'entrée en arrière-plan ; « installer le redistribuable reste la voie préférée » | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-agility-redistributable |
| GI5 | Microsoft, GameInput par NuGet (page du 2026-10-29) : « les versions modernes de Windows portent GameInput d'origine », mais le jeu doit livrer le redistribuable (`GameInputRedist.msi`, dans le paquet, jamais installé de lui-même ; il refuse de rétrograder une version plus récente) ; installation par `winget install Microsoft.GameInput` pour le développement | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-nuget |
| GI6 | Microsoft, `GameInputInitialize` (page du 2026-10-21) : l'identifiant d'interface choisit la version de l'API ; `E_NOINTERFACE` si le moteur d'exécution ne porte pas cette version ; un moteur trop ancien pour exporter cette fonction ne sert que la v0 ; une seule instance par processus | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/functions/gameinputinitialize |
| GI7 | Microsoft, l'interface principale de GameInput et ses méthodes (pages du 2025-10-21 au 2026-10-21) : lecture courante, **lecture suivante et précédente dans un historique qui garde une demi-seconde de lectures par appareil** (au-delà, la lecture de référence n'y est plus) ; un rappel de lecture n'est pas appelé pour l'état déjà là, seulement pour les changements suivants ; l'heure d'une lecture en **microsecondes, « quand l'entrée a été faite »**, et l'heure courante de GameInput pour la comparer ; **la base de cette horloge n'est pas écrite** | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinput/igameinput ; `…/methods/igameinput_getnextreading` ; `…/methods/igameinput_registerreadingcallback` ; `…/igameinputreading/methods/igameinputreading_gettimestamp` ; `…/igameinput/methods/igameinput_getcurrenttimestamp` |
| GI8 | Microsoft, rappels et files de travail de GameInput (pages du 2026-10-21 et du 2022-08-01, mise à jour le 2026-07-07) : rappels appelés un à la fois, dans l'ordre des heures, au plus 64 ; par défaut sur **un fil de GameInput** (priorité au-dessus de la normale) ; un **répartiteur** (`CreateDispatcher`) rend la main à l'application : sa poignée d'attente « signale quand du travail est disponible », `Dispatch(quota)` en exécute au moins un élément et dit s'il en reste ; retirer un rappel attend la fin d'un rappel en cours sur un autre fil | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-advanced-topics ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-callbacks ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-work-queues ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdispatcher/igameinputdispatcher ; `…/methods/igameinputdispatcher_openwaithandle` ; `…/methods/igameinputdispatcher_dispatch` |
| GI9 | Microsoft, appareils de GameInput (pages du 2026-10-21) et annonce de la GDC 2025 (2025-03-17) : familles Xbox One (pilotes GIP et XInputHID), Xbox 360 (pilote XUSB22), HID générique ; les appareils HID lus comme manette, volant, manche de vol, stick d'arcade, par des **correspondances inscrites au registre** (« des centaines d'appareils HID ») ; identifiant d'appareil stable ; avis d'arrivée, de départ et de changement par rappel, l'énumération faite par le même rappel ; `SetRumbleState` : quatre moteurs de 0 à 1, appliqués seulement quand l'application a le focus | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-devices ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/enums/gameinputdevicefamily ; https://developer.microsoft.com/en-us/games/articles/2025/03/gdc-2025-gameinput-pc-expands-to-meet-your-needs/ ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdevice/methods/igameinputdevice_setrumblestate |
| GI10 | source de `gilrs-core` 0.6.8, chemin Windows.Gaming.Input, lu le 2026-11-30 dans le cache de cargo de la machine (amendement 12) : le fil `gilrs` refait la liste des manettes et **dort 8 ms à chaque tour, qu'une manette soit branchée ou non** ; deux lectures d'une manette se comparent par leur heure et seules leurs différences deviennent des événements : **un appui et son relâché entre deux tours ne donnent rien, sans compte** ; la destruction de l'objet arrête et attend son fil | `~/.cargo/registry/src/…/gilrs-core-0.6.8/src/platform/windows_wgi/gamepad.rs` |
| GI11 | recherches du 2026-11-30 (amendement 12) : l'API de crates.io (noms `gameinput`, `game-input`, `gameinput-sys`, `gameinput-rs`, `windows-gameinput`, `microsoft-gameinput`, et la recherche « gameinput ») ne rend **aucune crate de GameInput** ; le source de `windows` 0.62.2 (cache de la machine) n'a **aucun** type ni fonction de GameInput (ses modules `Gaming` sont Windows.Gaming.Input, une autre API) | https://crates.io/api/v1/crates?q=gameinput ; `~/.cargo/registry/src/…/windows-0.62.2/src/Windows/` |
| GI12 | Microsoft, pages lues en entier le 2026-11-30 pour la troisième conformité (amendement 12, point 11 et suivants) : **`Dispatch`** (page du 2025-10-21, mise à jour le 2026-03-07) : la quote-part est « une cible, pas une limite garantie » ; au moins un élément exécuté même à quote-part nulle ; **rend vrai s'il reste du travail en file, faux sinon** ; **la poignée d'attente** (même date) : elle « signale quand du travail est disponible » ; **rien n'est écrit sur la façon dont elle se réarme** (remise à zéro d'elle-même au réveil, ou par `Dispatch`, ou jamais) ; **les files de travail** (page du 2022-08-01, mise à jour le 2026-07-07) : par défaut, GameInput crée **un fil de travail à lui**, de priorité au-dessus de la normale ; tant que l'application tient le répartiteur, elle garde la main ; **quand toutes les références au répartiteur sont rendues, GameInput revient à son fil interne** ; rien n'est écrit sur ses autres fils ni sur ce qui reste après la dernière interface rendue ; **l'inscription du rappel d'appareils en v4** (page du 2026-10-21, mise à jour le 2026-11-04) : « l'énumération des appareils est **toujours asynchrone** » : les appareils déjà branchés arrivent par le même rappel, après l'inscription, dans l'ordre des évènements ; l'énumération bloquante des versions 3 et avant est **retirée en v4** (page de l'ancienne énumération, même date) ; **le retrait d'un rappel en v4** (même date) : depuis le fil du répartiteur ou depuis un rappel, il n'attend pas ; hors d'un rappel et depuis un autre fil, il attend la fin du rappel en cours ; **les rappels** (page du 2026-10-21) : un à la fois, dans l'ordre des heures, au plus 64 ; en v4, la page des rappels montre le seuil analogique du rappel de lecture, la page de référence non ; **les bases** (page du 2026-10-21) : tous les objets sont « agiles » (aucun modèle de fil) ; l'historique garde une demi-seconde ; « la lecture la plus récente de chaque appareil branché reste toujours lisible » | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdispatcher/methods/igameinputdispatcher_dispatch ; `…/igameinputdispatcher/methods/igameinputdispatcher_openwaithandle` ; https://learn.microsoft.com/en-gb/gaming/gdk/_content/gc/input/advanced/input-work-queues ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinput/methods/igameinput_registerdevicecallback ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/enums/gameinputenumerationkind ; `…/igameinput/methods/igameinput_unregistercallback` ; `…/igameinput/methods/igameinput_registerreadingcallback` ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-callbacks ; https://learn.microsoft.com/en-gb/gaming/gdk/_content/gc/input/overviews/input-fundamentals |
| D1 | Android, le chorégraphe du NDK (`Choreographer`) : son rappel `postVsyncCallback` et les heures de présentation attendues et échéances par chronologie (niveau d'API 33) ; rappel de changement de cadence (niveau 30, cohérent avec le gestionnaire d'écrans dès 31) ; `getInstance` du chorégraphe sur un fil qui a un `Looper` du NDK ; horloge `CLOCK_MONOTONIC` | https://developer.android.com/ndk/reference/group/choreographer |
| X1 | crates.io, `openxr` 0.22.0 du 2026-09-17, MIT OR Apache-2.0, « liaisons de haut niveau, en grande partie sûres » ; docs.rs : `Instance::create_session` est **non sûre** | https://crates.io/api/v1/crates/openxr ; https://docs.rs/openxr/latest/openxr/struct.Instance.html |
| X2 | source de `openxr` 0.22.0 (lu le 2026-11-29, amendement 2) : `Instance` est une possession partagée de son état, qui tient le chargeur (`entry`) et détruit l'instance native à la dernière copie, le chargeur lâché après ; la session de la crate tient son instance (`SessionInner`, lu par `gpu.md`, amendement 7) | https://docs.rs/crate/openxr/0.22.0/source/src/instance.rs |
| W8 | scripts de construction de `winit` 0.30.13 et 0.31.0-beta.4, lus dans le cache de cargo de la machine le 2026-11-29 (amendement 2) : en 0.30.13, le chemin d'UIKit ne vaut que pour `target_os = "ios"`, et tvOS et visionOS tomberaient dans le chemin d'Unix libre (X11, Wayland) : **aucun chemin pour eux** ; en 0.31.0-beta.4, le chemin d'UIKit (`winit-uikit`) vaut pour tout système d'Apple autre que macOS ; crates.io : 0.30.13 reste la dernière version stable (lu le même jour) | https://crates.io/api/v1/crates/winit |
| C1 | Apple, services de composition (lu le 2026-11-29, amendement 2) : la couche (`LayerRenderer`, le type C `cp_layer_renderer_t`) est donnée à l'application par une scène SwiftUI, `CompositorLayer`, contenu d'un espace immersif ; « une application immersive en Metal commence en SwiftUI » (session WWDC 2025 n° 294) ; la même couche existe sous macOS 26 (rendu d'un Mac vers un casque) | https://developer.apple.com/documentation/compositorservices/compositorlayer.md ; https://developer.apple.com/documentation/compositorservices/cp_layer_renderer_t.md ; https://developer.apple.com/videos/play/wwdc2025/294 |
| C2 | SDK visionOS 27.2 de la machine (lu le 2026-11-29, amendement 2) : l'en-tête des scènes d'UIKit déclare un rôle de session de scène pour un espace immersif (visionOS 1.0, absent ailleurs), sans moyen écrit d'en tirer une couche ; les en-têtes des services de composition donnent, en C, l'image suivante, la prévision de ses heures (heure optimale de lecture de l'entrée, échéance de rendu, heure de présentation), une attente jusqu'à une heure, la mise à jour et la soumission, et la pose de l'appareil posée sur l'image comme un objet d'ARKit (« prédire l'ancre de l'appareil à l'avance ») ; l'état de la couche (en pause, en marche, invalidée) | SDK de la machine (Xcode, visionOS 27.2) |
| C3 | forum des développeurs d'Apple, fil n° 749615 (avril 2024, **sans réponse d'Apple** : pas une source d'autorité) : une application qui demande la session d'espace immersif par UIKit se la voit refuser, ou la reçoit sans scène ; aucune voie sans SwiftUI n'y est donnée | https://developer.apple.com/forums/thread/749615 |
| I1 | Valve, Steamworks, Steam Input : le jeu déclare ses actions (numériques, analogiques) et ses **ensembles d'actions** dans un fichier de manifeste ; des **couches** d'ensemble s'ajoutent à l'ensemble actif et en remplacent des liaisons ; le joueur lie les actions dans l'interface du système ; les actions se demandent par nom une fois au démarrage, puis par poignée entière | https://partner.steamgames.com/doc/features/steam_controller/concepts ; https://partner.steamgames.com/doc/features/steam_controller/action_set_layers ; https://partner.steamgames.com/doc/features/steam_controller/iga_file |
| I2 | Godot, `InputMap` (4.4 à 4.7) : une action nommée reçoit des événements d'entrée (`action_add_event`) et porte **une zone morte par action** (0,2 par défaut depuis 4.4, 0,5 avant) | https://docs.godotengine.org/en/4.4/classes/class_inputmap.html |
| I3 | `leafwing-input-manager` (docs.rs) : une énumération d'actions du jeu (`Actionlike`), une `InputMap` par entité, et des **conflits résolus à l'exécution** : par défaut, la plus grande combinaison de boutons l'emporte (`ClashStrategy`) | https://docs.rs/leafwing-input-manager/latest/leafwing_input_manager/input_map/struct.InputMap.html |
| I4 | SDL3, l'en-tête de la manette : une disposition commune de la manette, dont les quatre boutons de face nommés par leur **position** (sud, est, ouest, nord), et des chaînes de correspondance par appareil | https://wiki.libsdl.org/SDL3/SDL_AddGamepadMapping ; https://wiki.libsdl.org/SDL3/SDL_GetGamepadButtonFromString |
| I5 | Visual Studio Code, raccourcis : chaque raccourci porte une condition `when` sur des **clés de contexte** que l'application pose ; le fichier se relit à chaud | https://code.visualstudio.com/api/references/when-clause-contexts ; https://code.visualstudio.com/docs/configure/keybindings |
| H1 | UIT-R BT.2408 : blanc de référence HDR (carte blanche à 100 % de réflectance) à 203 cd/m², qui sert aussi de blanc des graphismes (édition 0 de 2017, tableau lu par résumé ; édition 9 de mars 2026, sommaire) ; W3C, *CSS Color HDR Module Level 1* (brouillon du 2026-09-07) : 203 cd/m², valeur nominale | https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-2017-MSW-E.docx ; https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-9-2026-TOC-HTM-E.htm ; https://www.w3.org/TR/2026/WD-css-color-hdr-1-20260907/ |

**Ce qui en découle pour ce design** :

| Fait | Établi | Non établi | Ce que le design en fait |
|------|--------|------------|--------------------------|
| Fil de la boucle des événements | winit exige le fil principal sous macOS, iOS et Android, et permet un autre fil sous Windows, X11 et Wayland par une option (W3) ; ses fenêtres sont `Send + Sync`, mais un appel venu d'un autre fil **bloque** sur macOS et iOS (W4) | ce que `window_handle()` rend hors du fil principal sur macOS et iOS (lot `fenetre-L1` lit le source de winit 0.30.13) | **choix** : la boucle et **tout appel à une fenêtre** sur le fil principal, sur toutes les plateformes, pour une règle unique (§3.6 ; l'autre voie au §11) ; les autres fils passent par la file des demandes ; sous Apple, tout appel de la couche d'affichage se fait sur le fil principal, comme `gpu.md` §3.20 le demande (`MainThreadToken`, P154), la surface y étant prêtée par le fil de présentation (`GpuSurface` est `Send`, amendement 1 de `gpu.md`, ligne 10) |
| Heure des événements de fenêtre | winit 0.30.13 n'en donne aucune ; la demande n° 4562, non fusionnée, la prendrait à la réception sous Windows (W7) | la version qui la fusionnera | **heure de réception** sur un fil qui ne fait rien d'autre (§3.9), dite comme telle (`source = reception`) ; l'heure du système vient des chemins natifs (Windows : entrées brutes ; Apple : GameController ; Linux : noyau par gilrs) ; quand winit donnera l'heure, `input.os_timestamp = auto` la prend (§3.9) |
| Souris brute | winit livre un mouvement « brut, non filtré » (W6) | l'absence d'accélération par plateforme dans winit (lot `entrees-L1` lit le source) | winit d'abord partout ; chemin natif sous Windows (entrées brutes tamponnées, M2) et sous Apple (GameController, A2) ; table des chemins (§3.5) |
| Entrée brute sous Windows | une seule fenêtre par classe d'appareil dans un processus (M1) | l'ordre dans lequel winit inscrit et retire ses classes (lot `win32-pont-L1`) | la frontière de Windows inscrit la souris et le clavier **après** avoir demandé à winit de ne plus écouter les événements d'appareil, puis vérifie son inscription ; une inscription perdue se voit et se refait (§3.9) |
| Manettes par gilrs | trois fils à lui ; sous Windows, une interrogation toutes les 8 ms, même sans manette, qui perd sans compte un appui plus bref que l'interrogation, et l'heure murale (G2, GI10) ; son chemin XInput interroge aussi sur un fil, toutes les 10 ms (G3) ; sous Windows, sa destruction arrête et attend son fil (GI10) | ce qui arrête ses fils sous Linux et macOS (G2 : non lu ; lot `entrees-L3`) | gilrs est le chemin commun de Linux (pile imposée), **lancé seulement là où il sert** : sous Linux ; sous Windows, **en repli seulement** (GameInput absent), tant qu'une manette que XInput ne voit pas est branchée ; sous macOS, seulement si on le force ; dans le repli de Windows, XInput est lu par `rusty-xinput` (G4, sûr), par `t3dd-input-raw`, **juste avant chaque frontière de pas et chaque départ d'image** (§3.9) ; **un seul producteur par genre d'entrée** (§3.9) ; les fils de gilrs sont déclarés (§3.6, écart §13.1) |
| Manettes par GameInput (Windows ; amendement 12, DEC-268) | une API de Microsoft pour toutes les manettes (Xbox, HID par correspondances, PlayStation, Switch Pro, Steam : GI1, GI9), lectures datées par le système, une demi-seconde d'historique par appareil (GI7) ; un répartiteur rend les rappels à notre fil, sa poignée ne signale que du travail à faire (GI8) ; le moteur d'exécution vient de Windows, du redistribuable installé, ou d'une copie livrée à côté du jeu, la plus récente gagnant (GI4) ; aucune crate ne l'enveloppe (GI11) | la base de l'horloge de GameInput (GI7) ; si un appareil au repos produit des lectures ; ce que le moteur de Windows offre d'origine (version, API) ; l'emplacement du redistribuable installé ; l'ordre des méthodes de chaque interface (dans l'en-tête, MIT, pas dans les pages) ; si le seuil analogique du rappel existe en v4 (la page des rappels le montre, la page de référence non) ; **comment la poignée du répartiteur se réarme** (GI12 : non écrit) ; **si un fil du moteur d'exécution exécute encore son code après la dernière interface rendue**, et quels fils il garde quand notre répartiteur est tenu (GI12 : seul son fil de travail par défaut est écrit) ; établi au contraire (GI12) : en v4, les appareils déjà branchés arrivent **après** l'inscription, par le rappel, jamais pendant elle | **chemin des manettes sous Windows dès P2** (DEC-268) : par la frontière de Windows (FW7, FW8), sur `t3dd-input-raw`, en répartition à la main, chaque lecture parcourue dans l'historique, datée par le système, sans aucun réveil quand rien n'arrive (§3.9) ; **repli** (XInput et gilrs, ligne ci-dessus) seulement quand GameInput manque ou refuse l'API v4, et si `input.gamepad.fallback` le permet (§9) |
| Écrans branchés et changés | winit 0.30 n'en signale aucun (W5, W6) ; sous Windows, `WM_DISPLAYCHANGE` ne va qu'aux fenêtres de niveau supérieur, jamais à une fenêtre de messages seulement (M7) ; sous macOS, une notification de l'application, sur le fil principal (A5) | Linux, Android, iOS : aucune notification lue | relecture **sur avis** là où il existe (Windows : la fenêtre cachée de la frontière ; macOS : la notification, par la frontière d'Apple) ; ailleurs, relecture aux événements de la fenêtre qui peuvent la changer, et au réveil après un repos ; **aucun sondage au repos** (§3.8) |
| Rythme sous Apple | lien d'affichage de Metal dès macOS 14 et iOS 17 (A3), donc sur tout le plancher du moteur ; il **donne l'image**, l'échéance de rendu et l'heure d'affichage estimée ; offert par `gpu.md` §3.20 (amendement 1, ligne 11 : `display_link(desc, sink, main)` ; amendement 4, ligne 1 : le délégué réveille le fil de présentation, `link_update` en rend les deux heures) ; une présentation qui vise une heure, employée avec le lien, **provoque une assertion** (A6) | l'effet de `preferredFrameLatency` à 1 contre 2 sur la latence réelle (B2) ; que l'assertion vaille aussi pour une image prise par `nextDrawable` sur une couche qui a un lien, et pour la présentation après une durée minimale (A6 ne le dit pas) | chemin principal ; **aucune heure visée tant qu'un lien sert la surface**, comme la frontière l'impose (`gpu.surface.target_time_with_link`, §3.13) ; le départ tardif se cale sur l'échéance que donne le lien (§3.12) |
| Rythme sous Vulkan | `present_timing` (K1), `present_wait2` (K2), mode FIFO « le plus récent prêt » (K4), changement de mode sans recréer (K3) | les pilotes de bureau qui les offrent (aucune liste lue) | chaîne de repli écrite (§3.5) ; offert par `gpu.md` §3.20 (amendement 1, ligne 13), lu par `vulkan-L4` |
| Rythme sous Windows | objet d'attente de DXGI (M5) ; chaîne d'échange de composition à heure cible et horloge du compositeur sous Windows 11 (M3, M4) | le comportement en plein écran exclusif de l'horloge du compositeur | DXGI à objet d'attente partout ; heure cible par la chaîne de composition là où Windows 11 et WDDM la portent (`gpu.md` §3.20, amendement 1 ligne 12, non vérifiée, `d3d12-L4`) ; horloge du compositeur pour une fenêtre en fenêtré (frontière de Windows) |
| Rythme sous Android | chorégraphe à chronologies dès l'API 33 (D1) | — | chemin principal ; repli au rappel de la cadence (API 29) ; frontière d'Android |
| Blanc de papier | 203 cd/m² comme blanc de référence (H1) | la valeur que chaque système publie (macOS : non lue ; Windows : réglage « luminosité du contenu SDR », non lu) | défaut : valeur du système si elle se lit, sinon 203 (réglage, §9) |
| Fenêtres sous tvOS et visionOS (amendement 2) | `gpu.md` ouvre ces deux systèmes (DEC-252) et y attache sa surface à une vue d'UIKit comme sous iOS ; winit 0.30.13 n'y a aucun chemin, sa 0.31 (en préversion) en a un (W8) | ce que winit 0.31 stable y portera ; le reste de son code pour ces systèmes | winit n'est pas pris sous tvOS ni visionOS ; le module `window` y est **bloqué par son nom**, faute de bibliothèque (écart au §13.1) ; il s'y ouvre par le même code que sous iOS dès qu'une version stable de winit porte ces systèmes |
| L'espace immersif du casque d'Apple (amendement 2) | la couche n'est donnée que par une scène SwiftUI (C1) ; UIKit a un rôle de scène pour un espace immersif, sans moyen écrit d'en tirer la couche (C2) ; un essai rapporté sans réponse d'Apple échoue (C3) | **comment une application écrite en Rust reçoit la couche** | le reste du chemin est écrit (§3.17, « Le casque d'Apple ») et **bloqué par son nom** tant qu'aucune voie n'est établie (écart au §13.1) ; la couche reçue reste dans la frontière Metal de `gpu.md` (§13.6) |

### 3.3 Modules au choix ou socle (DEC-101)

**Trois modules au choix, actifs par défaut** (ligne « fenêtre, entrées, présentation » de la
table de `core.md` §3.2, et ligne « entrées (`input`) ») : chaque crate porte
`[package.metadata.t3dd.module]` avec `active-by-default = true` pour l'hôte « jeu ». Hôtes :
`game`, `editor` ; `tool` seulement pour `input` (un outil peut injecter et rejouer des
entrées sans fenêtre) ; **jamais `server`**. Pourquoi actifs par défaut : un jeu sans fenêtre
ni entrée est l'exception (un serveur dédié), et il les retire. **Un quatrième, `vendor_latency`, est
pris par défaut pour l'hôte « jeu »** (question 2 (a) du §13.4, DEC-251, amendement 1) : l'outil du
fabricant quand le pilote l'offre, notre pilote de rythme sinon ; la ligne de la table de `core.md`
§3.2 est demandée au §13.6.

| Module | Crate | Requiert | Pourquoi à part |
|--------|-------|----------|-----------------|
| `window` | `t3dd_platform` | `input` : la boucle écrit les événements dans les anneaux de `t3dd_input`, dont la crate est donc présente avec elle | un hôte peut lire des entrées injectées et rendre hors écran sans fenêtre (CI, ferme de rendu) |
| `input` | `t3dd_input` | — (`window` facultatif : sans lui, seules les entrées injectées et les manettes existent) | un outil rejoue des entrées sans fenêtre ; un jeu de démonstration n'en prend pas |
| `present` | `t3dd_present` | `gpu` ; `window` pour une fenêtre (sans lui : hors écran seulement, la cadence vient de `frame.output.rate_hz`) | le rythme et la présentation ne servent qu'avec une carte graphique |
| `vendor_latency` | `t3dd_vendor_latency` | `present` | les outils des fabricants ne servent que sur leurs plateformes et leurs cartes ; **pris par défaut pour l'hôte « jeu »** (question 2 (a) (DEC-251, amendement 1)) |
| `xr` | `t3dd_xr` | `gpu`, `present` ; et, par la cible, la réalisation de la carte sous son option Cargo `xr`, que seule cette crate active : `t3dd_gpu_vulkan` (Windows, Linux, Android), `t3dd_gpu_d3d12` (Windows), `t3dd_gpu_metal` (visionOS, et macOS 26 pour le rendu vers un casque), `gpu.md` §3.3 et §3.20 (amendement 2) | ne sert qu'avec un casque ; **éteint par défaut** (DEC-182) ; non choisi, ni OpenXR, ni les services de composition, ni la liaison de la carte ne sont compilés |

| Situation | Ce qui existe |
|-----------|---------------|
| **non choisi** | ni crate dans le binaire, ni commande (`window.*` rend « module absent »), ni réglage, ni fil ; une scène qui nomme un réglage de ces modules le garde tel quel et le dit inconnu (`reglages.md`) |
| **choisi, éteint** | `window` éteint au démarrage : aucune fenêtre, la boucle des événements n'est pas créée, le fil principal reste au conducteur ; `window` éteint en marche : voir ci-dessous (un écart, avec son coût) ; `input` éteint : aucun producteur, aucun anneau, aucun fil à nous, le point d'accroche de la frontière est un pointeur nul (une comparaison par pas) ; `present` éteint : aucun fil de présentation, aucune surface ; essais `window_off_costs_nothing`, `window_off_in_operation_costs_one_parked_thread`, `input_off_costs_nothing`, `present_off_costs_nothing` (aucun fil, aucune allocation, aucun appel au système ; pour `window` éteint en marche, ce que l'écart dit et rien de plus) |
| **choisi, bloqué** (DEC-142) | aucun écran (une session sans affichage) : `window` le dit (`module.blocked { capability: "window.display", reason }`) et s'allume quand un écran apparaît ; aucune manette ni clavier n'est un état normal, pas un blocage ; sous tvOS et visionOS, `window` est bloqué par son nom faute de bibliothèque (`module.blocked { capability: "window.system", reason }`, §3.5, écart au §13.1 ; amendement 2), et `input` n'y sert que les injections et le rejeu, comme pour un hôte sans fenêtre |
| **hôte sans fenêtre** | `window` absent ou éteint ; `input` sert les injections et le rejeu ; `present` sert les surfaces hors écran de `gpu.md` (`SurfaceTarget::Offscreen`) à `frame.output.rate_hz` |

**Allumer et éteindre en marche.** `module.disable window` ferme les fenêtres (leurs surfaces
d'abord, §3.7). **Écart à DEC-101, écrit au §13.1** : le conducteur ne revient pas sur le fil
principal, il reste sur son fil dédié pour toute la vie du processus dès qu'il y est passé. Le
ramener demanderait de sortir de la boucle des événements, ce que winit ne permet pas sous iOS et
le Web (sa boucle ne rend jamais la main) et ne permet ailleurs que par une autre manière de la
faire tourner, puis de passer l'état du conducteur d'un fil à l'autre en marche. **Ce que cela
coûte, exactement** : la pile d'un fil (celui du conducteur, qui existe de toute façon : seul
son fil change) et le fil principal endormi dans la boucle du système, sans fenêtre ; **aucun
réveil de notre code** (aucune demande, aucun sondage, aucun avis tant qu'aucune fenêtre
n'existe) ; ce que le système livre de lui-même à une application sans fenêtre (activation,
mise en veille) n'est pas lu (lot `fenetre-L1`) et se compte dans l'essai
`window_off_in_operation_costs_one_parked_thread` (réveils du fil principal pendant dix
secondes, publiés). Le choix se fait au démarrage : un hôte dont le projet ne prend pas `window`,
ou dont le profil est sans fenêtre, garde le conducteur sur le fil principal, comme en P1 ;
rallumer `window` en marche rouvre une fenêtre sur le fil principal, qui y est resté.

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé : les écrans, leurs cadences, leurs plages, leurs capacités HDR, les
appareils d'entrée, la précision de l'attente se lisent au démarrage et à chaud.

| Fait lu | Très petite machine | Machine de mesure (exemple) | Très grosse machine | Ce que la règle en tire |
|---------|---------------------|------------------------------|---------------------|-------------------------|
| cœurs | un ou deux | 8 + 4 | des dizaines | les fils de ce design dorment (`Sleeping`) : ils ne retirent aucun worker (`ordonnanceur.md` §3.19) ; sur un seul cœur, le fil de présentation et le conducteur se partagent le cœur, leurs réveils restent bornés et mesurés |
| écrans | un seul, 60 Hz | l'écran interne, à cadence variable ; sa plage n'est pas encore relevée (`08-machine-de-reference.md` demande de la relever en P2 : `window.display.list` la donnera) | plusieurs, 240 à 480 Hz, cadences mêlées | une fenêtre suit l'écran qui en porte la plus grande part (§3.8) ; aucun plafond en dur (`frame.md` §3.14) ; à 480 Hz la période est de 2,08 ms, et le démarrage tardif reste une fraction de la période |
| fréquence variable | absente | plage lue sur l'écran | plage large | plafond calculé (§3.12), jamais en dur |
| HDR | absent : SDR | EDR (marge lue) | HDR10 sur plusieurs écrans, pics différents | profil de sortie par fenêtre, choisi par la capacité de **son** écran (§3.13) |
| souris | 125 Hz | selon l'appareil | 8 000 Hz | l'anneau est dimensionné sur `input.max_event_rate_hz` et sa durée ; un débordement se compte et se dit, il ne bloque rien (§3.9) |
| manettes | aucune | quelques-unes | beaucoup, branchées et retirées en marche | table des appareils bornée par `input.devices.max`, refus nommé au-delà |
| GPU | intégré, lent | intégré | plusieurs GPU, écrans branchés à l'autre carte | la surface vit sur l'appareil que `gpu.md` choisit pour l'écran de la fenêtre (§3.6 de `gpu.md`) ; une fenêtre qui passe à un écran d'une autre carte demande une recréation de surface, qui se fait hors de l'image et se dit (§3.8) |
| précision de l'attente | grossière (minuteur du système à plusieurs millisecondes) | mesurée par `frame.md` pour le conducteur (environ un quart de l'attente sous macOS, sans classe posée ; p99 de 9 à 24 ms sous charge) ; pour le fil de présentation, **non mesurée** (B5) | fine | la précision de l'attente **de ce fil** se mesure au démarrage puis en continu ; le départ tardif ne dort que là où elle laisse un gain, sinon l'image part au signal de l'écran (§3.12) ; aucune marge n'est un nombre pris d'une machine |

### 3.5 Table des chemins (DEC-142, DEC-148)

Pour chaque capacité : le chemin pris sur chaque plateforme, le repli, l'état, et ce qui le
force. « Conçu sans être mesuré » veut dire écrit, compilé et vérifié par la CI là où c'est
possible, sans chiffre. « À mesurer ici » veut dire que la machine de mesure le portera et que
le banc nommé le chiffrera : **aucune ligne n'est encore mesurée**. « Non vérifié » renvoie au
lot qui lira la règle. Chaque ligne se lit par `present.path.list` (chemin pris, forcé ou
bloqué, et la raison) et se force par le réglage nommé, sinon par `present.path.force`
(réglage à clé : la clé est le nom de la capacité entre crochets, la valeur un chemin de la
ligne ou `off`). Une ligne qui n'a qu'un chemin par plateforme n'a rien à forcer, et le dit.
**La colonne d'Apple vaut pour les cinq systèmes du plancher** (amendement 2 ; DEC-241, DEC-252,
comme la colonne de Metal de `gpu.md` §3.5) : tvOS et visionOS y prennent le chemin d'iOS là où la
ligne ne dit pas autre chose, **conçus sans être compilés ni mesurés** (aucun appareil, et les deux
bibliothèques standard de Rust de ces cibles ne sont pas installées, `gpu.md` §13.1) ; une fenêtre
n'y existe pas encore (ligne de la boucle, W8) ; chaque appel natif de ce design propre à un système
y est sous la condition de ce système (PA12).

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS, iPadOS, tvOS et visionOS | PlayStation | Autres (Web) | Chemin de repli | État | Forcé par |
|-------------------|-----------------|------------------|--------------------------------------|-------------|--------------|-----------------|------|-----------|
| boucle des événements et fenêtres | winit (Win32) ; Xbox : une réalisation de `WindowBackend` par le kit (§3.20), non vérifiée | winit (X11, Wayland ; Android par `android-activity`) | winit (AppKit, UIKit) ; **tvOS et visionOS : aucun chemin dans winit 0.30.13** (W8) : winit n'y est pas pris, le module `window` y est bloqué par son nom (`module.blocked { capability: "window.system" }`), écart au §13.1, levé par une version stable de winit qui les porte (sa 0.31 en préversion le fait), par le même code que sous iOS | une réalisation de `WindowBackend` par le kit (§3.20) | Web : chemin 2 de l'export, la page (P8b) | aucun : sans fenêtre, hors écran (§3.19) | macOS : à mesurer ici (`bench/latence`) ; le reste conçu sans être mesuré ; tvOS et visionOS : bloqués, écart | un seul chemin par plateforme |
| écrans branchés, retirés, changés `[display_watch]` | avis `WM_DISPLAYCHANGE` à la fenêtre cachée de niveau supérieur de la frontière (M7), sur `t3dd-input-raw` | aucun avis lu : relecture aux événements de la fenêtre et au réveil après un repos ; Android : idem | macOS : notification de l'application (A5), par la frontière d'Apple ; iOS : aucun avis lu, comme Linux | kit | — | relecture aux événements et au réveil, jamais au repos | conçu sans être mesuré ; macOS à mesurer ici (C-5) | un seul chemin par plateforme |
| heure des événements de clavier et de souris `[input_stamp]` | entrées brutes lues sur un fil dédié (`t3dd-input-raw`), datées à la réception par l'horloge monotone ; Xbox : heure de GameInput (kit) | heure de réception sur le fil principal (winit 0.30 n'en donne pas, W7) | GameController : heure de l'événement si la fiche la donne (non vérifié, lot `apple-pont-L1`), sinon réception | kit | Web : heure de l'événement du navigateur (P8b) | heure de réception sur le fil principal | conçu sans être mesuré ; macOS à mesurer ici (B6) | `input.os_timestamp` |
| souris brute, sans accélération `[raw_mouse]` | entrées brutes tamponnées (M2) | winit (`DeviceEvent::MouseMotion`, W6 ; XInput2 sous X11, pointeur relatif sous Wayland, d'après winit : non vérifié) ; Android : capture du pointeur, non vérifiée | GameController (`GCMouse`, A2) ; iPadOS : idem | kit | Web : verrou du pointeur (P8b) | winit (`MouseMotion`) | macOS : à mesurer ici (B6) ; le reste conçu | `input.mouse.path` |
| manettes `[gamepad]` | **GameInput** (API v4, GI1 à GI9 ; DEC-268, amendement 12), par la frontière de Windows (FW7, FW8), sur `t3dd-input-raw` : répartition à la main, le fil réveillé par la seule poignée du répartiteur, chaque lecture parcourue dans l'historique de l'appareil, datée par le système ; toutes les manettes que GameInput voit, Xbox comprises ; Xbox (console) : GameInput (kit) | gilrs (evdev, heure du noyau) ; Android : événements de manette par winit et `android-activity`, non vérifiés (lot `fenetre-L2`) | GameController (`GCController`, gestionnaires sur la file principale, comme la souris) ; gilrs sous macOS seulement s'il est forcé | kit | Web : API Gamepad (P8b) | Windows, **quand GameInput manque ou refuse l'API v4** (pendant P2, vraisemblablement le cas général, §13.1) et que `input.gamepad.fallback = allow` : le repli, XInput par `rusty-xinput` (G4, sûr) lu par `t3dd-input-raw` juste avant chaque frontière de pas et chaque départ d'image, et au repos à `input.pad.rest_poll_ms`, tant qu'une manette XInput est branchée ; **toutes** les manettes à gilrs (Windows.Gaming.Input), XInput se taisant, tant qu'une manette que XInput ne voit pas est branchée, ou quand le retard mesuré du fil rend XInput plus vieux que gilrs (un seul producteur, §3.9) ; avec `block`, les manettes bloquées et dites ; ailleurs : gilrs, ou rien (bloqué, dit) | macOS : à mesurer ici (B6) ; Windows (GameInput et repli) : conçu sans être mesuré, compilé et essayé par la CI de Windows (§12) ; le reste conçu | `input.gamepad.path`, `input.gamepad.fallback` |
| toucher `[touch]` | winit | winit (Wayland, X11 ; Android) | winit (iOS, iPadOS) ; **macOS : absent de winit** (W5), le pavé tactile y est une souris | kit | Web : événements de pointeur (P8b) | — | conçu sans être mesuré | un seul chemin |
| stylet `[pen]` | winit 0.30 ne le porte pas : chemin écrit, les messages de pointeur de Windows (`WM_POINTER*`, genre « stylet », pression, inclinaison) par la frontière de Windows ; **écart en P2** (§13.1), un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | Linux : axes de pression de l'appareil par evdev (L1), le même lot de P3b ; Android : genre d'outil d'un toucher par `android-activity`, non vérifié, même lot | macOS : pression de la tablette sur les événements de souris d'AppKit ; iPadOS : genre « crayon » d'un toucher d'UIKit ; tous deux par la frontière d'Apple, le même lot de P3b | kit | — | toucher ou souris, dit | écrit ; en P2, **bloqué faute de lot**, pas faute de matériel : écart au §13.1 avec son coût | — |
| texte et méthode de saisie `[text]` | winit (`Ime`) | winit sous X11 et Wayland ; Android : **absent de winit** (W5) : chemin écrit, la connexion de saisie de la vue d'Android par `android-activity` (non vérifié), un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | winit sous macOS ; iOS : **absent de winit** (W5) : chemin écrit, la saisie de texte de la vue d'UIKit (protocole de saisie de touches) par la frontière d'Apple, un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | kit | Web : P8b | touches seules, la capacité dite absente | conçu sans être mesuré ; iOS et Android : **écart en P2** (§13.1), le champ de texte de P3b en dépend | un seul chemin |
| horloge de l'écran, signal de rythme `[clock]` | objet d'attente de DXGI (M5) ; fenêtré sous Windows 11 : horloge du compositeur (M4), par la frontière | Vulkan : attente de présentation (K2), heures de présentation (K1) quand lues ; Android : chorégraphe à chronologies (API 33, D1), rappel d'image (API 29) en repli | lien d'affichage de Metal (A3 ; présent sur tout le plancher, macOS 15, iOS et iPadOS 18, DEC-241, tvOS 18 et visionOS 2, DEC-252) ; l'espace immersif de visionOS : l'horloge des services de composition, par la boucle du casque (§3.17) | kit | Web : `requestAnimationFrame` (P8b) | minuteur du fil de présentation à la cadence nominale lue, sans heure visée | Metal : à mesurer ici (B1, B2) ; le reste conçu | `present.path.force[clock]` |
| présenter à une heure visée `[target_time]` | Windows 11 et WDDM 2.0 : chaîne d'échange de composition (M3 ; `gpu.md` §3.20, non vérifiée, `d3d12-L4`) ; sinon aucune : FIFO et objet d'attente | Vulkan : heure cible de `present_timing` (K1) ; Android 17 : idem ; sinon aucune | le lien d'affichage choisit l'instant (A3) ; **aucune heure visée tant qu'un lien sert la surface**, même en pause et même quand il ne sert que de signal (A6 ; `gpu.md` §3.20 demande 2 et P158, amendement 4, ligne 2 : refus `gpu.surface.target_time_with_link`) ; la présentation à une heure de Metal ne sert donc que sur une surface **sans lien** (`[clock]` forcé à `timer`, ou lien refusé à la création, §3.6) | kit | — | aucune heure : présentation à la prochaine synchronisation | conçu sans être mesuré ; Metal à mesurer ici (B2) | `present.path.force[target_time]` |
| heure d'affichage rapportée `[presented_time]` | statistiques d'images de DXGI (`gpu.md` §3.20) | heures passées de `present_timing` ; sinon fin de l'attente de présentation (dite estimée) | heure de présentation du drawable (`presentedTime`), lue sur les images gardées après leur présentation, à `acquire`, `link_update` ou `present`, donc une image plus tard au moins (`gpu.md` P149, amendement 5, ligne 13) ; une image lâchée par la borne de la garde, ou toutes avec `gpu.metal.presented_times = estimate`, dites `Estimated` | kit | — | fin de l'appel de présentation plus la période nominale, **dite estimée** dans chaque marqueur | Metal : à mesurer ici (C-7) ; le reste conçu | `gpu.metal.presented_times` (Metal) ; ailleurs un seul chemin par API |
| mode de présentation `[mode]` | `fifo` (intervalle 1) ; `immediate` (intervalle 0 et déchirure permise, S6) ; pas de `mailbox` dans DXGI : le modèle à bascule avec abandon en fenêtré en tient lieu (non vérifié) | Vulkan : FIFO, FIFO « le plus récent prêt » (K4), MAILBOX, IMMEDIATE, selon le pilote ; changement sans recréer si K3 est lue | synchronisation de la couche active (`fifo`), coupée en plein écran (`immediate`, macOS seulement) ; pas de `mailbox` | kit | — | `fifo` | conçu sans être mesuré ; Metal à mesurer ici (B2) | `present.mode` |
| fréquence variable `[vrr]` | déchirure permise et intervalle 0 en fenêtré comme en plein écran (S6) | Vulkan : genre de rafraîchissement lu par `present_timing` (K1) ; Wayland : selon le compositeur, non vérifié | ProMotion et écrans à plage : plage lue sur l'écran (A1), plage demandée au lien (A3) ; Adaptive-Sync d'un écran externe : en plein écran (étude S19, 2021, non relu) | kit | — | cadence fixe, pas de rendu entier de la cadence de l'écran | conçu sans être mesuré ; macOS (ProMotion) à mesurer ici (C-6) | `present.vrr.mode` |
| borne des images en vol `[in_flight]` | latence maximale de DXGI et objet d'attente ; compteurs GPU (`gpu.md`) | attente de la présentation N − k (K2) ; compteurs GPU | `preferredFrameLatency` du lien et taille du pool d'images (`present.layer_images`, règle k + 1, A7) ; compteurs GPU | kit | — | compteurs GPU seuls | Metal : à mesurer ici (B1) | `present.images_in_flight` |
| profil de sortie HDR `[hdr]` | espaces de couleur de DXGI, luminances de l'écran (`gpu.md` §3.20, demande 3 acceptée) | Vulkan : espaces de la chaîne et métadonnées (`gpu.md`) ; Wayland : gestion des couleurs par le pilote, non vérifiée | EDR : marge lue sur l'écran (A1, sûre), contenu étendu de la couche et son espace de couleur (`gpu.md` amendement 5, ligne 14 ; HDR10 et HLG bloqués d'ici le lot qui code la lecture de P191, `metal-pont-L1` seconde partie, `gpu.path_blocked`) ; iOS : marge non lue | kit | — | SDR, dit | macOS : vérifié à l'écran par `examples/p2-fenetre` ; le reste conçu | `present.hdr.profile` |
| caméra relue à l'exécution par la carte `[gpu_latch]` | règle de visibilité d'une écriture du processeur après la soumission : non lue (lot `presentation-L4`) | idem (Vulkan) | idem (Metal, mémoire partagée) | kit | — | caméra relue **juste avant la soumission** (§3.11) | écrit ; pris seulement quand son lot a lu la règle de son API | `present.late_latch.mode` |
| reprojection de rotation `[reprojection]` | passe finale composée (`gpu.md`, chemin `compose`) | idem | idem | kit | — | aucune (éteinte par défaut, T-LAT-14) | écrit, éteint ; B3 | `present.reprojection.mode` |
| outils de faible latence des fabricants `[vendor_latency]` | Direct3D 12 : bibliothèques des fabricants chargées au lancement (Reflex, Anti-Lag 2, XeLL ; DEC-156) ; Vulkan : `VK_NV_low_latency2`, `VK_AMD_anti_lag` | Vulkan : idem ; Android : aucun connu | aucun | kit | — | notre pilote de rythme (`engine`) | conçu sans être mesuré | `vendor_latency.mode` |
| attente précise du fil de présentation `[precise_wait]` | minuteur à haute résolution réveillable, par la frontière (dossier de `frame.md` §10), pris si B1 sous Windows le demande ; sinon le sémaphore de la bibliothèque standard (`park`), sans fil d'aide : le fil de présentation ne crée ni ne partage les fils d'aide de `frame.md` ; la règle 2 du §3.12 fait partir l'image au signal si sa précision ne laisse pas de gain | futex à échéance absolue (`rustix`, sûr) | sémaphore de la bibliothèque standard (`park`) | kit | — | `park` | macOS : à mesurer ici (B5) ; le reste conçu | `present.wait.method` |
| réglages système d'accessibilité `[accessibility]` (faits `platform.a11y.*`) | paramètres du système (frontière de Windows), relus sur l'avis `WM_SETTINGCHANGE` de sa fenêtre cachée | Linux : portail de réglages du bureau (par D-Bus), chemin écrit, un lot que `interface-de-jeu.md` (P3b) porte (§13.6) : **écart en P2** ; Android : réglages d'accessibilité du système par `android-activity` (non vérifié), même lot de P3b, même écart | macOS : réglages de l'espace de travail, par la frontière d'Apple, relus sur leur notification ; iOS : fonctions d'accessibilité d'UIKit (mouvement réduit, contraste, taille du texte), sûreté non vérifiée, lot `fenetre-L2` | kit | Web : requêtes de média (P8b) | faits absents, avec leur raison ; valeurs du projet | conçu sans être mesuré | — |
| zones sûres `[safe_area]` | sans objet sur un écran de bureau | Android : le rectangle du contenu que donne `android-activity` (non vérifié qu'il couvre l'encoche), lot `fenetre-L2` | iOS et iPadOS : les marges sûres de la vue d'UIKit ; Mac à encoche : les marges sûres de l'écran d'AppKit ; toutes deux lues sur le fil principal, sûreté non vérifiée, lot `fenetre-L2` | kit | — | zone entière, dite | écrit ; pris quand son lot a lu la règle ; d'ici là, zone entière dite | — |
| barrière de présentation d'une grappe `[present_barrier]` (T-PV-4, T-PV-5) | extension des fabricants, non lue | `VK_NV_present_barrier`, non lue | aucune connue | kit | — | aucune : retard affiché (T-PV-4) | écrit et bloqué sans le matériel ; P9c | — |
| casque `[xr]` | OpenXR (X1), la session par la frontière Direct3D 12 ou Vulkan de `gpu.md` (F33) | OpenXR (Linux, Android), la session par la frontière Vulkan de `gpu.md` (F33) | **visionOS** (et macOS 26, rendu d'un Mac vers un casque) : les services de composition d'Apple, leurs images et leur boucle par la frontière Metal de `gpu.md` (F34), la couche reçue d'une scène dont la voie n'est pas établie (C1 à C3, §3.17) ; macOS avant 26, iOS, iPadOS, tvOS : aucun casque, bloqué par son nom | kit | Web : WebXR, décidé en P8b | aucun | écrit et bloqué : sans casque ; **carte par carte**, tant que la liste du verrou de la frontière de la carte ouverte n'est pas vide (`gpu.md` §3.20, point 6 ; une carte ne s'ouvre jamais par la lecture d'une autre) ; sous visionOS, aussi tant que la voie de la couche n'est pas établie (écart au §13.1) | le module `xr` |

### 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres

**Le fil principal va à la boucle des événements, sur toutes les plateformes, par choix.**
winit exige le fil principal sous macOS, iOS et Android, et le permet ailleurs par une option
(W3) ; sous macOS et iOS, tout appel à une fenêtre venu d'un autre fil s'y exécute en bloquant
l'appelant (W4). Le design prend une règle unique, la même sur chaque plateforme : **seul le fil
principal parle au système de fenêtres** ; les autres fils envoient des demandes par une file.
Dès que le module `window` est présent, la façade crée le conducteur sur un fil dédié
(`frame.md` §3.5 le recommande ; amendement demandé pour qu'il le dise, §13.6) et donne le fil
principal à la boucle (demande à `core.md`, §13.6). La boucle sur un autre fil, là où winit le
permet, est écartée au §11 avec son coût.

| Fil | Créé par | Rôle et occupation (`ordonnanceur.md` §3.11, §3.19) | Classe | Plateformes | Ce qu'il fait | Au repos |
|-----|----------|------------------------------------------------------|--------|-------------|---------------|----------|
| `t3dd-window` (le fil principal) | le système ; attaché par le module `window` | `Main`, `Sleeping` | `window.pump_class` (`critical`) | toutes (Android : le fil d'`android_main`) | la boucle de winit : reçoit et date chaque événement, l'écrit dans son anneau ; applique les demandes de fenêtre ; relit les écrans sur avis ou sur événement ; **sous Apple, aussi** : les gestionnaires de GameController, le délégué du lien d'affichage que le système y appelle (code de la frontière Metal, aucun code de ce design : un dépôt dans le puits par `force_push`, qui remplace et lâche l'image d'avant si elle y attendait, puis l'`unpark` du fil de présentation, `gpu.md` §3.20 demande 2, amendements 4, ligne 1, et 8, ligne 1 ; P189 ; amendement 4 de ce design), les appels de la couche sur la surface que le fil de présentation lui prête (création et pose du lien, taille, destruction : `MainThreadToken`, `gpu.md` P154), les réglages du lien par son `DisplayLinkControl`, **sans prêt** (pause, reprise, latence, plage ; appliqués par `crates/t3dd_present/src/source/display_link.rs` de `presentation-L2`, appelé par `handoff.rs`, §3.6), les observateurs des écrans et de l'accessibilité ; **n'exécute aucune tâche du moteur** (sa boîte de réception reste vide). Ce partage retarde la réception d'un événement qui arrive pendant l'un de ces travaux : B6 publie le temps passé par genre de travail sur ce fil et l'écart qu'il ajoute à l'heure de réception | dort dans la boucle du système |
| `t3dd-conductor` | `spawn_dedicated`, puis attaché | `Conductor`, `Sleeping` (`frame.md` §3.5) | `critical` (`frame.md`) | toutes, dès que `window` est présent | celui de `frame.md` | son attente (`ConductorWaiter`) |
| `t3dd-present-<n>` | `spawn_dedicated`, un par sortie qui a une surface (fenêtre, hors écran ; la sortie d'un casque est servie par `t3dd-xr-frame`, ci-dessous, amendement 2) | `Service`, `Sleeping` | `present.thread_class` (`critical`) | toutes | possède la `GpuSurface` (la prête au fil principal sous Apple pour les appels de la couche, et la reprend) ; attend le signal de l'écran, borné (sous Apple, le délégué du lien le réveille par `unpark`, et chaque `park` de ce fil relit le puits par `link_update`, ci-dessous) ; calcule le départ de l'image ; appelle le sommeil de l'outil du fabricant quand il sert (`gpu.md` F31, refusé sur un worker de frame : ce fil est celui que `presentation.md` choisit, amendement 1 de `gpu.md` ligne 15) ; publie l'heure de son prochain départ (un mot atomique, que lit le fil des entrées brutes pour caler sa lecture de XInput en repli, ou de GameInput quand un seuil de réveil est posé (pas par défaut) ou que sa poignée est déclarée bloquée, §3.9) ; réveille le conducteur ; reçoit « image soumise », acquiert, présente, lit les heures d'affichage, écrit les marqueurs ; recrée la surface hors de l'image | attend son signal ou son réveil, borné ; signal en pause au repos : aucun réveil |
| `t3dd-input-pad` | `spawn_dedicated`, **seulement quand gilrs sert** (Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS s'il est forcé) | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` (`ordonnanceur.md`) | Linux ; Windows et macOS à la demande | possède l'objet de gilrs ; attend son événement suivant (borné par `input.pad.idle_wait_ms`, qui ne sert qu'à lire son jeton d'arrêt), le date, l'écrit dans son anneau | attend dans gilrs ; un réveil par `input.pad.idle_wait_ms` (table des réveils au repos, §6) |
| `t3dd-input-raw` | `spawn_dedicated` | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` | Windows | la boucle de messages d'une **fenêtre cachée de niveau supérieur** (une fenêtre de messages seulement ne reçoit pas les messages diffusés, M7) : inscrite aux entrées brutes de la souris et du clavier, lues par lots (M2), datées, écrites ; reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` (écrans et accessibilité) et l'avis d'arrivée d'un appareil de jeu ; **seul lecteur de GameInput** (amendement 12) : il charge son moteur d'exécution, prend son répartiteur et attend sa poignée avec ses messages ; réveillé par elle seulement, il exécute les rappels de GameInput sur lui-même, parcourt les lectures neuves de chaque manette et les écrit, datées par le système ; **en repli seulement** (GameInput absent), **seul lecteur de XInput** : tant qu'une manette XInput est branchée, il la lit juste avant chaque frontière de pas et chaque départ d'image (sa boucle attend ses messages avec un délai qui tombe à la lecture suivante), et au repos toutes les `input.pad.rest_poll_ms` ; **lancé dès que `window` est présent sous Windows**, et, sans `window`, seulement si le chemin des manettes est **nommé** (`native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, si bien qu'un serveur dédié ne charge ni GameInput ni fil (amendement 12, point 17 ; §3.19) ; même quand le chemin natif de la souris n'est pas pris (`input.mouse.path = winit` : il ne s'inscrit alors pas aux entrées brutes et ne reçoit que les avis) ; `input` éteint : le fil n'existe pas, et `window` relit écrans et accessibilité aux événements de la fenêtre et au réveil, comme sous Linux (§3.8) | dort dans la boucle de messages et la poignée de GameInput ; avec GameInput, aucun réveil sans lecture neuve ; en repli, ceux de XInput, s'il y a une manette (§6) |
| `t3dd-android-vsync` | `spawn_dedicated` | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` (`critical`) | Android | prépare son `Looper` du NDK, y reçoit les rappels du chorégraphe (D1), recopie la chronologie choisie dans la case du fil de présentation et le réveille | dort dans son `Looper` ; aucun rappel posé au repos |
| `t3dd-os-dialog` (amendement 14) | `spawn_dedicated`, à la demande d'une alerte ou d'une boîte de fichiers ; fini à la réponse | `Service`, `Sleeping` | `system_ui.os_dialog_class` (`background`) | Windows | **l'exception écrite à la règle « seul le fil principal parle au système de fenêtres »** : fait l'appel bloquant de la boîte du système, la poignée de la parente tenue vivante par un porteur de la fenêtre, puis écrit la réponse dans l'anneau de l'interface et finit (14.7) | n'existe pas au repos |
| `t3dd-xr-frame` | `spawn_dedicated`, à la création d'une session de casque | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` | là où un runtime OpenXR sert ; sous visionOS (et macOS 26), les services de composition (§3.17) | **le fil de présentation de la sortie du casque** (amendement 2) : il charge le chargeur, crée l'instance et la session (`create_xr_session` de `gpu.md`, ou `create_compositor_session` sous visionOS), qui ne quittent jamais ce fil, avec l'attente d'image, le flot (`XrFrameGate`) ou la boucle de la couche (`CompositorFrameGate`) et la surface du runtime ; attend le signal d'image du runtime, en fait la source d'horloge `XrRuntime` de `frame.md`, relit la pose prédite, commence l'image, acquiert, présente, finit l'image ; refait un appel refusé par `gpu.queue_busy` jusqu'à sa borne (§3.17) | attend le runtime ; le module `xr` éteint : le fil n'existe pas |

**Les fils qui ne sont pas les nôtres**, listés pour le rapport de chantier comme `gpu.md` §5
liste ceux des pilotes : les fils `gilrs` de la bibliothèque de manettes (macOS : la boucle de
l'IOHIDManager ; Windows, en repli seulement : l'interrogation toutes les 8 ms ; Linux : le branchement), d'après
son source (G2, GI10), **seulement là et tant que gilrs est lancé** — **un écart à la règle « les
bibliothèques tierces utilisent l'ordonnanceur du moteur »**, déclaré au §13.1 avec ce qui le
réduit (gilrs lancé à la demande, les chemins natifs sous Windows et Apple) ; ceux du moteur
d'exécution de GameInput (amendement 12) : **aucun pour ses rappels**, que le répartiteur rend à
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
plus n'est créé. Le lien d'affichage de Metal est créé par `gpu.md` sur la couche de la surface
et posé sur la boucle du fil principal, dans les modes communs (`gpu.md` §3.20, demande 2
acceptée), pour être servi aussi pendant un redimensionnement à la souris ; il livre chaque mise à
jour par un **délégué** de la frontière (pas par un bloc : `gpu.md` amendement 3, ligne 1) ; le
choix d'une boucle sur le fil de présentation est écarté au §11.

**Le réveil du fil de présentation par le lien, sous Apple** (`gpu.md` §3.20 demande 2, « Le
réveil du fil de présentation », §4, amendement 4, ligne 1 ; P156, P189 ; la demande de ce
design, **tenue**). Ce qui suit est propre à Metal : ailleurs il n'y a pas de lien, et le signal
vient de la source de la plateforme (table des chemins, ligne `[clock]` : objet d'attente de
DXGI, attente de présentation de Vulkan, chorégraphe recopié par `t3dd-android-vsync`, minuteur
de repli), chacune avec sa règle au §3.12 et son lot (`presentation-L2`).
- **Ce que ce design donne à `display_link`** : un `DisplayLinkSink { wake }`, le type de
  `gpu.md` §4, qui ne porte que la poignée `std::thread::Thread` du fil de présentation de la
  sortie. Ce fil existe avant sa surface (le cycle de vie du §3.7 : « demande de surface au fil de
  présentation ») ; sa demande de création, poussée dans la file des demandes, porte cette
  poignée (`PresentHandle::link_sink`, §4 ; une copie de la poignée, hors de l'image), et le fil
  principal la passe à `display_link(desc, sink, main)` à la création. Un fil de présentation
  neuf (rechargement de `present`, réouverture après une perte de la carte, §3.7) crée une
  surface neuve, donc un lien neuf, avec sa poignée à lui : aucun lien ne réveille un fil fini
  (s'il en restait un, le réveil s'y perd sans effet, P156).
- **Ce que le réveil a le droit de faire** : rien qui soit à nous. Le délégué, code de la
  frontière, fait (1) `force_push` de l'image et de ses deux heures dans le puits (une
  `ArrayQueue` d'une place, partagée avec la surface, `gpu.md` amendement 8, ligne 1 ; amendement 4
  de ce design) : **l'image la plus récente gagne**, et, si la place était prise, l'image d'avant,
  dont l'échéance est passée, est lâchée sans présentation et comptée (`link_replaced`), puis (2)
  `unpark` du fil de la poignée. **Aucun code de ce design ne tourne
  sur le fil principal à chaque image** : ni allocation, ni verrou, ni attente ne peuvent donc
  venir d'ici (sous Apple, `unpark` est un échange atomique, et un signal du sémaphore de
  `libdispatch` si le fil dort, sans allocation ni verrou : code source de la bibliothèque
  standard lu par `gpu.md`, un fait du code, pas un contrat ; essai
  `display_link_delegate_allocates_nothing`, réveil compris, à `metal-pont-L1`).
- **Comment l'image et ses deux heures arrivent** : le fil de présentation appelle
  `GpuSurface::link_update()`, qui fait un `pop` du puits, garde l'image de la mise à jour, **tenue**
  dans la surface, et rend `LinkUpdate { render_deadline, target_display }` (l'échéance de rendu,
  `targetTimestamp`, et l'heure d'affichage estimée, `targetPresentationTimestamp`, ramenées à
  l'horloge monotone ; leur base de temps : non vérifiée, `gpu.md`, lot `metal-L1`). La source de
  rythme du lien (`src/source/display_link.rs`, `presentation-L2`) en fait le `DisplaySignal` de
  l'image (§4) : V = `target_display`, E = `render_deadline` (§3.12) ; `acquire` rend ensuite
  l'image tenue, sans attente (§3.13). Une image tenue que remplace une mise à jour plus récente
  est lâchée sans présentation et comptée par la surface (P157, non vérifiée).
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
  P157 ; amendement 4), et le retour de la surface, qui fait lui aussi `unpark`, ramène le
  fil en (a), qui la lit : rien ne se perd sans être compté. Essai de ce côté :
  `present_thread_rereads_the_link_after_every_park` (§12).
- **Ce que paie une image** : sur le fil principal, le corps du délégué (un `force_push`, une
  comparaison-échange, et, place prise, la libération de l'image remplacée ; un échange atomique, et
  un signal du sémaphore quand le fil de présentation dort, ce qui est le cas ordinaire) ; sur le
  fil de présentation, un réveil et un `pop` par tour de boucle ; aucune allocation, aucun verrou
  (le même coût que le canal d'avant, amendement 4). Non mesuré : le retard du réveil et sa régularité sont relevés par B2
  (`bench/modes-de-presentation`) et `bench/pacing`. Comparé à un fil qui attendrait sur un canal
  borné à la place du puits (`recv_timeout`) : le verrou du canal pris à chaque image sur le fil principal, et une
  seule source attendue ; écarté par `gpu.md` (amendement 4, ligne 1), et ce design s'y tient.

**Sous Apple, la surface se prête au fil principal** (`gpu.md` §3.20 : tout appel de la couche,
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
sur le chemin `copy`, qui demande une image de sortie à la taille de la couche (`gpu.md` §3.20,
A12) : l'image rendue à l'ancienne taille n'y entre pas, et elle se compte `Lost(Recreating)` ;
sur le chemin `compose`, la passe finale la met à la nouvelle taille, et elle est présentée. Une
**image de la couche** prise avant le changement (tenue, ou donnée par le lien) et dont la taille ou
le format ne correspondent plus est lâchée par `present`, jamais tenue ni copiée
(`gpu.surface.image_stale`, `gpu.md` amendement 5, ligne 15 ; P84, P150) : ce design en prend une
autre et présente l'image rendue sur le chemin `compose` ; une seule reprise par tour (le fil
possède la surface : aucun changement de taille ne vient entre la reprise et la présentation) ;
sans lien, par une acquisition bornée, dans le même tour ; avec le lien, à sa mise à jour suivante,
une période plus tard ; sur `copy`, l'image rendue se compte `Lost(Recreating)` comme ci-dessus.
Essai `stale_layer_image_is_replaced_once` (§12).

**Quand un prêt arrive** : à la création de la surface, à chaque changement de taille ou
d'échelle, et à la destruction ; **jamais pour régler le lien d'affichage** (pause, reprise,
latence k, plage) : ces réglages passent par le **`DisplayLinkControl`** que rend
`display_link(desc, sink, main)` (`gpu.md` §3.20 demande 2, §4, amendement 3, ligne 1 : la demande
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
  (`OutputStage::rest(true)`, un refus faute de neuf ; §3.12, « Le repos de l'étage », amendement 11)
  sans demande datée en attente, ou quand la fenêtre est occultée, cachée ou réduite, ou en veille ;
  la **reprise** quand le conducteur l'en sort (`rest(false)`, au premier neuf, quel qu'il soit), à
  une demande datée en attente, ou à l'exposition. Le fil principal applique **l'état voulu le plus
  récent** (le mot d'état de l'étage), jamais une suite de bascules ; la **latence** à
  chaque bascule de k (§3.12) ; la **plage** à chaque changement de plafond (`present.cap_hz`,
  `present.vrr.mode`) ou d'écran (§3.8) ;
- **les bornes** : la latence n'admet que **1 ou 2 images** (`APPLE_LINK_LATENCY_FRAMES`, constante
  imposée par l'API, `gpu.md` §9) : c'est exactement k, que `present.images_in_flight` borne déjà à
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
    présentation à une heure s'excluent, `gpu.md` amendement 5, ligne 15 ; ce design n'appelant
    `display_link` qu'à la création, avant toute présentation, ce code n'y vient pas) : la surface reste
    **sans lien**, la sortie prend la source de repli `Timer` de la ligne `[clock]`, l'image
    s'acquiert bornée (§3.13), et la présentation à une heure redevient permise (aucun lien ne
    sert, §3.13) ; dit par `present.path.list` (`clock: timer (link_refused: <code>)`) et
    `present.mode_changed` ;
  - une **file des demandes pleine** (`window.request_capacity`) au moment d'un réglage : le fil
    de présentation garde la dernière valeur voulue de chaque réglage (pause, latence, plage : une
    case chacun, la plus récente l'emporte) et réessaie à son tour de boucle suivant, compté
    (`link_setting_retried`) ; d'ici là, un lien qui devait se mettre en pause tourne encore et
    réveille le fil de présentation, ce qui fait justement revenir le réessai dans la période
    suivante.
Coût : un message au lien par réglage, rien par image ; un prêt de la surface (un aller-retour
entre deux fils) seulement à la création, au redimensionnement et à la destruction, jamais en jeu à
taille fixe ; non mesuré, B2 le chiffre.

**Où vit la couche, sous AppKit** (`gpu.md` §3.20, amendement 2, ligne 17 ; P170). Ce design donne à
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
`presentation-L1`). **La limite que `gpu.md` laisse au mainteneur** (sa question 11) : une vue qui
héberge déjà une couche posée par son propriétaire ne doit pas recevoir de sous-vue, et rien ne la
reconnaît ; d'ici sa réponse, la limite est acceptée (son option (a)). Pour ce design, cela veut
dire : **aucun de ses ponts natifs ne pose de couche sur une vue** (la frontière d'Apple ne lit que
GameController, des notifications et des marges sûres) ; la seule vue donnée à `gpu.md` est celle de
winit, adossée ; une vue d'éditeur (P3b) qui hébergerait sa couche ne doit pas être donnée à une
surface. La question est rappelée au §13.4.

**Qui crée, recrée et détruit la surface.**

| Opération | Fil | Pourquoi |
|-----------|-----|----------|
| créer la `GpuSurface` d'une fenêtre, et son lien d'affichage | partout par `create_surface(target, desc)` (`gpu.md` §4, amendement 5, ligne 16 (c)) : la taille de l'historique des heures d'affichage de la surface y est mise par `t3dd_gpu` depuis `gpu.timing.history_images`, dont la règle lit notre fait `display.max_refresh_hz` (§3.8), et la surface la garde jusqu'à sa fin ; Apple : `t3dd-window`, avec son `MainThreadToken` (sous AppKit, la frontière Metal crée sa vue fille sous les sous-vues de la vue reçue ; sous UIKit, une sous-couche ; puis `configure`, `display_link(desc, sink, main)` avec le `DisplayLinkSink` du fil de présentation, quand la ligne `[clock]` prend le lien, à partir de `presentation-L2` : `presentation-L1` ne pose aucun lien), puis la surface passe au fil de présentation ; ailleurs : `t3dd-present-<n>` | `gpu.md` §3.20 (P154, P155 ; amendement 4, ligne 1) ; `GpuSurface: Send` (amendement 1 de `gpu.md`, ligne 10) |
| acquérir, présenter, lire les heures et les comptes | `t3dd-present-<n>` | `gpu.md` §3.20 : `GpuSurface` n'est pas `Sync`, ses méthodes prennent `&mut self` |
| recréer (taille, échelle, écran, chaîne périmée) | **toujours en deux temps sous Apple** : `resize_layer(extent, main)` sur `t3dd-window` (surface prêtée : il repose le cadre de la vue fille et la taille de la couche), puis `recreate` sur `t3dd-present-<n>` ; ailleurs : `t3dd-present-<n>` seul, entre deux présentations | `gpu.md` §3.20, « Recréer, sur quel fil, sans attente », et sa demande 1 acceptée |
| régler le lien d'affichage (pause, reprise, latence k, plage) | Apple : `t3dd-window`, par le `DisplayLinkControl` (`set_paused`, `set_latency`, `set_rate_range`), **sans prêt de la surface** | `gpu.md` §3.20, §4, amendement 3 ligne 1 ; P154, P155 |
| détruire | Apple : **`t3dd-window` détruit lui-même la surface, quelle que soit la cause** : la fermeture de la fenêtre et l'arrêt du moteur ou de `window`, qui ferment la fenêtre, et les quatre fins qui la **gardent** (la perte de la carte, l'arrêt de `present`, son rechargement, la fin du fil de présentation sur une erreur ou une panique : §3.7, « Les fins de la surface qui gardent la fenêtre »). Le fil de présentation lui prête la surface sans la reprendre, par la case de prêt de la fenêtre (lot `presentation-L1`, `loan.rs`) ; si le fil de présentation finit pendant un prêt, le fil principal, qui tient alors la surface, la détruit au lieu de la rendre (le mot « orpheline », §3.7) ; sous iOS, à l'arrêt du moteur, le fil principal la détruit directement, sans remise (§3.7) ; la destruction, sur le fil principal, **invalide d'abord le lien** (`invalidate()` : plus aucun appel du délégué), lâche son délégué, retire la vue fille (ou la sous-couche) et rend son entrée de la table du fil principal de la frontière (`gpu.md` §3.20, amendement 3, lignes 1 et 7 ; P154, P170) ; **puis** la surface lâche son porteur de la fenêtre ; puis, seulement si la fenêtre se ferme, le fil principal lâche le sien, et la fenêtre native est détruite. **Ce design ne lâche pas une surface d'Apple sur un autre fil**, avec une seule limite, dite : un processus qui s'arrête net (profils `panic = "abort"` des outils et des bancs, `07-conventions-rust.md` ; ou une panique pendant une panique) ne détruit rien, et le système reprend tout à la fin du processus. Hors de cette limite, celle que `gpu.md` dit pour une surface lâchée ailleurs (le lien et la vue fille finis au premier appel suivant de la frontière sur le fil principal, la dernière image visible d'ici là) n'arrive pas par ce design (essais `apple_surface_destroyed_on_main_thread`, `failed_present_thread_hands_its_surface_to_the_main_thread`) ; ailleurs : `t3dd-present-<n>`, toujours **avant** que le fil principal lâche la fenêtre native (§3.7) | `gpu.md` §3.20, invariant 4 de son §10 |

**Aucun fil de l'image n'attend.** Les workers de frame n'appellent ni le système de fenêtres,
ni une acquisition, ni une présentation, ni GameInput, ni XInput : ils lisent des anneaux et des mots
atomiques. Les seules attentes de ce design sont sur `t3dd-window` (le système),
`t3dd-present-<n>` (bornées, §3.13), `t3dd-input-pad`, `t3dd-input-raw`, `t3dd-android-vsync`,
`t3dd-xr-frame` (le système, bornées par leur arrêt).

