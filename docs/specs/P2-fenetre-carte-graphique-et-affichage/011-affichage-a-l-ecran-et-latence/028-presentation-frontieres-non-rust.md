# presentation — Frontières non Rust … Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086) (partie 1/3)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### Frontières non Rust

Parler au système de fenêtres, aux entrées et au rythme de l'écran, c'est appeler du code qui n'est
pas du Rust. Ce design n'en écrit qu'**à quatre endroits**, et seulement là où aucune bibliothèque
sûre ne fait le travail : tout le reste passe par winit, gilrs, `rusty-xinput` (G4), `objc2-app-kit`
(fonctions marquées sûres, A1), les projections WinRT de `windows` (sûres) et les frontières de
`gpu.md`. Les trois
écrits de DEC-083 suivent ; le design **propose**, l'agent qui conduit le chantier inscrit s'il le
juge, dossier fait (DEC-086).

**Ce qui a été cherché, le 2026-11-27** (requêtes sans nom de projet) : « winit event timestamp OS
timestamp » ; « gilrs-core macos thread CFRunLoop IOHIDManager source » ; « Rust crate safe wrapper
Windows raw input GetRawInputBuffer » ; « CAMetalDisplayLink preferredFrameLatency
targetPresentationTimestamp » ; « Microsoft GameInput PC NuGet redistributable license » ; après la
conformité : « rusty-xinput crate XInputGetState safe wrapper docs.rs » (et les fiches de
`rusty-xinput`, de `gilrs-core` et de son chemin XInput), la fiche `NSNotificationCenter`
d'`objc2-foundation`, les pages de Microsoft sur les fenêtres de messages et `WM_DISPLAYCHANGE` ;
puis lecture des fiches crates.io et docs.rs des pistes, des sources de `gilrs-core`, et de la
documentation d'Apple, de Microsoft, d'Android et de Khronos du §3.2. **Le 2026-11-30, pour
GameInput (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), DEC-268)** (requêtes sans nom de projet) : « Microsoft.GameInput NuGet
package version redistributable » ; « GameInput Rust crate bindings gameinput-rs crates.io » ;
l'API de crates.io sur les noms `gameinput`, `game-input`, `gameinput-sys`, `gameinput-rs`,
`windows-gameinput`, `microsoft-gameinput`, `game_input`, `gameinput-bindings` et la recherche
« gameinput » ; le source de `windows` 0.62.2 et de `gilrs-core` 0.6.8 dans le cache de la machine ;
la documentation de Microsoft (GI1 à GI9).

| Piste sans `unsafe` à notre charge | Source (consultée le 2026-11-27) | Ce qu'elle fait | Pourquoi elle ne convient pas |
|------------------------------------|----------------------------------|-----------------|-------------------------------|
| winit seul | W1 à W7 | fenêtres, événements, souris brute, sûr | aucune heure du système (W7) ; pas de manettes ; sous Windows, il inscrit lui-même les entrées brutes non tamponnées sur le fil de sa fenêtre (une seule fenêtre par classe, M1) |
| gilrs seul | G1, G2 | manettes, sûr | jusqu'à 8 ms d'âge sous Windows, trois fils à lui, heure murale (G2) ; aucune souris ni clavier |
| `multiinput` 0.1.0, `wita`/`witas`, `raw-input` 0.0.1-alpha.2, `winsafe_input_manager` 0.1.0 (entrées brutes de Windows) | https://docs.rs/crate/multiinput/0.1.0 ; https://docs.rs/crate/witas/latest/source/src/raw_input.rs ; https://docs.rs/raw-input/latest/raw_input/all.html ; https://docs.rs/crate/winsafe_input_manager/latest/source/src/ | lectures d'entrées brutes, ou une bibliothèque de fenêtres qui les porte | `multiinput` date de 2020 (édition 2015) ; `raw-input` est une version alpha, documentée à environ un cinquième ; aucune n'est établie pour la lecture **tamponnée** (M2) ; `witas` est une bibliothèque de fenêtres entière, à côté de winit, pas une lecture ; `winsafe_input_manager` n'est pas une lecture d'entrées brutes |
| **XInput** : `rusty-xinput` 1.3.0 | G4 | lecture de XInput derrière une interface sûre, la bibliothèque chargée à l'exécution | **retenue** : FW3 sort de la frontière ; sous réserve de la lecture de son source par `entrees-L4` (chargement de la bibliothèque, marques de sa poignée) |
| XInput par l'option `xinput` de `gilrs-core` | G3 | XInput derrière gilrs | son fil interroge toutes les 10 ms et sonde les cases vides chaque seconde (G3) : l'âge et les réveils au repos que ce design retire |
| XInput par les liaisons de `windows` | https://microsoft.github.io/windows-docs-rs/ | l'appel du système | une fonction non sûre (pointeur d'état) : une frontière à nous, alors qu'une crate sûre existe |
| `thindx-xinput` | https://docs.rs/crate/thindx-xinput/latest/source/src/dll/imports.rs | liaisons de XInput | une version de prépublication datée (0.0.0-2024-02-04) : non retenue pour une dépendance |
| `objc2-game-controller` 0.3.2 seule | A2 | les types de GameController | les gestionnaires et les lectures de boutons y sont **non sûrs** (A2) : il faut une frontière, petite |
| `objc2-foundation` 0.3.2, `NSNotificationCenter` (écrans, accessibilité de macOS) | https://docs.rs/objc2-foundation/latest/objc2_foundation/struct.NSNotificationCenter.html | les observateurs de notifications | les deux façons d'ajouter un observateur y sont **non sûres** (`addObserver_selector_name_object`, `addObserverForName_object_queue_usingBlock`) : FA4, dans la frontière d'Apple |
| `objc2-quartz-core`, lien d'affichage | A4 | création, délégué, pause sûrs | sa pose sur une boucle est non sûre (A4) et il vit avec la couche de la surface : il est dans la frontière Metal de `gpu.md` (§3.20, `display_link`), pas dans une frontière de ce design |
| `ndk` 0.9.0 | https://docs.rs/ndk/latest/ndk/ | boucle `Looper` du NDK, fenêtre native | **aucun module du chorégraphe** dans la liste de ses modules : il faut une frontière pour lui |
| `std::thread::sleep`, `park_timeout`, `spin_sleep`, `wait_on_address` (attente précise sous Windows) | le dossier de `frame.md` §10 (2026-11-18) | sommeil précis ou réveillable, pas les deux | repris tel quel : la frontière de Windows porte le minuteur réveillable **seulement si** B1 sous Windows montre que le repli sûr ne tient pas son seuil (DEC-086) |
| projections WinRT de `windows` (`UISettings`, Windows.Gaming.Input) | https://microsoft.github.io/windows-docs-rs/ | sûres en Rust | gardées hors frontière : la taille de texte vient de là ; Windows.Gaming.Input reste à gilrs, dans le repli ; **pour les manettes, il ne remplace pas GameInput** : il ne donne que la lecture courante, sans historique ni avis de lecture (gilrs l'interroge donc toutes les 8 ms, GI10) : l'âge et la perte d'un appui bref que DEC-268 retire |
| **GameInput** : une crate qui l'enveloppe (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | GI11 | — | **aucune n'existe** sur crates.io (GI11) |
| GameInput par les liaisons de `windows` | GI11 (source de `windows` 0.62.2) | — | **absent** de `windows` 0.62.2 : ni type ni fonction de GameInput |
| GameInput par gilrs | G1, GI10 | — | gilrs ne lit pas GameInput (Windows.Gaming.Input ou XInput seulement) |
| GameInput par SDL3 (qui a un lecteur GameInput) | I4 | une bibliothèque C, avec ses liaisons | la bibliothèque C à construire, écartée au §11 (SDL3) ; ses liaisons Rust appellent du C, donc de l'`unsafe` quelque part de toute façon |
| lier le chargeur `gameinput.lib` (MIT) au lieu de refaire sa règle | GI4, GI6 | le choix du moteur d'exécution, tel que Microsoft l'écrit | une bibliothèque statique C++ et sa bibliothèque d'exécution dans chaque construction Windows, téléchargée à la construction ; sa règle tient en une fonction, refaite dans la frontière (§11) ; et l'appel resterait non sûr |
| lire les manettes HID par les entrées brutes (option (1) de la question du mainteneur) | amendement [`010-les-retouches-demandees-par-la-conformite-du-controle`](amendements/010-les-retouches-demandees-par-la-conformite-du-controle.md) point 3 | — | non retenue par le mainteneur (DEC-268) ; elle demandait aussi de l'`unsafe` dans la frontière (les fonctions HID de Windows) |
| `openxr` 0.22.0 | X1 | « en grande partie sûre » | la création de la session est non sûre (X1) |
| écrire nos propres couches de fenêtres sur chaque système | — | — | des milliers de lignes de frontière là où winit est sûr et imposé ; rien ne le justifie |

**Conclusion : quatre crates-frontière minces, sans logique du moteur.** Leur surface et l'audit de
chaque appel natif sont en annexe de ce paragraphe.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_win32_bridge` (Windows) | user32, dcomp, l'API d'attente du noyau, par `windows` 0.62 ; **GameInput** (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)), son moteur d'exécution chargé à l'exécution, ses interfaces décrites dans la crate d'après l'en-tête (MIT) | 2026-11-27 : winit, gilrs, `multiinput`, `wita`/`witas`, `raw-input`, `winsafe_input_manager` ; pour XInput, `rusty-xinput` (retenue, hors frontière), `gilrs-core` et `thindx-xinput` (écartées) ; le dossier de l'attente de `frame.md` §10 (2026-11-18) ; **2026-11-30, pour GameInput** : crates.io, `windows` 0.62.2, gilrs, Windows.Gaming.Input, SDL3, le chargeur de Microsoft (GI11, GI10, ci-dessus) (adresses ci-dessus) | lecture tamponnée des entrées brutes sur un fil à nous, sa fenêtre cachée qui reçoit les avis des écrans, de l'accessibilité et des appareils, horloge du compositeur chargée à l'exécution, cadences exactes des écrans, réglages d'accessibilité, minuteur réveillable : aucune bibliothèque sûre ne les donne ; **GameInput** : aucune crate ne l'enveloppe, `windows` ne le décrit pas ; ses interfaces sont des tables de fonctions d'une bibliothèque chargée à l'exécution, appelées par des pointeurs : non sûr par nature. **Mis dans cette crate, et non dans une cinquième** : GameInput est lu sur le fil de FW2, dont la boucle attend la poignée de son répartiteur ; dans une autre crate, cette poignée, un objet natif, devrait sortir d'une frontière pour entrer dans l'autre | FW1, FW2, FW4, FW5, FW6, **FW7, FW8** ; FW9 écrite pour P7 (FW3 retirée : XInput par `rusty-xinput`) |
| `t3dd_apple_bridge` (macOS, iOS, iPadOS ; tvOS et visionOS, chaque message sous la condition des systèmes qui l'ont, PA12, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | GameController, par `objc2-game-controller` ; les observateurs de notifications, par `objc2-foundation` | 2026-11-27 : `objc2-game-controller` (A2), winit (W6), `objc2-foundation` (`NSNotificationCenter`) | gestionnaires et observateurs non sûrs dans les seules liaisons existantes | FA1 à FA4 |
| `t3dd_android_bridge` (Android) | le chorégraphe de libandroid, chargé à l'exécution | 2026-11-27 : `ndk` 0.9.0 | aucun module du chorégraphe | FN1 à FN3 |
| `t3dd_openxr_bridge` (module `xr`) | le chargeur OpenXR, par `openxr` 0.22.0 : le chargeur, l'instance, l'attente d'image (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md) : le début et la fin d'une image passent par `XrFrameGate` de `gpu.md`, appelé par `t3dd_xr`) | 2026-11-27 : `openxr` (X1) | chargement du chargeur ; la création de session, non sûre, et la chaîne d'images passent aux crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` (question 8 (a), DEC-251) | FX1, FX2, FX4 |

**Ce que chaque frontière garantit** (chaque invariant dit **ce qui le tient**) :

1. **Les poignées du système ont une seule fin.** Chaque objet du système (minuteur, événement,
   fenêtre cachée, classe de fenêtre, inscription aux avis d'appareils, bibliothèque chargée, observateur, gestionnaire posé,
   boucle d'Android ; et, pour GameInput, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) : son interface, son répartiteur et la
   poignée d'attente de celui-ci, chaque appareil et chaque lecture tenus, un compte de référence
   rendu une fois) est **possédé** par un objet de la frontière, et fermé par sa destruction ; **la
   bibliothèque de GameInput est la seule exception : elle n'est jamais déchargée avant la fin du
   processus** (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 12) : que plus aucun fil de son moteur d'exécution n'exécute
   son code après la dernière interface rendue n'est écrit nulle part (GI12 ; PW47, `non vérifiée`),
   et décharger une bibliothèque dont un fil exécute encore le code serait un comportement indéfini
   atteint depuis une fonction sûre (la destruction de la session) ; la session ne rend donc jamais
   son chargement, une réouverture recharge le même fichier par le même chemin (le système ne fait
   qu'en augmenter le compte) et le premier moteur chargé reste celui du processus (FW7) ;
   quand un autre fil doit le toucher (réveiller une attente, arrêter une boucle), il passe par une
   **possession partagée** de cet objet, et la poignée n'est fermée qu'au dernier porteur : un
   réveil ne vise jamais une poignée fermée, ni réemployée par le système pour un autre objet.
   **Tenu par** : la possession (types).
2. **Le fil de chaque appel.** Ce qui doit tourner sur le fil qui pompe ses messages (la fenêtre
   cachée de Windows), sur le fil principal (GameController, les observateurs de notifications, avec
   le marqueur du fil principal de `objc2`), ou sur un fil qui a un `Looper` du NDK (le chorégraphe) est porté
   par un type **qui n'est pas `Send`**, créé sur ce fil. **Ce qui passe d'un fil à l'autre** (les
   réveilleurs et les arrêts : `HighResWaker`, `RawStop`, `LooperStop`, `VsyncRequest`) n'est `Send`
   ou `Sync` que si la crate enveloppée le dit d'elle-même, ou par une **marque posée à la main qui a
   sa ligne d'audit** (PW26, PW27, PN8) ; **aucun objet d'OpenXR ne passe d'un fil à l'autre** : tous
   sont créés sur `t3dd-xr-frame` et n'en sortent pas (PX7, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)). Les marques suivent
   `gpu.md` P171 à P179. **Tenu par** : le type, et ces lignes.
3. **Aucun rappel ne survit à ce qu'il nomme.** Un gestionnaire ou un rappel donné au système nomme
   un état de la frontière ; cet état vit tant qu'un rappel peut venir : gestionnaires retirés avant
   l'appareil, observateurs retirés à l'arrêt, rappel du chorégraphe attendu jusqu'à son tir avant
   la fin de la boucle (il n'a pas d'annulation, D1) ; les deux rappels de GameInput retirés sur le
   fil qui les exécute (le répartiteur les y fait tomber, GI8), avant que leur état soit lâché. **Tenu par** : la frontière (ordre de l'arrêt),
   et la possession.
4. **Aucun rappel ne panique à travers le système.** Les rappels (`extern "system"` de la fenêtre
   cachée et de GameInput, blocs de GameController et des observateurs, rappels C du chorégraphe) ne font qu'écrire un enregistrement
   de taille fixe dans un anneau, ou une marque dans une table fixe (GameInput) ; ils n'ont aucun chemin de panique (pas d'indexation non vérifiée,
   pas d'arithmétique non contrôlée, pas d'emprunt qui échoue) : un anneau plein se compte. **Tenu
   par** : la frontière (revue et essai sous fautes injectées).
5. **Les tailles et les bornes.** Chaque tampon passé au système a sa taille connue de la frontière
   (lot d'entrées brutes, configuration des écrans, structure d'accessibilité, avis d'appareil),
   les indices (index d'une chronologie) sont comparés à la borne que l'API donne avant l'appel.
   **Tenu par** : la frontière, par des comparaisons toujours actives.
6. **Aucune fonction absente n'est appelée.** Ce qui dépend d'une version du système (horloge du
   compositeur, chorégraphe à chronologies, le moteur d'exécution de GameInput et la version de
   son API) se charge par son nom à l'exécution ; absent, la capacité est **bloquée et dite**,
   jamais appelée (pour GameInput : le repli, ou les manettes bloquées). **Tenu par** : la frontière (pointeur de
   fonction vérifié non nul, signature écrite d'après la fiche).

**Les entrelacements de deux fils essayés** (chaque ligne déroulée dans les deux ordres) :

| Fil 1 contre fil 2 | Pourquoi c'est sûr | Tenu par | Essai |
|--------------------|--------------------|----------|-------|
| réveil du minuteur (fil qui sert une commande) contre destruction du minuteur (fin du fil de présentation) | le réveilleur tient une possession partagée des deux poignées : elles ne se ferment qu'au dernier porteur | invariant 1 | `high_res_wait_wake_after_owner_drop` |
| arrêt des entrées brutes (fil du module) contre fin de la boucle de messages | l'arrêt pose un événement que la boucle attend avec ses messages ; l'événement est possédé en partage ; aucun message n'est posté à une fenêtre qui pourrait être détruite | invariants 1, 2 | `raw_input_stop_races_loop_exit` |
| inscription des entrées brutes par la frontière contre réinscription par winit | une seule fenêtre par classe (M1) : la dernière inscription gagne ; la frontière la relit à chaque changement d'appareil et se réinscrit, et le compte | contrôle toujours actif | `raw_registration_recovers_after_takeover` |
| rappel de GameController contre arrêt du module | les deux sur le fil principal (file principale) : jamais en même temps ; l'arrêt retire les gestionnaires avant de lâcher les appareils | invariants 2, 3 | `gc_handlers_cleared_before_release` |
| débranchement d'une manette d'Apple contre son gestionnaire | l'avis de débranchement et les gestionnaires tombent sur la même file sérielle | invariant 2 | `gc_disconnect_during_input` |
| rappel du chorégraphe en attente contre fin de sa boucle | l'état que nomme un rappel vit dans une case d'une table de la frontière qui dure tout le processus, réservée à sa création ; la boucle attend le tir du rappel en attente au plus `present.signal_timeout_periods` périodes, puis finit **sans rendre la case**, qui n'est reprise qu'une fois le rappel tiré (un écran éteint peut ne plus en donner : la case reste prise, et se compte) ; le rappel de cadence est retiré avant | invariant 3 | `choreographer_exit_waits_pending_callback`, `choreographer_slot_kept_until_fired` |
| réveil de la boucle d'Android contre sa fin | le `Looper` est retenu par le réveilleur jusqu'au dernier porteur | invariant 1 | `looper_wake_after_exit` |
| avis d'arrivée d'un appareil (fenêtre cachée) contre arrêt des entrées brutes | les deux sur `t3dd-input-raw` : l'arrêt désinscrit les avis avant de détruire la fenêtre, sur le fil de la boucle (PW25) | invariants 1, 2 | `device_notice_unregistered_before_window_destroyed` |
| notification d'écran ou d'accessibilité (macOS) contre arrêt de `window` | les deux sur le fil principal ; l'arrêt retire les observateurs avant de lâcher l'état qu'ils nomment (PA10) | invariants 2, 3 | `screen_watch_removed_before_release` |
| appel d'une fonction chargée contre déchargement de sa bibliothèque | la bibliothèque n'est déchargée qu'à la destruction de l'objet qui porte le pointeur, et aucun appel ne se fait sans emprunter cet objet | invariant 1 (possession) | `loaded_function_outlives_no_call` |
| rappel de GameInput contre arrêt (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | les deux sur `t3dd-input-raw` : le répartiteur n'exécute un rappel que pendant une tranche de notre `Dispatch`, sur ce fil (en v4, même les premiers avis d'appareils, GI12) ; l'arrêt retire les rappels sur ce même fil, hors d'une tranche, donc sans rappel en cours ni attente (GI12 : depuis le fil du répartiteur, le retrait n'attend pas), puis lâche leur état | invariants 2, 3 | `gameinput_callbacks_removed_before_their_state` |
| rappel d'appareils contre son inscription (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 16) | en v4, les appareils déjà branchés arrivent par la file de travail, après l'inscription (GI12) ; et l'état du rappel est épinglé **avant** l'inscription : un avis qui tomberait pendant l'appel, sur ce même fil, trouverait un état valide | invariant 3 ; PW48 | `gameinput_device_callback_state_pinned_before_registration` |
| poignée du répartiteur contre travail restant (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 11) | une tranche qui laisse du travail rend `Again` : la boucle repasse sans attendre la poignée ; une tranche qui vide la file rend `Wait` ; une poignée restée levée file vide, ou un `Dispatch` qui dit « il reste du travail » sans rien livrer, est vu (passages de suite qui n'ont rien livré, qu'ils viennent d'un retour immédiat ou d'un `Again` ; point 25) et la poignée déclarée bloquée, pour la session, au-delà de `input.gameinput.stuck_handle_wakes`, GameInput étant alors lu aux visées : aucune manette figée, aucun relâché perdu, aucune boucle sans fin, quelle que soit la façon dont la poignée se réarme | PW46 ; contrôle toujours actif | `gameinput_work_left_is_resumed_without_wait`, `gameinput_stuck_handle_falls_back_to_aims`, `gameinput_handle_rearms_after_dispatch` (CI de Windows, vrai moteur) |
| départ d'une manette (rappel d'appareils) contre le parcours de ses lectures | les deux sur `t3dd-input-raw`, l'un après l'autre : le départ marque la case, le parcours qui suit lit les lectures restantes de l'historique (une lecture d'un appareil parti rend une erreur, GI7, qui finit le parcours), puis écrit les relâchés et rend l'appareil et sa dernière lecture | invariants 1, 2 | `gameinput_departure_during_walk_releases_once` |
| interface, lecture ou fil de GameInput encore vivant contre déchargement de son moteur d'exécution | **la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1, PW47) : la session rend, dans l'ordre du §6, rappels, lectures, appareils, poignée, répartiteur et interface, mais jamais le chargement ; aucune de ces valeurs ne sort de la session (types non `Send`, aucun accès public) ; un fil du moteur d'exécution qui survivrait à la dernière interface trouve donc toujours son code | invariant 1 | `gameinput_runtime_stays_loaded_after_the_session`, `gameinput_reopens_the_same_runtime` |

**Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce qui
la refuse** (la règle du projet : aucune fonction sûre d'une crate-frontière ne permet un
comportement indéfini ; « toujours actif » veut dire dans un jeu livré compris ; rien n'est mesuré) :

| Classe | Ce qui refuse | Toujours actif ? | Coût sur le chemin d'une image | Essais |
|--------|---------------|:----------------:|--------------------------------|--------|
| **la vie d'une poignée** (minuteur, événement, fenêtre cachée, inscription aux avis, bibliothèque, observateur, boucle) | possession ; possession partagée pour les réveilleurs (invariant 1) | oui | rien | ceux des entrelacements |
| **le fil** | types non `Send` créés sur leur fil ; marqueur du fil principal d'Apple (invariant 2) | oui | rien | essais de compilation `raw_input_thread_is_not_send`, `gc_watch_is_not_send`, `screen_watch_is_not_send`, `choreographer_loop_is_not_send`, `gameinput_session_is_not_send` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) |
| **un type passé d'un fil à l'autre** (réveilleurs, arrêts ; aucun objet d'OpenXR, créés et gardés sur `t3dd-xr-frame`, PX7, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | `Send` ou `Sync` de la crate enveloppée, ou marque posée à la main **avec sa ligne d'audit** (PW26, PW27, PN8) ; le lot lit la règle du système avant de poser la marque ; si elle ne la permet pas, la marque n'est pas posée, le type reste sur son fil, et ce qu'on y perd (un arrêt qui n'arrive qu'avec le processus) est un écart dit | oui | rien | `wakers_are_send_and_sync` (essai de compilation), `waker_used_after_owner_drop` |
| **un rappel qui survit à son état** | ordre de l'arrêt (invariant 3) | oui | rien | `gc_handlers_cleared_before_release`, `choreographer_exit_waits_pending_callback` |
| **une panique à travers le système** | rappels sans chemin de panique (invariant 4) | oui | rien | `callbacks_never_panic_under_full_ring` |
| **les bornes** (index de chronologie, tailles de tampons) | comparaisons avant l'appel (invariant 5) | oui | par rappel du chorégraphe : une comparaison par chronologie lue | `timeline_index_is_bounded`, `undersized_buffer_is_refused` |
| **une fonction absente du système** | chargement par nom, pointeur vérifié, capacité bloquée (invariant 6) | oui | rien (le pointeur est lu une fois) | `missing_compositor_clock_is_blocked` (Windows 10 simulé), `missing_vsync_callback_is_blocked` |
| **une valeur que l'API contraint** (échéance du minuteur, taille d'une structure, drapeaux d'inscription) | la valeur ne vient pas de l'appelant : la frontière la calcule (échéance relative saturée, `cbSize`, drapeaux fixés) | oui | une soustraction saturée par attente | `deadline_in_past_wakes_now`, `constrained_values_come_from_the_boundary` |
| **une interface de GameInput d'une autre version, ou décrite fausse** (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | l'identifiant de l'interface v4 demandé à `GameInputInitialize`, qui refuse une version qu'il ne porte pas (GI6) ; l'ordre des méthodes et les identifiants recopiés de l'en-tête de la version épinglée du paquet, relus par la conformité ligne à ligne ; un essai sur la CI de Windows qui appelle chaque méthode employée sur le vrai moteur d'exécution | oui | rien (une fois, au chargement) | `gameinput_refuses_an_older_api`, `gameinput_every_used_method_answers` (CI de Windows, moteur présent ; sinon sauté et dit) |
| **une bibliothèque de GameInput prise au mauvais endroit, ou d'une autre architecture** (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | chargement par chemin complet, dans les trois dossiers de la règle (GI4) seulement ; l'architecture refusée par le système (`0x800700D8`, GI4) mène au candidat suivant, puis, s'il n'en reste aucun, au repli | oui | rien | `gameinput_loader_searches_only_known_dirs`, `gameinput_wrong_machine_falls_back`, `gameinput_failed_candidate_tries_the_next` |
| **la création d'une session de casque** | **passée à `gpu.md`** (question 8 (a), DEC-251) et **écrite par son amendement 7** : ses crates-frontière de Vulkan et de Direct3D 12 créent la session (F33) et tiennent ses exigences (l'ancien PX2, PX3), dans leur audit ; sa frontière Metal tient la voie du casque d'Apple (F34) ; chacune refuse par `gpu.path_blocked { capability: "xr_session" }` tant que la liste du verrou de sa carte n'est pas vide (`gpu.md` §3.20, point 6) ; sous visionOS, la couche reçue reste dans la frontière Metal (§3.17, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | — | — | l'essai `xr_session_refused_until_audited` est à `gpu.md`, Metal compris (§12) |
| **l'heure d'un événement d'Apple** | **non vérifiée** : la base de temps de l'heure de GameController ; d'ici sa lecture, l'heure de réception est prise (§3.9) | — | — | `gc_stamp_falls_back_to_reception` |

**Règles de la frontière** (`07-conventions-rust.md`) : une opération par bloc `unsafe`, un
commentaire `// SAFETY:` qui dit l'invariant ; une table de lints propre, identique à celle du
workspace sauf `unsafe_code` ; essais sous les sanitiseurs de la plateforme quand l'outil le permet ;
aucune logique du moteur ; aucune crate du moteur n'est employée. `t3dd_platform`, `t3dd_input`,
`t3dd_present`, `t3dd_vendor_latency` et `t3dd_xr` restent **en Rust sûr**.

**Les bibliothèques tierces qui contiennent de l'`unsafe`** : winit (maintenue par
l'organisation `rust-windowing`, un groupe de l'écosystème, pas l'équipe du langage ; usage large) ;
gilrs et `gilrs-core` (usage large ; son source a été lu pour ses fils, G2, G3) ; `rusty-xinput`
(un auteur, dernière version de 2023 ; son source est lu par `entrees-L4` avant d'être pris) ;
le moteur d'exécution de GameInput (Microsoft ; binaire, ni lié ni lu : seule sa documentation et
son en-tête le décrivent, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) ;
`objc2` et ses crates (générées depuis les en-têtes d'Apple, sûreté annotée méthode par méthode) ;
`windows` (Microsoft, générée depuis les métadonnées de Windows) ; `ndk`, `android-activity`
(maintenues par l'organisation `rust-mobile`, un groupe de l'écosystème) ; `smithay-client-toolkit`,
`wayland-*`, `x11rb`, `x11-dl` (bibliothèques de Wayland et X11 en Rust, d'usage large) ; `openxr`
(liaisons générées depuis le registre de Khronos). Leur confiance tient à leur génération depuis la
source officielle, à leur usage large, ou, pour `rusty-xinput`, à la lecture de son source par son
lot ; aucune n'est tenue pour sûre parce qu'un groupe la maintient.

