# presentation — Frontières non Rust … Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086) (partie 2/3)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086)

**La surface est dérivée du design, puis arrêtée.** Rien d'autre n'est public dans une
crate-frontière ; une fonction nouvelle n'y entre qu'avec sa ligne dans la table de recoupement et
ses lignes dans l'audit. Les appels au système faits **hors** des frontières, par des bibliothèques
sûres, sont listés aussi, pour que chaque verbe adressé au système dans le corps du design ait sa
ligne.

**Les fonctions.** 15 fonctions : 5 pour Windows (FW1, FW2, FW4, FW5, FW6 ; FW3 est retirée,
XInput passant par `rusty-xinput`, sûr), 4 pour Apple (FA1 à FA4), 3 pour Android (FN1 à FN3),
3 pour OpenXR (FX1, FX2, FX4 ; FX3 et FX5 sont retirées, la session et la chaîne d'images passant
aux crates-frontière de `gpu.md`, question 8 (a), DEC-251, amendement 1). **L'amendement 12 en
ajoute trois pour Windows** (GameInput, DEC-268) : FW7 et FW8, codées par `entrees-gameinput` ; FW9
(les vibrations), écrite ici et codée en P7 avec la commande du retour de force : **18 fonctions**,
dont 16 codées en P2 d'office, FW1 seulement si B1 sous Windows la demande, et FW9 en P7.

| # | Fonction sûre de la frontière | Ce qu'elle fait |
|---|-------------------------------|-----------------|
| FW1 | `HighResWait::new()`, `wait_until(deadline)`, `waker() -> HighResWaker` (`wake()`) | minuteur à haute résolution et événement attendus ensemble ; réveillable ; **pris seulement si B1 sous Windows le demande** (dossier de `frame.md` §10) |
| FW2 | `RawInputLoop::run(sink, stop, due: &mut dyn FnMut(Nanos) -> Option<Nanos>, extra: Option<&mut dyn LoopSource>)`, `RawStop::stop()`, `registration_ok() -> bool` ; `LoopSource`, un trait **scellé** (seule la crate en fait : sa poignée est d'un type dont seule la crate a le constructeur), écrit par `win32-pont-L1` avec une source d'essai ; `signaled` rend `Rearm` (`Wait`, `Again` ou `StopWaitingHandle`, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) point 11 ; une poignée qu'on n'attend plus ne l'est plus pour la session) | sur le fil appelant (`t3dd-input-raw`) : attend ses messages, son arrêt et, quand `extra` est donnée (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) : GameInput, par `GameInputSession::source(&mut self, sink: &mut dyn PadSink, quota_us: u64)`), sa poignée, **ensemble**, avec un délai qui tombe à l'échéance que rend `due` (la lecture visée suivante, de XInput en repli ou de GameInput sous un seuil de réveil non nul ou une poignée bloquée, faite par `due` lui-même, en Rust sûr, hors de la frontière ; `None` : aucun délai), délai calculé par la frontière, saturé ; la poignée signalée, il appelle la source (pour GameInput, FW8) ; **la source rend `Again`** (il reste du travail en file) : l'attente suivante a un délai nul (messages et arrêt lus, jamais bloquée) et la source est rappelée même sans signal ; **`Wait`** : l'attente reprend normalement ; la boucle dit à la source si sa poignée était déjà levée à l'entrée dans l'attente (une attente à délai nul sur la seule poignée la précède, **seulement juste après un passage de la source** qui a rendu `Wait` : une fois par passage de GameInput, jamais pour un message de la souris ; `signaled(immediate)`) ; la source peut aussi demander que sa poignée ne soit plus attendue (poignée déclarée bloquée, §3.9), la boucle ne gardant alors que messages, arrêt et `due` ; initialise l'appartement WinRT du fil, crée une **fenêtre cachée de niveau supérieur**, inscrit la souris et le clavier aux entrées brutes, lit l'entrée courante puis le reste par lots (M2), s'inscrit aux avis d'arrivée des appareils de jeu, reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` et les écrit comme avis ; désinscriptions et destruction à la fin |
| FW3 | — (retirée : XInput par `rusty-xinput`, hors frontière, §10) | — |
| FW4 | `CompositorClock::load() -> Result<CompositorClock, Blocked>`, `wait(timeout) -> ClockOutcome` | horloge du compositeur de Windows 11, chargée par son nom (M4) ; `Occluded` rendu quand l'écran est éteint |
| FW5 | `display_rates(retries) -> DisplayRates` | cadences exactes (numérateur, dénominateur) des écrans actifs, avec leur nom de périphérique pour les rattacher aux écrans de winit ; au plus `retries` essais si la configuration change entre deux requêtes |
| FW6 | `accessibility() -> AccessibilityRead` | mouvement réduit, haut contraste, lecteur d'écran actif (paramètres du système) ; la taille du texte vient de `UISettings`, sûr, hors frontière, lu sur le fil de FW2 |
| FW7 (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | `GameInputSession::open(source: RuntimeSource, slots: u16, wake_threshold: f32, stuck_wakes: u32) -> Result<GameInputSession, PadRuntimeMissing>`, `runtime() -> RuntimeInfo`, sa destruction | sur `t3dd-input-raw` : cherche les moteurs d'exécution dans les trois dossiers de la règle (GI4), lit leur version de fichier, les essaie **dans l'ordre** (le plus récent d'abord ; à version égale, celui du jeu, l'installé, celui de Windows ; ou le seul que `source` force), chacun par son chemin complet, jusqu'au premier qui donne l'interface v4 (`GameInputInitialize`, GI6) ; **le premier moteur qui a servi reste celui du processus** (une donnée simple gardée pour le processus : son origine et sa version ; jamais une poignée ; un candidat chargé qui a échoué reste chargé et n'est plus jamais appelé, PW49) : une réouverture le reprend par le même chemin, et refuse un autre (`RuntimeFixedForProcess`) ; épingle l'état des rappels, prend le répartiteur et sa poignée, **puis** pose le rappel d'appareils et le rappel de lecture (manettes et contrôleurs ; le seuil, si l'en-tête l'a), réserve la table de `slots` cases ; `PadRuntimeMissing` dit pourquoi (`NoRuntime`, `ApiRefused`, `WrongMachine`, `LoadFailed(code)`, `RuntimeFixedForProcess`), avec la liste des candidats essayés ; la destruction défait tout dans l'ordre du §6, **sauf la bibliothèque, jamais déchargée** (invariant 1, PW47) ; `GameInputSession` n'est pas `Send` |
| FW8 (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | `GameInputSession::drain(&mut self, sink: &mut dyn PadSink, quota_us: u64) -> DrainReport`, `GameInputSession::source<'a>(&'a mut self, sink: &'a mut dyn PadSink, quota_us: u64) -> PadLoopSource<'a>` (un type nommé, qui fait `LoopSource` ; `GameInputSession`, nommée `GameInputPads` avant la troisième conformité, renommée pour ne pas porter le nom de la table des états de `t3dd_input`) ; `PadSink { attached(slot, &PadInfo), reading(slot, at_us, &PadState), detached(slot), history_lost(slot, &PadState) }` | appelée par FW2, par la source, à la poignée signalée, à un `Again`, ou à une visée : **une** tranche de `Dispatch` (les rappels marquent les cases), puis, pour chaque case marquée, chaque lecture suivante de l'historique, passée à `sink` comme une simple valeur (heure en microsecondes de GameInput, boutons, gâchettes, manches) ; rend ce que `Dispatch` a dit du travail restant (`work_left`, d'où `Rearm::Again`), le compte des passages vides de suite (FW2 lui dit, par `signaled(immediate)`, si la poignée était déjà levée à l'entrée dans l'attente ; tout passage, qu'il vienne d'un tel retour ou d'un `Again`, qui ne livre ni lecture ni avis en est un, point 25 ; `handle_stuck` au-delà de `stuck_wakes` de suite, d'où la demande de ne plus attendre la poignée), et la paire d'horloges du réveil (l'heure courante de GameInput, puis l'horloge monotone) ; aucune valeur native ne sort |
| FW9 (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) ; codée en P7) | `GameInputSession::set_rumble(slot, motors: [f32; 4])` | sur `t3dd-input-raw` : applique l'état voulu des quatre moteurs, bornés de 0 à 1 (GI9) ; écrite ici pour que P7 n'ait pas à rouvrir l'audit ; **pas de code en P2** (pas de code mort) |
| FA1 | `GcWatch::start(mtm, sink) -> Result<GcWatch, GcError>` | observateurs de branchement de la souris, du clavier et des manettes, gestionnaires posés sur chaque appareil avec la file principale, chaque événement écrit par `sink` (heure de l'événement si la fiche la donne, sinon réception) |
| FA2 | destruction de `GcWatch` (sur le fil principal) | gestionnaires retirés, observateurs retirés, appareils lâchés, dans cet ordre |
| FA3 | `accessibility(mtm) -> AccessibilityRead` | réglages de l'espace de travail ; **si leur fiche les marque sûres, cette fonction quitte la frontière** pour `t3dd_platform` (lot `apple-pont-L1`) |
| FA4 | `ScreenWatch::start(mtm, sink) -> Result<ScreenWatch, GcError>`, sa destruction | sur le fil principal : observe le changement des écrans (A5) et celui des options d'affichage de l'accessibilité, et écrit un avis par `sink` ; retire ses observateurs à sa destruction |
| FN1 | `ChoreographerLoop::run(sink, stop, slots)` | sur le fil appelant (`t3dd-android-vsync`) : `Looper` du NDK, chorégraphe, rappel de cadence (API 30), rappels d'image à chronologies (API 33) ou d'image (API 29), chargés par leur nom ; table de `slots` cases pour l'état des rappels |
| FN2 | `LooperStop::stop()` | réveille la boucle et lui demande de finir (après le rappel en attente) |
| FN3 | `VsyncRequest::request()`, `set_paused(bool)` | depuis un autre fil : demande le rappel suivant (posé par la boucle elle-même), ou met en pause |
| FX1 | `XrRuntime::load() -> Result<XrRuntime, XrError>` | chargement du chargeur OpenXR |
| FX2 | `create_instance(app, extensions) -> Result<XrInstance, XrError>`, `XrInstance::instance(&self) -> &openxr::Instance`, `XrInstance::system(&self) -> openxr::SystemId` | instance OpenXR 1.1 ; l'extension de liaison : sous Vulkan, `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon `XR_KHR_vulkan_enable2` ; sous Direct3D 12, `XR_KHR_D3D12_enable` (amendement 2, `gpu.md` §3.20 point 2) ; l'instance se prête à `create_xr_session` de `gpu.md` |
| FX3 | — (retirée : la création de la session et sa liaison graphique passent aux crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`, question 8 (a), DEC-251, amendement 1) | — |
| FX4 | `FrameLoop::new(waiter: openxr::FrameWaiter)`, `wait() -> XrFrameTiming`, `blend_modes(&XrInstance)` | l'attente d'image du runtime (l'heure d'affichage prédite, la période prédite, l'image à dessiner ou non), les modes de mélange annoncés ; elle reçoit de `gpu.md` l'attente telle quelle (`XrSessionParts::waiter`), **pas le flot** : le début et la fin d'une image passent par `XrFrameGate`, et les vues se situent par l'enveloppe `XrSession`, tous deux de `gpu.md`, appelés par `t3dd_xr` (amendement 2 ; une crate-frontière n'emploie aucune crate du moteur) |
| FX5 | — (retirée : la chaîne d'images du runtime, faite d'objets natifs de la carte, passe à `gpu.md`, qui la tient derrière `SurfaceTarget::Runtime` ; question 8 (a), DEC-251) | — |

**La table de recoupement : chaque section du design, ce qu'elle demande au système, et ce qui le
porte.** Je l'ai refaite en relisant le design section par section après la conformité, lots du
§14 compris.

| Section | Ce qu'elle demande au système | Ce qui le porte |
|---------|-------------------------------|-----------------|
| §3.6 fils | attacher le fil principal ; créer les fils dédiés | `ordonnanceur.md` (sûr) |
| §3.6, §3.7 | créer la boucle, créer, régler, détruire une fenêtre, la montrer, la cacher, la réduire, l'agrandir, demander le focus ou l'attention, réveiller la boucle, lire ses poignées | winit (sûr) ; `raw-window-handle` (sûr) |
| §3.6 | sous Apple, les appels de la couche (création, vue fille sous AppKit, taille, échelle, lien d'affichage, destruction) sur la surface prêtée | `gpu.md` F21 avec `MainThreadToken` (sûr pour nous ; P154, P155) |
| §3.6 | sous Apple, les réglages du lien (pause, reprise, latence, plage) sans prêt de la surface ; le réveil du fil de présentation par le délégué du lien et la lecture de ses heures | `gpu.md` F21 : `DisplayLinkControl` (amendement 3, ligne 1), `DisplayLinkSink` et `link_update` (amendement 4, ligne 1) ; le délégué et ses marqueurs sont à `gpu.md` (P156, P186 à P189), aucun ici |
| §3.7 | fenêtre retirée et rendue par le système (Android) ; entrée en arrière-plan (iOS) ; sortie de la boucle sous iOS | winit (sûr : `suspended`, `resumed`, `Occluded`, `exiting`) |
| §3.8 | lister les écrans, leur échelle, leur cadence en millihertz, leurs modes | winit (sûr) |
| §3.8 | intervalles de cadence, marges EDR (macOS) | `objc2-app-kit`, `NSScreen` (sûr, A1) |
| §3.8 | cadences exactes (Windows), essais bornés | FW5 |
| §3.8 | avis de changement des écrans (Windows) | FW2 (`WM_DISPLAYCHANGE` à la fenêtre cachée) |
| §3.8 | avis de changement des écrans (macOS) | FA4 |
| §3.8 | luminances de la sortie (Windows), espaces de la chaîne (Vulkan) | `gpu.md` §3.20 (demandes 3, 4 acceptées) |
| §3.9 | événements de clavier, souris, molette, toucher, texte ; souris brute ; focus ; verrou et recentrage du curseur | winit (sûr) |
| §3.9 | entrées brutes tamponnées (Windows) ; arrêt de leur fil ; vérifier l'inscription ; avis d'arrivée d'un appareil de jeu | FW2 |
| §3.9 | souris, clavier, manettes d'Apple et leurs branchements | FA1, FA2 |
| §3.9 | manettes par gilrs | gilrs (sûr) |
| §3.9 | manettes d'Android | winit et `android-activity` (sûrs) ; leur chemin exact n'est pas lu (lot `fenetre-L2`) |
| §3.9, §3.10 | (repli) lire une manette XInput ; les cases vides à l'avis d'arrivée | `rusty-xinput` (sûr, G4 ; source lu par `entrees-L4`) |
| §3.9, §3.10 (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | charger GameInput, son répartiteur, ses rappels ; attendre sa poignée ; lire chaque lecture et chaque avis d'appareil | FW7, FW8, FW2 |
| §3.9 (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) ; P7) | les vibrations d'une manette par GameInput | FW9 |
| §3.9 | demander à winit de ne plus écouter les événements d'appareil | winit (sûr) |
| §3.12 | attente précise du fil de présentation (Linux, Android ; Apple) | `rustix` (sûr) ; `park` (sûr) |
| §3.12 | attente précise (Windows) | FW1 (si B1) ; sinon `park` (sûr) |
| §3.12 | signal de rythme : lien d'affichage, objet d'attente, attente et heures de présentation, chaîne de composition | `gpu.md` F21 (amendement 1, lignes 11 à 14 ; amendement 4, lignes 1 et 2 pour le lien : son réveil, ses heures, le refus de l'heure visée) |
| §3.12 | signal de rythme : horloge du compositeur (Windows 11 en fenêtré) | FW4 |
| §3.12 | signal de rythme : chorégraphe (Android) ; mise en pause | FN1, FN2, FN3 |
| §3.13 | acquérir, présenter, recréer, lire les heures et les comptes | `gpu.md` F21 (sûr pour nous) |
| §3.13 | occultation sous Windows (horloge du compositeur) | FW4 |
| §3.14 | jalons du jeu | aucun appel au système (écritures atomiques) |
| §3.15 | marqueurs, sommeil et mode des outils des fabricants | `gpu.md` F31 (amendement 1, ligne 15) |
| §3.17 | runtime, instance, attente d'image, modes de mélange ; la session, son début et sa fin d'image, ses vues situées et les images du runtime sont à `gpu.md` (F33, question 8 (a), amendement 7) ; sous visionOS, la couche, sa boucle, ses textures et la pose de l'appareil sont à `gpu.md` (F34, et la demande du §13.6) ; la scène qui donne la couche n'est pas établie (§3.17) | FX1, FX2, FX4 ; `gpu.md` F33, F34 (sûrs pour nous) |
| §3.18 | réglages d'accessibilité (Windows), relus sur `WM_SETTINGCHANGE` | FW6, FW2 |
| §3.18 | taille du texte (Windows) | `UISettings` de `windows` (sûr), lu sur `t3dd-input-raw`, dont FW2 a initialisé l'appartement WinRT (PW28) |
| §3.18 | réglages d'accessibilité (macOS), relus sur leur notification | FA3, FA4 |
| §3.18 | accessibilité d'iOS ; zones sûres (iOS, Mac à encoche, Android) | `objc2-ui-kit`, `objc2-app-kit`, `android-activity` : sûreté non lue (lot `fenetre-L2`) ; une lecture non sûre devient une fonction neuve de la frontière d'Apple, avec ses lignes ici, avant d'être écrite |
| §3.18 | curseur : visibilité, confinement, verrou, forme | winit (sûr) |
| §3.5 (`[pen]`, `[text]`, `[accessibility]`), §13.1 | stylet (messages de pointeur de Windows, événements de tablette d'AppKit, crayon d'UIKit, axes de pression d'evdev, genre d'outil d'Android) ; saisie de texte d'iOS et d'Android ; accessibilité de Linux (portail du bureau) et d'Android | **portés par un lot de P3b** (`interface-de-jeu.md`, §13.6) ; **aucune fonction ici** : chacun aura sa fonction de frontière et ses lignes d'audit dans ce lot-là |
| §3.20 | les réalisations d'une console | le dépôt du constructeur, sous sa licence ; rien ici |
| §9 | `input.device.list` (noms des appareils bruts) ; `window.display.reread` | FW2 ; winit, FW5 |
| §12 | essais des frontières | toutes |
| §14 | lots des frontières | FW1, FW2, FW4 à FW6, FA1 à FA4, FN1 à FN3, FX1, FX2, FX4 selon le lot ; FW7, FW8 par `entrees-gameinput` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) |

**La relecture de l'annexe contre la table de recoupement** (refaite le 2026-11-27 après la
conformité) : chaque fonction F du design a sa ligne ; chaque ligne F est employée par au moins une
section ; chaque ligne F a au moins une précondition ci-dessous.

