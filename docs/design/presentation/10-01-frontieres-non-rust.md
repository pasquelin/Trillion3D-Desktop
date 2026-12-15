# presentation — Frontières non Rust … Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086)
Index : [presentation.md](../presentation.md)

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
GameInput (amendement 12, DEC-268)** (requêtes sans nom de projet) : « Microsoft.GameInput NuGet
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
| **GameInput** : une crate qui l'enveloppe (amendement 12) | GI11 | — | **aucune n'existe** sur crates.io (GI11) |
| GameInput par les liaisons de `windows` | GI11 (source de `windows` 0.62.2) | — | **absent** de `windows` 0.62.2 : ni type ni fonction de GameInput |
| GameInput par gilrs | G1, GI10 | — | gilrs ne lit pas GameInput (Windows.Gaming.Input ou XInput seulement) |
| GameInput par SDL3 (qui a un lecteur GameInput) | I4 | une bibliothèque C, avec ses liaisons | la bibliothèque C à construire, écartée au §11 (SDL3) ; ses liaisons Rust appellent du C, donc de l'`unsafe` quelque part de toute façon |
| lier le chargeur `gameinput.lib` (MIT) au lieu de refaire sa règle | GI4, GI6 | le choix du moteur d'exécution, tel que Microsoft l'écrit | une bibliothèque statique C++ et sa bibliothèque d'exécution dans chaque construction Windows, téléchargée à la construction ; sa règle tient en une fonction, refaite dans la frontière (§11) ; et l'appel resterait non sûr |
| lire les manettes HID par les entrées brutes (option (1) de la question du mainteneur) | amendement 10 point 3 | — | non retenue par le mainteneur (DEC-268) ; elle demandait aussi de l'`unsafe` dans la frontière (les fonctions HID de Windows) |
| `openxr` 0.22.0 | X1 | « en grande partie sûre » | la création de la session est non sûre (X1) |
| écrire nos propres couches de fenêtres sur chaque système | — | — | des milliers de lignes de frontière là où winit est sûr et imposé ; rien ne le justifie |

**Conclusion : quatre crates-frontière minces, sans logique du moteur.** Leur surface et l'audit de
chaque appel natif sont en annexe de ce paragraphe.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_win32_bridge` (Windows) | user32, dcomp, l'API d'attente du noyau, par `windows` 0.62 ; **GameInput** (amendement 12), son moteur d'exécution chargé à l'exécution, ses interfaces décrites dans la crate d'après l'en-tête (MIT) | 2026-11-27 : winit, gilrs, `multiinput`, `wita`/`witas`, `raw-input`, `winsafe_input_manager` ; pour XInput, `rusty-xinput` (retenue, hors frontière), `gilrs-core` et `thindx-xinput` (écartées) ; le dossier de l'attente de `frame.md` §10 (2026-11-18) ; **2026-11-30, pour GameInput** : crates.io, `windows` 0.62.2, gilrs, Windows.Gaming.Input, SDL3, le chargeur de Microsoft (GI11, GI10, ci-dessus) (adresses ci-dessus) | lecture tamponnée des entrées brutes sur un fil à nous, sa fenêtre cachée qui reçoit les avis des écrans, de l'accessibilité et des appareils, horloge du compositeur chargée à l'exécution, cadences exactes des écrans, réglages d'accessibilité, minuteur réveillable : aucune bibliothèque sûre ne les donne ; **GameInput** : aucune crate ne l'enveloppe, `windows` ne le décrit pas ; ses interfaces sont des tables de fonctions d'une bibliothèque chargée à l'exécution, appelées par des pointeurs : non sûr par nature. **Mis dans cette crate, et non dans une cinquième** : GameInput est lu sur le fil de FW2, dont la boucle attend la poignée de son répartiteur ; dans une autre crate, cette poignée, un objet natif, devrait sortir d'une frontière pour entrer dans l'autre | FW1, FW2, FW4, FW5, FW6, **FW7, FW8** ; FW9 écrite pour P7 (FW3 retirée : XInput par `rusty-xinput`) |
| `t3dd_apple_bridge` (macOS, iOS, iPadOS ; tvOS et visionOS, chaque message sous la condition des systèmes qui l'ont, PA12, amendement 2) | GameController, par `objc2-game-controller` ; les observateurs de notifications, par `objc2-foundation` | 2026-11-27 : `objc2-game-controller` (A2), winit (W6), `objc2-foundation` (`NSNotificationCenter`) | gestionnaires et observateurs non sûrs dans les seules liaisons existantes | FA1 à FA4 |
| `t3dd_android_bridge` (Android) | le chorégraphe de libandroid, chargé à l'exécution | 2026-11-27 : `ndk` 0.9.0 | aucun module du chorégraphe | FN1 à FN3 |
| `t3dd_openxr_bridge` (module `xr`) | le chargeur OpenXR, par `openxr` 0.22.0 : le chargeur, l'instance, l'attente d'image (amendement 2 : le début et la fin d'une image passent par `XrFrameGate` de `gpu.md`, appelé par `t3dd_xr`) | 2026-11-27 : `openxr` (X1) | chargement du chargeur ; la création de session, non sûre, et la chaîne d'images passent aux crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` (question 8 (a), DEC-251) | FX1, FX2, FX4 |

**Ce que chaque frontière garantit** (chaque invariant dit **ce qui le tient**) :

1. **Les poignées du système ont une seule fin.** Chaque objet du système (minuteur, événement,
   fenêtre cachée, classe de fenêtre, inscription aux avis d'appareils, bibliothèque chargée, observateur, gestionnaire posé,
   boucle d'Android ; et, pour GameInput, amendement 12 : son interface, son répartiteur et la
   poignée d'attente de celui-ci, chaque appareil et chaque lecture tenus, un compte de référence
   rendu une fois) est **possédé** par un objet de la frontière, et fermé par sa destruction ; **la
   bibliothèque de GameInput est la seule exception : elle n'est jamais déchargée avant la fin du
   processus** (amendement 12, point 12) : que plus aucun fil de son moteur d'exécution n'exécute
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
   sont créés sur `t3dd-xr-frame` et n'en sortent pas (PX7, amendement 2). Les marques suivent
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
| rappel de GameInput contre arrêt (amendement 12) | les deux sur `t3dd-input-raw` : le répartiteur n'exécute un rappel que pendant une tranche de notre `Dispatch`, sur ce fil (en v4, même les premiers avis d'appareils, GI12) ; l'arrêt retire les rappels sur ce même fil, hors d'une tranche, donc sans rappel en cours ni attente (GI12 : depuis le fil du répartiteur, le retrait n'attend pas), puis lâche leur état | invariants 2, 3 | `gameinput_callbacks_removed_before_their_state` |
| rappel d'appareils contre son inscription (amendement 12, point 16) | en v4, les appareils déjà branchés arrivent par la file de travail, après l'inscription (GI12) ; et l'état du rappel est épinglé **avant** l'inscription : un avis qui tomberait pendant l'appel, sur ce même fil, trouverait un état valide | invariant 3 ; PW48 | `gameinput_device_callback_state_pinned_before_registration` |
| poignée du répartiteur contre travail restant (amendement 12, point 11) | une tranche qui laisse du travail rend `Again` : la boucle repasse sans attendre la poignée ; une tranche qui vide la file rend `Wait` ; une poignée restée levée file vide, ou un `Dispatch` qui dit « il reste du travail » sans rien livrer, est vu (passages de suite qui n'ont rien livré, qu'ils viennent d'un retour immédiat ou d'un `Again` ; point 25) et la poignée déclarée bloquée, pour la session, au-delà de `input.gameinput.stuck_handle_wakes`, GameInput étant alors lu aux visées : aucune manette figée, aucun relâché perdu, aucune boucle sans fin, quelle que soit la façon dont la poignée se réarme | PW46 ; contrôle toujours actif | `gameinput_work_left_is_resumed_without_wait`, `gameinput_stuck_handle_falls_back_to_aims`, `gameinput_handle_rearms_after_dispatch` (CI de Windows, vrai moteur) |
| départ d'une manette (rappel d'appareils) contre le parcours de ses lectures | les deux sur `t3dd-input-raw`, l'un après l'autre : le départ marque la case, le parcours qui suit lit les lectures restantes de l'historique (une lecture d'un appareil parti rend une erreur, GI7, qui finit le parcours), puis écrit les relâchés et rend l'appareil et sa dernière lecture | invariants 1, 2 | `gameinput_departure_during_walk_releases_once` |
| interface, lecture ou fil de GameInput encore vivant contre déchargement de son moteur d'exécution | **la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1, PW47) : la session rend, dans l'ordre du §6, rappels, lectures, appareils, poignée, répartiteur et interface, mais jamais le chargement ; aucune de ces valeurs ne sort de la session (types non `Send`, aucun accès public) ; un fil du moteur d'exécution qui survivrait à la dernière interface trouve donc toujours son code | invariant 1 | `gameinput_runtime_stays_loaded_after_the_session`, `gameinput_reopens_the_same_runtime` |

**Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce qui
la refuse** (la règle du projet : aucune fonction sûre d'une crate-frontière ne permet un
comportement indéfini ; « toujours actif » veut dire dans un jeu livré compris ; rien n'est mesuré) :

| Classe | Ce qui refuse | Toujours actif ? | Coût sur le chemin d'une image | Essais |
|--------|---------------|:----------------:|--------------------------------|--------|
| **la vie d'une poignée** (minuteur, événement, fenêtre cachée, inscription aux avis, bibliothèque, observateur, boucle) | possession ; possession partagée pour les réveilleurs (invariant 1) | oui | rien | ceux des entrelacements |
| **le fil** | types non `Send` créés sur leur fil ; marqueur du fil principal d'Apple (invariant 2) | oui | rien | essais de compilation `raw_input_thread_is_not_send`, `gc_watch_is_not_send`, `screen_watch_is_not_send`, `choreographer_loop_is_not_send`, `gameinput_session_is_not_send` (amendement 12) |
| **un type passé d'un fil à l'autre** (réveilleurs, arrêts ; aucun objet d'OpenXR, créés et gardés sur `t3dd-xr-frame`, PX7, amendement 2) | `Send` ou `Sync` de la crate enveloppée, ou marque posée à la main **avec sa ligne d'audit** (PW26, PW27, PN8) ; le lot lit la règle du système avant de poser la marque ; si elle ne la permet pas, la marque n'est pas posée, le type reste sur son fil, et ce qu'on y perd (un arrêt qui n'arrive qu'avec le processus) est un écart dit | oui | rien | `wakers_are_send_and_sync` (essai de compilation), `waker_used_after_owner_drop` |
| **un rappel qui survit à son état** | ordre de l'arrêt (invariant 3) | oui | rien | `gc_handlers_cleared_before_release`, `choreographer_exit_waits_pending_callback` |
| **une panique à travers le système** | rappels sans chemin de panique (invariant 4) | oui | rien | `callbacks_never_panic_under_full_ring` |
| **les bornes** (index de chronologie, tailles de tampons) | comparaisons avant l'appel (invariant 5) | oui | par rappel du chorégraphe : une comparaison par chronologie lue | `timeline_index_is_bounded`, `undersized_buffer_is_refused` |
| **une fonction absente du système** | chargement par nom, pointeur vérifié, capacité bloquée (invariant 6) | oui | rien (le pointeur est lu une fois) | `missing_compositor_clock_is_blocked` (Windows 10 simulé), `missing_vsync_callback_is_blocked` |
| **une valeur que l'API contraint** (échéance du minuteur, taille d'une structure, drapeaux d'inscription) | la valeur ne vient pas de l'appelant : la frontière la calcule (échéance relative saturée, `cbSize`, drapeaux fixés) | oui | une soustraction saturée par attente | `deadline_in_past_wakes_now`, `constrained_values_come_from_the_boundary` |
| **une interface de GameInput d'une autre version, ou décrite fausse** (amendement 12) | l'identifiant de l'interface v4 demandé à `GameInputInitialize`, qui refuse une version qu'il ne porte pas (GI6) ; l'ordre des méthodes et les identifiants recopiés de l'en-tête de la version épinglée du paquet, relus par la conformité ligne à ligne ; un essai sur la CI de Windows qui appelle chaque méthode employée sur le vrai moteur d'exécution | oui | rien (une fois, au chargement) | `gameinput_refuses_an_older_api`, `gameinput_every_used_method_answers` (CI de Windows, moteur présent ; sinon sauté et dit) |
| **une bibliothèque de GameInput prise au mauvais endroit, ou d'une autre architecture** (amendement 12) | chargement par chemin complet, dans les trois dossiers de la règle (GI4) seulement ; l'architecture refusée par le système (`0x800700D8`, GI4) mène au candidat suivant, puis, s'il n'en reste aucun, au repli | oui | rien | `gameinput_loader_searches_only_known_dirs`, `gameinput_wrong_machine_falls_back`, `gameinput_failed_candidate_tries_the_next` |
| **la création d'une session de casque** | **passée à `gpu.md`** (question 8 (a), DEC-251) et **écrite par son amendement 7** : ses crates-frontière de Vulkan et de Direct3D 12 créent la session (F33) et tiennent ses exigences (l'ancien PX2, PX3), dans leur audit ; sa frontière Metal tient la voie du casque d'Apple (F34) ; chacune refuse par `gpu.path_blocked { capability: "xr_session" }` tant que la liste du verrou de sa carte n'est pas vide (`gpu.md` §3.20, point 6) ; sous visionOS, la couche reçue reste dans la frontière Metal (§3.17, amendement 2) | — | — | l'essai `xr_session_refused_until_audited` est à `gpu.md`, Metal compris (§12) |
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
son en-tête le décrivent, amendement 12) ;
`objc2` et ses crates (générées depuis les en-têtes d'Apple, sûreté annotée méthode par méthode) ;
`windows` (Microsoft, générée depuis les métadonnées de Windows) ; `ndk`, `android-activity`
(maintenues par l'organisation `rust-mobile`, un groupe de l'écosystème) ; `smithay-client-toolkit`,
`wayland-*`, `x11rb`, `x11-dl` (bibliothèques de Wayland et X11 en Rust, d'usage large) ; `openxr`
(liaisons générées depuis le registre de Khronos). Leur confiance tient à leur génération depuis la
source officielle, à leur usage large, ou, pour `rusty-xinput`, à la lecture de son source par son
lot ; aucune n'est tenue pour sûre parce qu'un groupe la maintient.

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
| FW2 | `RawInputLoop::run(sink, stop, due: &mut dyn FnMut(Nanos) -> Option<Nanos>, extra: Option<&mut dyn LoopSource>)`, `RawStop::stop()`, `registration_ok() -> bool` ; `LoopSource`, un trait **scellé** (seule la crate en fait : sa poignée est d'un type dont seule la crate a le constructeur), écrit par `win32-pont-L1` avec une source d'essai ; `signaled` rend `Rearm` (`Wait`, `Again` ou `StopWaitingHandle`, amendement 12 point 11 ; une poignée qu'on n'attend plus ne l'est plus pour la session) | sur le fil appelant (`t3dd-input-raw`) : attend ses messages, son arrêt et, quand `extra` est donnée (amendement 12 : GameInput, par `GameInputSession::source(&mut self, sink: &mut dyn PadSink, quota_us: u64)`), sa poignée, **ensemble**, avec un délai qui tombe à l'échéance que rend `due` (la lecture visée suivante, de XInput en repli ou de GameInput sous un seuil de réveil non nul ou une poignée bloquée, faite par `due` lui-même, en Rust sûr, hors de la frontière ; `None` : aucun délai), délai calculé par la frontière, saturé ; la poignée signalée, il appelle la source (pour GameInput, FW8) ; **la source rend `Again`** (il reste du travail en file) : l'attente suivante a un délai nul (messages et arrêt lus, jamais bloquée) et la source est rappelée même sans signal ; **`Wait`** : l'attente reprend normalement ; la boucle dit à la source si sa poignée était déjà levée à l'entrée dans l'attente (une attente à délai nul sur la seule poignée la précède, **seulement juste après un passage de la source** qui a rendu `Wait` : une fois par passage de GameInput, jamais pour un message de la souris ; `signaled(immediate)`) ; la source peut aussi demander que sa poignée ne soit plus attendue (poignée déclarée bloquée, §3.9), la boucle ne gardant alors que messages, arrêt et `due` ; initialise l'appartement WinRT du fil, crée une **fenêtre cachée de niveau supérieur**, inscrit la souris et le clavier aux entrées brutes, lit l'entrée courante puis le reste par lots (M2), s'inscrit aux avis d'arrivée des appareils de jeu, reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` et les écrit comme avis ; désinscriptions et destruction à la fin |
| FW3 | — (retirée : XInput par `rusty-xinput`, hors frontière, §10) | — |
| FW4 | `CompositorClock::load() -> Result<CompositorClock, Blocked>`, `wait(timeout) -> ClockOutcome` | horloge du compositeur de Windows 11, chargée par son nom (M4) ; `Occluded` rendu quand l'écran est éteint |
| FW5 | `display_rates(retries) -> DisplayRates` | cadences exactes (numérateur, dénominateur) des écrans actifs, avec leur nom de périphérique pour les rattacher aux écrans de winit ; au plus `retries` essais si la configuration change entre deux requêtes |
| FW6 | `accessibility() -> AccessibilityRead` | mouvement réduit, haut contraste, lecteur d'écran actif (paramètres du système) ; la taille du texte vient de `UISettings`, sûr, hors frontière, lu sur le fil de FW2 |
| FW7 (amendement 12) | `GameInputSession::open(source: RuntimeSource, slots: u16, wake_threshold: f32, stuck_wakes: u32) -> Result<GameInputSession, PadRuntimeMissing>`, `runtime() -> RuntimeInfo`, sa destruction | sur `t3dd-input-raw` : cherche les moteurs d'exécution dans les trois dossiers de la règle (GI4), lit leur version de fichier, les essaie **dans l'ordre** (le plus récent d'abord ; à version égale, celui du jeu, l'installé, celui de Windows ; ou le seul que `source` force), chacun par son chemin complet, jusqu'au premier qui donne l'interface v4 (`GameInputInitialize`, GI6) ; **le premier moteur qui a servi reste celui du processus** (une donnée simple gardée pour le processus : son origine et sa version ; jamais une poignée ; un candidat chargé qui a échoué reste chargé et n'est plus jamais appelé, PW49) : une réouverture le reprend par le même chemin, et refuse un autre (`RuntimeFixedForProcess`) ; épingle l'état des rappels, prend le répartiteur et sa poignée, **puis** pose le rappel d'appareils et le rappel de lecture (manettes et contrôleurs ; le seuil, si l'en-tête l'a), réserve la table de `slots` cases ; `PadRuntimeMissing` dit pourquoi (`NoRuntime`, `ApiRefused`, `WrongMachine`, `LoadFailed(code)`, `RuntimeFixedForProcess`), avec la liste des candidats essayés ; la destruction défait tout dans l'ordre du §6, **sauf la bibliothèque, jamais déchargée** (invariant 1, PW47) ; `GameInputSession` n'est pas `Send` |
| FW8 (amendement 12) | `GameInputSession::drain(&mut self, sink: &mut dyn PadSink, quota_us: u64) -> DrainReport`, `GameInputSession::source<'a>(&'a mut self, sink: &'a mut dyn PadSink, quota_us: u64) -> PadLoopSource<'a>` (un type nommé, qui fait `LoopSource` ; `GameInputSession`, nommée `GameInputPads` avant la troisième conformité, renommée pour ne pas porter le nom de la table des états de `t3dd_input`) ; `PadSink { attached(slot, &PadInfo), reading(slot, at_us, &PadState), detached(slot), history_lost(slot, &PadState) }` | appelée par FW2, par la source, à la poignée signalée, à un `Again`, ou à une visée : **une** tranche de `Dispatch` (les rappels marquent les cases), puis, pour chaque case marquée, chaque lecture suivante de l'historique, passée à `sink` comme une simple valeur (heure en microsecondes de GameInput, boutons, gâchettes, manches) ; rend ce que `Dispatch` a dit du travail restant (`work_left`, d'où `Rearm::Again`), le compte des passages vides de suite (FW2 lui dit, par `signaled(immediate)`, si la poignée était déjà levée à l'entrée dans l'attente ; tout passage, qu'il vienne d'un tel retour ou d'un `Again`, qui ne livre ni lecture ni avis en est un, point 25 ; `handle_stuck` au-delà de `stuck_wakes` de suite, d'où la demande de ne plus attendre la poignée), et la paire d'horloges du réveil (l'heure courante de GameInput, puis l'horloge monotone) ; aucune valeur native ne sort |
| FW9 (amendement 12 ; codée en P7) | `GameInputSession::set_rumble(slot, motors: [f32; 4])` | sur `t3dd-input-raw` : applique l'état voulu des quatre moteurs, bornés de 0 à 1 (GI9) ; écrite ici pour que P7 n'ait pas à rouvrir l'audit ; **pas de code en P2** (pas de code mort) |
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
| §3.9, §3.10 (amendement 12) | charger GameInput, son répartiteur, ses rappels ; attendre sa poignée ; lire chaque lecture et chaque avis d'appareil | FW7, FW8, FW2 |
| §3.9 (amendement 12 ; P7) | les vibrations d'une manette par GameInput | FW9 |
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
| §14 | lots des frontières | FW1, FW2, FW4 à FW6, FA1 à FA4, FN1 à FN3, FX1, FX2, FX4 selon le lot ; FW7, FW8 par `entrees-gameinput` (amendement 12) |

**La relecture de l'annexe contre la table de recoupement** (refaite le 2026-11-27 après la
conformité) : chaque fonction F du design a sa ligne ; chaque ligne F est employée par au moins une
section ; chaque ligne F a au moins une précondition ci-dessous.

**L'audit.** Une ligne par **précondition de l'appel natif** que fait la fonction, et une ligne par
**marque `Send` ou `Sync` posée à la main** (comme `gpu.md` P171 à P179). **La règle de
comptage** (celle de `gpu.md`, DEC-245) : une précondition dont la source n'a pas été lue **en
entier** (une page non relue, lue « par résumé » ou « non mot à mot ») compte comme **non
vérifiée**, avec le lot qui la lira et ce qui la refuse d'ici là ; elle n'est pas comptée tenue
parce que la frontière la tient par construction. **Statut** dit ce qui la tient : `type` (le
compilateur), `possession` (une valeur possédée ou partagée), `frontière` (la valeur ne vient pas de
l'appelant : la frontière la calcule), `contrôle` (vérifiée par la frontière, toujours active),
`non vérifiée`, `non tenue`. 50 préconditions : 26 pour Windows (PW1 à PW28, sans PW15 ni PW16,
qui partaient avec FW3), 12 pour Apple (PA1 à PA12 ; PA12 par l'amendement 2), 8 pour Android (PN1 à PN8), 4 pour OpenXR
(PX1, PX4, PX6, PX7 ; PX2, PX3 et PX5 sont retirées, numérotation gardée, avec FX3 et FX5) : 50.

| # | Fonction | Précondition de l'appel natif (source) | Statut | Valeur de | Écrit au corps |
|---|----------|-----------------------------------------|--------|-----------|----------------|
| PW1 | FW1 | le drapeau de haute résolution du minuteur n'existe que depuis Windows 10 1803 (dossier de `frame.md` §10, étude S33 par résumé : page non relue) | `non vérifiée` — FW1 n'est pas écrite avant que B1 la demande ; le lot la lit alors ; d'ici là, un refus de création rend `park` | frontière | §3.12 |
| PW2 | FW1 | les deux poignées restent valides pendant toute attente et tout réveil, et ne sont pas réemployées pour un autre objet (règle des poignées non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — partagées entre le minuteur et ses réveilleurs, fermées au dernier porteur | frontière | invariant 1 |
| PW3 | FW1 | l'échéance du minuteur est relative, négative, en centaines de nanosecondes, sans débordement (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — calculée depuis l'échéance absolue, saturée ; une échéance passée réveille tout de suite | frontière | §3.12 |
| PW4 | FW1 | au plus le nombre maximal d'objets d'une attente multiple (non relue, lot `win32-pont-L1`) | `non vérifiée` — deux objets, fixés par la frontière | frontière | — |
| PW5 | FW2 | la procédure de fenêtre ne déroule jamais une panique à travers le système (règle du langage) | `frontière` : invariant 4 | — | invariant 4 |
| PW6 | FW2 | la fenêtre se crée et ses messages se pompent sur le même fil (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — `RawInputLoop` n'est pas `Send`, créé et lancé sur son fil | frontière | §3.6 |
| PW7 | FW2 | une seule fenêtre par classe d'appareil dans le processus, la dernière inscrite (M1, lue) | `contrôle` : winit mis à l'écoute nulle avant l'inscription ; relecture des inscriptions à chaque changement d'appareil, réinscription comptée | frontière | §3.9 |
| PW8 | FW2 | la réception en arrière-plan exige une fenêtre cible non nulle (fiche `RAWINPUTDEVICE`, non relue, lot `win32-pont-L1`) | `non vérifiée` — la fenêtre cachée est toujours la cible | frontière | §3.9 |
| PW9 | FW2 | le tampon de la lecture par lots est aligné et de la taille annoncée ; un premier appel sans tampon donne la taille minimale (fiche `GetRawInputBuffer`, par résumé de recherche) | `non vérifiée` — tampon réservé au départ, de `input.raw_batch_bytes`, aligné ; taille passée par la frontière | frontière | §3.9 |
| PW10 | FW2 | l'entrée courante se lit avant la lecture par lots (fiche `GetRawInputBuffer`, par résumé) | `non vérifiée` — ordre écrit dans la boucle | frontière | §3.9 |
| PW11 | FW2 | la poignée d'une entrée brute ne vaut que pendant le traitement de son message (non relue, lot `win32-pont-L1`) | `non vérifiée` — lue dans le traitement, jamais gardée | frontière | §3.9 |
| PW12 | FW2 | la lecture des informations d'un appareil demande d'abord sa taille (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — deux appels, tampon réservé, taille bornée par la frontière | frontière | §3.9 |
| PW13 | FW2 | l'arrêt depuis un autre fil ne vise jamais une fenêtre détruite ni réemployée | `possession` : l'arrêt pose un événement partagé que la boucle attend avec ses messages ; aucun message posté | frontière | entrelacements |
| PW14 | FW2 | la désinscription passe une fenêtre cible nulle (M1, lue : sinon la validation échoue) | `frontière` | frontière | §3.9 |
| PW17 | FW4 | la bibliothèque se charge depuis le dossier du système seulement, contre une bibliothèque piégée (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — drapeau de recherche dans le dossier du système | frontière | §3.12 |
| PW18 | FW4 | le pointeur de fonction est non nul et de la signature de la fiche (M4 ; signature non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — nul : capacité bloquée ; aucun appel avant que le lot ait relu la signature | frontière | invariant 6 |
| PW19 | FW4 | Windows 11, build 22000 au moins (M4, lue) | `contrôle` : absent → bloqué, dit | frontière | §3.5 |
| PW20 | FW4 | la bibliothèque reste chargée tant que le pointeur peut être appelé | `possession` : déchargée à la destruction de `CompositorClock`, que chaque appel emprunte | frontière | entrelacements |
| PW21 | FW4 | l'appel sans objet à signaler (compte nul) est permis (Chromium l'appelle ainsi, d'après la recherche ; non relue dans la fiche, lot `win32-pont-L1`) | `non vérifiée` — l'appel ne part pas avant que le lot l'ait lue | — | §3.12 |
| PW22 | FW5 | les tailles des tampons de la configuration viennent de la requête de tailles, et l'appel se refait si la configuration change entre les deux (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — tailles lues, au plus `window.display.config_retries` essais, hors de l'image ; au-delà, la cadence de winit | frontière | §3.8 |
| PW23 | FW6 | la structure du haut contraste porte sa taille (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — taille posée par la frontière | frontière | §3.18 |
| PW24 | FW2 | une fenêtre cachée de niveau supérieur reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` (M7 : envoyés aux fenêtres de niveau supérieur ; qu'une fenêtre **cachée** les reçoive n'est pas écrit dans la page lue, lot `win32-pont-L1`) | `non vérifiée` — d'ici là, la relecture aux événements de la fenêtre et au réveil après un repos (§3.8) reste en place ; un avis manquant ne coûte qu'un retard | frontière | §3.8, §3.18 |
| PW25 | FW2 | l'inscription aux avis d'arrivée des appareils se fait sur cette fenêtre et se défait avant sa destruction (non relue, lot `win32-pont-L1`) | `non vérifiée` — l'arrêt désinscrit avant de détruire, sur le fil de la boucle | frontière | entrelacements |
| PW26 | structure : `HighResWaker` `Send` et `Sync` | réveiller un événement du système depuis un autre fil est permis, sur une poignée vivante (non relue, lot `win32-pont-L1` ; et si `windows` 0.62 marque lui-même ses poignées, aucune marque n'est posée) | `non vérifiée` — tant que la règle n'est pas lue, la marque n'est pas posée et FW1 n'est pas écrite (elle ne l'est que sur demande de B1) | frontière | invariant 2 |
| PW27 | structure : `RawStop` `Send` et `Sync` | signaler l'événement d'arrêt depuis un autre fil est permis, sur une poignée vivante (non relue, lot `win32-pont-L1` ; même réserve pour les marques de `windows`) | `non vérifiée` — le lot lit la règle avant de poser la marque ; si elle ne la permet pas, aucune autre voie sans réveil n'existe (tout signal d'un fil à l'autre passe par une poignée partagée) : le fil ne s'arrêterait qu'avec le processus, et ce serait un écart dit (le module `input` éteint en marche sous Windows garderait un fil endormi) | frontière | invariant 2 |
| PW28 | FW2 (`UISettings`) | le fil qui lit `UISettings` a son appartement WinRT initialisé, et l'initialisation se défait sur le même fil (non relue : la projection de `windows` l'initialise-t-elle d'elle-même ? lot `win32-pont-L1`) | `non vérifiée` — FW2 initialise l'appartement au début de sa boucle et le défait à sa fin ; `UISettings` n'est lu que sur ce fil | frontière | §3.18 |
| PW29 | FW7 (amendement 12) | chaque moteur d'exécution de GameInput se charge par son chemin complet, dans le dossier du système, celui du redistribuable installé ou celui de l'exécutable, jamais par la recherche ordinaire (GI4, lue, pour les trois ; **l'emplacement du redistribuable installé n'est pas écrit** dans les pages lues) | `non vérifiée` — l'emplacement se lit dans le chargeur du paquet (MIT) par `entrees-gameinput` ; d'ici là, seuls le dossier du système et celui de l'exécutable sont cherchés | frontière | §3.9 |
| PW30 | FW7 | la version de fichier de chaque moteur se lit par les fonctions de version de Windows, dans un tampon de la taille qu'elles annoncent (non relue, lot `entrees-gameinput`) | `non vérifiée` — tampon de la taille rendue, borné par la frontière ; une version illisible écarte ce moteur, dit | frontière | §3.9 |
| PW31 | FW7 | `GameInputInitialize` est exportée par un moteur assez récent ; un moteur qui ne l'exporte pas ne sert que la v0 (GI6, lue) | `contrôle` : pointeur nul → ce moteur est écarté → repli, dit | frontière | invariant 6 |
| PW32 | FW7, FW8 | l'ordre des méthodes des quatre interfaces de GameInput (la principale, celle d'un appareil, celle d'une lecture, celle du répartiteur ; v4 ; leurs noms exacts sont ceux de l'en-tête), leurs identifiants, la forme de leurs structures et la convention d'appel : **dans l'en-tête, pas dans les pages** | `non vérifiée` — **aucun appel avant que le lot les ait recopiés de l'en-tête de la version épinglée** (question 10 du §13.4), relus ligne à ligne par la conformité ; `gameinput_every_used_method_answers` sur la CI de Windows | frontière | §10, classe « interface » |
| PW33 | FW7 | l'interface demandée est la v4 ; un moteur qui ne la porte pas rend `E_NOINTERFACE` (GI6, lue) | `contrôle` : → repli, dit | frontière | invariant 6 |
| PW34 | FW7 | une copie d'une autre architecture rend `0x800700D8` (GI4, lue) | `contrôle` : → repli, dit | système | §3.9 |
| PW35 | FW7, FW8 | tant qu'un répartiteur est tenu, les rappels ne tombent que pendant `Dispatch` (GI8, lue : « tant que l'application tient le répartiteur, elle garde la main ») ; en v4, cela vaut aussi pour les premiers avis d'appareils, qui arrivent après l'inscription (GI12, lue ; PW48 couvre le cas contraire) | `possession` : la session tient le répartiteur de l'ouverture à sa destruction, et le prend **avant** de poser les rappels | frontière | §3.6 |
| PW36 | FW7 | l'état nommé par un rappel vit jusqu'au retrait du rappel ; retirer un rappel hors d'un rappel en cours n'attend pas (GI8, lue) | `possession` et `frontière` : l'état est une valeur épinglée de la session, retirée dans sa destruction, sur ce fil, hors de `Dispatch` | frontière | invariant 3 |
| PW37 | FW7, FW8 | un rappel ne déroule jamais une panique (règle du langage) | `frontière` : invariant 4 ; il ne fait que marquer une case bornée | — | invariant 4 |
| PW38 | FW7 | la poignée d'attente du répartiteur se ferme une fois (GI8, lue) | `possession` | frontière | invariant 1 |
| PW39 | FW8 | chaque appareil et chaque lecture tenus sont rendus exactement une fois | `possession` : un type qui rend à sa destruction | frontière | invariant 1 |
| PW40 | FW8 | la lecture suivante rend une erreur quand il n'y en a pas, quand l'appareil est parti, ou quand la lecture de référence a quitté l'historique (GI7, lue) ; **les codes exacts sont dans l'en-tête** | `non vérifiée` — tout code autre que « pas de suivante » finit le parcours de la case ; la sortie de l'historique se compte et resynchronise (§3.9) | frontière | §3.9 |
| PW41 | FW8 | l'état d'une manette s'écrit dans une structure de la forme de l'en-tête, par un pointeur valide (non lue) | `non vérifiée` — structure de la frontière, recopiée de l'en-tête, sa taille vérifiée par un essai ; aucun appel avant | frontière | §3.9 |
| PW42 | FW8 | la base de l'heure d'une lecture (GI7 : non écrite) | `non vérifiée` — paire d'horloges à chaque réveil ; refus d'une heure au-delà de `input.timestamp.max_skew_ms` (§3.9) | frontière | §3.9 |
| PW43 | FW7 | l'interface et ses objets ne s'emploient que sur le fil qui les a créés ; la règle de fils de GameInput n'a pas à être lue (GI12 la dit d'ailleurs plus large : tous ses objets sont « agiles ») | `type` : `GameInputSession` n'est pas `Send` | frontière | invariant 2 |
| PW44 | FW7 | GameInput ne prend pas l'inscription aux entrées brutes du processus quand on ne lui demande ni clavier ni souris (GI4 : sans son aide, il lit clavier et souris dans le processus ; par les entrées brutes, il prendrait l'inscription de FW2, M1) | `non vérifiée` — tenue d'ici là par le `contrôle` de PW7 (inscription relue, refaite, comptée) ; essai `gameinput_leaves_raw_input_registration_alone` sur la CI de Windows | frontière | §3.9 |
| PW45 | FW9 (P7) | les quatre moteurs bornés de 0 à 1 ; sans effet hors du focus ou sur un appareil parti (GI9, lue) | `frontière` : valeurs bornées par la frontière ; codée en P7 | frontière | §3.9 |
| PW46 | FW2, FW8 (amendement 12, point 11) | la façon dont la poignée d'attente du répartiteur se réarme : remise à zéro d'elle-même au réveil, ou baissée par `Dispatch` quand la file se vide, ou jamais (GI12, lue en entier : « signale quand du travail est disponible », rien de plus) | `non vérifiée` — la règle tient dans les deux premiers cas (travail restant repris par `Rearm::Again`, sans attendre de signal ; un réveil de trop ne coûte qu'une tranche vide) ; le troisième, et un `Dispatch` qui dirait « il reste du travail » sans rien livrer (point 25), sont **gardés** par un contrôle toujours actif (passages vides de suite comptés, qu'ils viennent d'un retour immédiat ou d'un `Again`, poignée déclarée bloquée au-delà de `input.gameinput.stuck_handle_wakes`, GameInput lu aux visées) ; `entrees-gameinput` lit l'en-tête et l'essai `gameinput_handle_rearms_after_dispatch` sur la CI de Windows le relève | frontière | §3.9, entrelacements |
| PW47 | FW7 (amendement 12, point 12) | après la dernière interface rendue, aucun fil du moteur d'exécution n'exécute plus son code, condition pour décharger sa bibliothèque (GI12 : non écrit ; seul son fil de travail par défaut est décrit, et GameInput y revient quand le répartiteur est rendu) | `non vérifiée` — **refusée pour toujours d'ici sa lecture : la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1) ; aucun déchargement n'est écrit, donc aucun appel ne dépend de cette précondition ; si une source de Microsoft l'établit un jour, un amendement peut écrire le déchargement | frontière | invariant 1 |
| PW48 | FW7 (amendement 12, point 16) | le rappel d'appareils peut-il être appelé pendant son inscription, hors d'une tranche de `Dispatch` ? (GI12, lue en entier : en v4, l'énumération est toujours asynchrone, l'énumération bloquante est retirée) | `frontière` : l'état du rappel est épinglé et le répartiteur pris **avant** l'inscription ; un avis qui tomberait pendant l'appel tomberait sur ce même fil (le répartiteur tenu) et trouverait un état valide ; le rappel ne fait que marquer une case bornée (invariant 4) | frontière | §3.9, entrelacements |
| PW49 | FW7 (amendement 12, point 28) | un candidat chargé dont l'initialisation a échoué (aucune interface rendue) peut rester chargé à côté du moteur qui sert sans le gêner, et n'a lancé aucun travail qui dépende d'un appel de notre part (GI12 : rien n'est écrit) | `non vérifiée` — le candidat échoué n'est jamais déchargé (même raison que PW47) ni rappelé ; `entrees-gameinput` lit le chargeur du paquet (MIT) pour ce qu'il fait d'un candidat refusé, et l'essai `gameinput_failed_candidate_tries_the_next`, sur la CI de Windows avec deux moteurs présents, vérifie que le second sert ; si deux moteurs se gênent, le refus d'un candidat mène au repli plutôt qu'au suivant, par amendement | frontière | §3.9 |
| PA1 | FA1 | GameController et les observateurs sur la file principale se posent sur le fil principal (marqueur du fil principal d'`objc2`, fiche lue par `gpu.md` P154) | `type` : marqueur du fil principal en argument ; `GcWatch` n'est pas `Send` | frontière | §3.6 |
| PA2 | FA1 | un gestionnaire est copié quand il est posé (A2) et appelé sur la file de l'appareil, posée à la file principale (le défaut, non relu mot à mot, lot `apple-pont-L1`) | `non vérifiée` — la file est posée explicitement | frontière | §3.6 |
| PA3 | FA1 | les arguments que le système passe aux gestionnaires sont valides (A2, section de sûreté, lue) ; nous n'appelons jamais un gestionnaire rendu par une lecture | `frontière` | système | §3.9 |
| PA4 | FA1 | l'écrivain de l'anneau n'est jamais emprunté deux fois (file principale sérielle ; le gestionnaire ne fait pas tourner la boucle) | `contrôle` : emprunt vérifié ; un échec perd l'événement et le compte | frontière | invariant 4 |
| PA5 | FA1 | un appareil vit tant que ses gestionnaires sont posés ; ils sont retirés avant de le lâcher | `possession` : la frontière garde chaque appareil | frontière | invariant 3 |
| PA6 | FA1 | les jetons des observateurs sont gardés et retirés à l'arrêt | `possession` | frontière | invariant 3 |
| PA7 | FA1 | la base de temps de l'heure d'un événement de GameController (non relue, lot `apple-pont-L1`) | `non vérifiée` — l'heure de réception est prise d'ici là | — | §3.9 |
| PA8 | FA2 | l'arrêt se fait sur le fil principal | `type` : `GcWatch` n'est pas `Send` ; sa destruction a donc lieu sur son fil | frontière | invariant 2 |
| PA9 | FA3 | les lectures des réglages de l'espace de travail se font sur le fil principal, et leurs règles de sûreté (non relues, lot `apple-pont-L1`) | `non vérifiée` — marqueur du fil principal ; aucune lecture avant que le lot ait relu leurs fiches ; d'ici là, les faits sont absents avec leur raison | frontière | §3.18 |
| PA10 | FA4 | un observateur posé avec la file principale reçoit la notification sur le fil principal, et son jeton se retire avant que l'état qu'il nomme soit lâché (A5 dit la notification postée « sur l'acteur principal » ; la règle du retrait n'est pas relue, lot `apple-pont-L1`) | `non vérifiée` — la frontière garde les jetons et les retire à sa destruction, sur le fil principal ; `ScreenWatch` n'est pas `Send` | frontière | invariant 3 |
| PA11 | FA4 | les noms des notifications observées et l'objet qui les poste (l'application pour les écrans, A5 ; l'espace de travail pour l'accessibilité, page non relue, lot `apple-pont-L1`) | `non vérifiée` — d'ici là, l'accessibilité de macOS se relit au retour du focus, sans observateur | frontière | §3.8, §3.18 |
| PA12 | FA1 à FA4 (amendement 2) | chaque message natif, chaque classe et chaque fonction de la frontière d'Apple existe sur chaque système où sa ligne est compilée (macOS, iOS, iPadOS, tvOS, visionOS) ; un message plus récent que le plancher n'est appelé que derrière un contrôle de version (la liaison `objc2` ne porte pas la disponibilité de chaque message, comme `gpu.md` P207) | `non vérifiée` — tenue par la frontière : chaque appel propre à un système est sous la condition de ce système (FA3 et FA4 : macOS seul) ; le lot `apple-pont-L1` relit chaque message dans les en-têtes des SDK de la machine et en dresse la liste au rapport, que la conformité contrôle ; tvOS et visionOS ne sont pas compilés tant que leurs bibliothèques standard ne sont pas installées (`gpu.md` §13.1) | frontière | §3.5 |
| PN1 | FN1 | le chorégraphe se prend sur un fil qui a un `Looper` du NDK (D1, lue) | `frontière` : la boucle prépare son `Looper` du NDK d'abord ; `ChoreographerLoop` n'est pas `Send` | frontière | §3.6 |
| PN2 | FN1 | les fonctions des niveaux d'API 29, 30 et 33 existent sur l'appareil (D1, lue) | `contrôle` : chargées par nom ; absente → chemin inférieur, ou bloqué et dit | frontière | invariant 6 |
| PN3 | FN1 | les données d'un rappel ne survivent pas au rappel (D1, lue) | `frontière` : recopiées pendant le rappel | système | §3.12 |
| PN4 | FN1 | l'état nommé par un rappel en attente vit jusqu'à son tir ; un rappel d'image ne s'annule pas (D1 n'offre d'annulation qu'au rappel de cadence, lue) | `possession` et `frontière` : l'état vit dans une case d'une table de `present.choreographer.slots` cases qui dure tout le processus ; une case n'est reprise qu'après le tir de son rappel ; table pleine : aucun rappel neuf (§6) | frontière | invariant 3 |
| PN5 | FN1 | l'index d'une chronologie est inférieur à leur nombre (D1, lue) | `contrôle` | frontière | invariant 5 |
| PN6 | FN2 | le réveil vise un `Looper` vivant | `possession` : `Looper` retenu par le réveilleur jusqu'au dernier porteur | frontière | entrelacements |
| PN7 | FN3 | un rappel d'image ne se pose que depuis le fil de sa boucle (le chorégraphe est propre au fil, D1, lue) | `frontière` : la demande lève un drapeau et réveille la boucle, qui pose le rappel | frontière | §3.12 |
| PN8 | structure : `LooperStop` et `VsyncRequest` `Send` et `Sync` | réveiller un `Looper` depuis un autre fil est permis (règle du NDK non relue ; si `ndk` 0.9 marque lui-même son type de boucle étrangère, aucune marque n'est posée ; lot `android-pont-L1`) | `non vérifiée` — le lot lit la règle avant de poser la marque ; si elle ne la permet pas, la demande et l'arrêt ne se verraient qu'au rappel suivant de la boucle, qu'un écran éteint ne donne plus : ce serait un écart dit, et le module `present` éteint en marche sous Android garderait un fil endormi | frontière | invariant 2 |
| PX1 | FX1 | charger le chargeur OpenXR exécute du code d'une bibliothèque du système ; la sûreté de ce chargement dans la crate (non relue, lot `openxr-pont-L1`) | `non vérifiée` — module bloqué d'ici là | — | §3.17 |
| PX2 | — | retirée (numérotation gardée) : les exigences des extensions graphiques d'OpenXR passent à l'audit des crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`, avec la création de la session (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX3 | — | retirée (numérotation gardée) : « l'appareil graphique survit à la session » se tient dans `gpu.md`, où vivent l'un et l'autre (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX4 | FX4 | l'ordre attendre (FX4), commencer et finir (`XrFrameGate` de `gpu.md`) de la boucle d'images, et ce que le runtime fait d'une image commencée et non finie (non relue mot à mot, lot `openxr-pont-L1`) | `non vérifiée` — l'ordre est tenu par la boucle de `t3dd_xr`, sur un seul fil (§3.17) ; les objets distincts de la crate pour attendre et pour la suite d'images (X1) | frontière | §3.17 |
| PX5 | — | retirée (numérotation gardée) : la chaîne d'images du runtime passe à `gpu.md` (P113), avec FX5 (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX6 | FX1, FX2, FX4 | l'ordre de destruction : la surface du runtime et ses chaînes (dans `gpu.md`) d'abord ; la session native, son instance et le chargeur ne meurent qu'après leur dernier usage (amendement 2) | `possession` — la session de la crate tient son instance (`SessionInner`, source d'`openxr` 0.22.0 lu par `gpu.md` le 2026-11-29) ; l'instance est une possession partagée qui tient son chargeur et ne le lâche qu'après la destruction de l'instance native (X2, lu le 2026-11-29) ; l'enveloppe, le flot et l'attente se lâchent dans n'importe quel ordre (`gpu.md` §3.20, point 5) | frontière | §3.17 |
| PX7 | structure : aucun objet d'OpenXR ne passe d'un fil à l'autre | le chargeur, l'instance, la session et ses parts (`gpu.md`) sont créés sur `t3dd-xr-frame` et n'en sortent pas (amendement 2 : `create_xr_session` est appelée sur ce fil, `gpu.md` §13.6) | `type` — aucune marque n'est posée à la main ; un type que la crate ne marque pas `Send` ne peut pas quitter le fil (le compilateur le refuse), et la règle du runtime sur le passage d'un fil à l'autre n'a pas à être lue | frontière | §3.17 |

**Comptes, recomptés par script le 2026-11-29, à l'amendement 2** : 15 fonctions, 50 préconditions (dont
trois marques `Send` ou `Sync` à poser à la main : PW26, PW27, PN8 ; PX7 n'en pose plus, aucun objet
d'OpenXR ne quittant `t3dd-xr-frame`) ; `non tenue` : 0 ; `retirée` : 3 (PX2, PX3, PX5, hors du
compte) ; `non vérifiée` : 29 (Windows 20 : PW1 à PW4, PW6, PW8 à PW12, PW17, PW18, PW21 à PW28 ;
Apple 6 : PA2, PA7, PA9, PA10, PA11, PA12 ; Android 1 : PN8 ; OpenXR 2 : PX1, PX4) ; tenues par le
type, la possession, la frontière ou un contrôle toujours actif : 21 (Windows 6 : PW5, PW7, PW13,
PW14, PW19, PW20 ; Apple 6 : PA1, PA3 à PA6, PA8 ; Android 7 : PN1 à PN7 ; OpenXR 2 : PX6, par la
possession, et PX7, par le type). À l'amendement 1 : 49 préconditions, 30 `non vérifiées`, 19 tenues.
**À l'amendement 12** (GameInput, comptées à la main le 2026-11-30) : 18 fonctions (FW7, FW8, FW9
en plus) ; **67 préconditions** (PW29 à PW45 en plus, toutes pour Windows) ; `non vérifiée` : **36**
(Windows 27 : les 20 d'avant, plus PW29, PW30, PW32, PW40, PW41, PW42, PW44) ; tenues : **31**
(Windows 16 : les 6 d'avant, plus PW31, PW33 à PW39, PW43, PW45) ; aucune marque `Send` ou `Sync` de
plus. **Après la troisième conformité** (amendement 12, points 11, 12 et 16 ; comptées à la main le
2026-11-30) : toujours 18 fonctions ; **70 préconditions** (PW46 à PW48 en plus) ; `non vérifiée` :
**38** (Windows 29 : les 27 d'avant, plus PW46 et PW47) ; tenues : **32** (Windows 17 : les 16
d'avant, plus PW48, par la frontière) ; Apple, Android et OpenXR inchangés (6, 1 et 2 non vérifiées ;
6, 7 et 2 tenues) ; aucune marque `Send` ou `Sync` de plus. **Après la quatrième conformité**
(amendement 12, point 28 ; compté à la main le 2026-11-30) : **71 préconditions** (PW49 en plus) ;
`non vérifiée` : **39** (Windows 30) ; tenues : **32** (inchangé).
Aucune précondition non vérifiée n'est appelée avant que son lot l'ait lue : chacune dit ce qui la
refuse d'ici là.

