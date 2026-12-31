# Banc — prep-boutons-windows

Banc préparatoire de la part Windows de la spec 403 (« Fenêtre : en-tête et boutons du système »).
Il répond à la question 12 de la présentation : les vrais boutons de Windows, dessinés par Windows
dans notre en-tête, ajoutent-ils du retard à l'écran ? Il n'emploie aucun code du moteur.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `05-criteres-chiffres.md` ; la question 12 de la présentation |
| **Chantier d'introduction** | P2 (part Windows de `fenetre-en-tete`) |
| **Commande** | sous Windows, depuis la racine du dépôt, arbre propre : `cargo run --release --locked --manifest-path bench/prep-boutons-windows/Cargo.toml --target-dir target/bench/prep-boutons-windows --` |
| **Sortie** | `bench/resultats/P2/prep-boutons-windows.json` ; un essai (`--trial`) écrit sous `bench/resultats/brut/prep-boutons-windows/` |
| **Durée** | calcul, pas une mesure : 16 cas de 360 images, 15 tours, environ 25 min à 60 images par seconde |
| **Contrôle sur GitHub** | `.github/workflows/window-buttons.yml`, à chaque envoi d'une branche `lot/windows-boutons…` qui change le code du banc |

## État : la comparaison par DWM est faite, la vraie machine reste due

**Quand Windows assemble les fenêtres (DWM), les vrais boutons ne coûtent rien de mesurable :
+0,01 ms, pour un bruit de 0,98 ms.** Une image dure 15,6 ms sur cette machine.
**Là où une fenêtre opaque sait sauter DWM, le retard n'est pas mesuré.** Il faut une vraie carte
graphique et un vrai écran.

Essai du 2026-12-25 sur une machine de GitHub (`windows-latest`, passage 51714959362, commit
`ff940d6c9`), 15 tours, 120 images cherchées à l'écran par cas et par tour, rythme `refresh` :

| Forme | Taille | Vu à l'écran, médiane | Quartiles | p95 | Écart avec `frameless` | Bruit | Verdict |
|---|---|---:|---:|---:|---:|---:|---|
| `frameless` | fenêtre | 31,37 ms | 31,24 à 31,50 | 46,41 | — | — | — |
| `system-buttons` | fenêtre | 31,31 ms | 31,19 à 31,45 | 46,28 | +0,01 ms | 0,98 ms | dans le bruit |
| `drawn-buttons` | fenêtre | 31,35 ms | 31,24 à 31,49 | 46,35 | +0,08 ms | 0,98 ms | dans le bruit |
| `opaque-visual` | fenêtre | 31,35 ms | 31,24 à 31,49 | 46,31 | +0,06 ms | 0,98 ms | dans le bruit |
| `frameless` | écran | 31,40 ms | 31,29 à 31,54 | 46,46 | — | — | — |
| `system-buttons` | écran | 31,35 ms | 31,24 à 31,51 | 46,60 | +0,04 ms | 0,98 ms | dans le bruit |
| `drawn-buttons` | écran | 31,39 ms | 31,28 à 31,53 | 46,39 | -0,16 ms | 0,98 ms | dans le bruit |
| `opaque-visual` | écran | 31,42 ms | 31,30 à 31,58 | 46,43 | -0,03 ms | 0,98 ms | dans le bruit |

« Vu à l'écran » est `seen_ms`. L'écart compare les moyennes des tours, pas les médianes du tableau.

Ce que cette machine a dit :

- **Windows dessine bien ses trois boutons dans notre en-tête.** La photo de l'écran les montre, à
  travers le trou transparent, sur 146 × 30 pixels. Leur fond était blanc, à la couleur de Windows.
- **Aucun instant d'affichage** : `GetFrameStatistics` répond, mais tous ses champs d'horloge valent
  0. `delay_ms`, `images_waiting` et `modes` sont donc vides : non mesurés.
- **Aucun plan matériel** : `CheckHardwareCompositionSupport` et `CheckOverlaySupport` donnent 0.
  La carte est « Microsoft Basic Render Driver ». Que tout passe par DWM en est déduit, pas lu.
- **PresentMon 2.6.1** a démarré, puis s'est arrêté sans écrire de fichier d'images (passage
  51713121289).
- **Le rythme `tearing`** : ce même passage (commit `a545352d1`, 5 tours) n'a montré aucun écart hors
  du bruit. Ce bruit dépassait une image dans deux cas sur six : il ne tranche rien.

## Ce que le banc mesure

Le délai entre la demande d'affichage d'une image (`Present`) et le balayage de l'écran qui la
montre, pour la même fenêtre sous quatre formes.

| Forme | Bordure de Windows | Image | Boutons |
|-------|--------------------|-------|---------|
| `frameless` | non étendue | swapchain de la fenêtre, opaque | aucun |
| `system-buttons` | étendue sous l'en-tête (`DwmExtendFrameIntoClientArea`) | swapchain d'un visuel DirectComposition, alpha prémultiplié, trou transparent sous les boutons | ceux de Windows |
| `drawn-buttons` | non étendue | swapchain de la fenêtre, opaque | trois rectangles dessinés dans l'image |
| `opaque-visual` (témoin) | non étendue | swapchain d'un visuel DirectComposition, opaque | aucun |

Le témoin sépare deux coûts : celui du visuel, et celui de la transparence avec la bordure étendue.

**Pourquoi un visuel pour les vrais boutons.** Windows dessine ses boutons sous l'image : ils se
voient seulement là où l'alpha de l'image vaut 0 (source 1). La swapchain transparente du banc est
celle d'un visuel (`CreateSwapChainForComposition`, sources 3 et 4).

Le banc ne mesure pas :

- le délai de la souris à l'écran, ni le temps propre de l'écran ;
- le coût du dessin de l'éditeur : chaque image est un simple effacement ;
- le menu d'ancrage de Windows 11 (`HTMAXBUTTON`, source 5), qui ne touche pas l'affichage ;
- Vulkan : le mainteneur y a déjà choisi nos boutons.

## Scène ou charge

Une fenêtre à la fois. Chaque image efface tout en gris (64 pas, aucun pas ne se répète d'une image
à la suivante), puis l'en-tête en bleu, puis les boutons ou le trou. Aucune graine.

## Protocole

- Build : `release`, commit écrit dans le résultat.
- Machine : la partie « machine » est celle de `bench/shared/`. Une mesure attend une machine calme.
  Sous Windows, elle lit la charge des programmes ; elle ne lit ni la chaleur ni le mode d'énergie.
- Rythmes : `refresh` attend le balayage (`Present(1, 0)`) ; `tearing` ne l'attend pas
  (`Present(0, ALLOW_TEARING)`). Si le système ne l'offre pas, `refusals` le dit.
- Tailles : `window` (960 × 600) et `screen` (la fenêtre couvre l'écran).
- Une image attend le signal de la swapchain, se dessine, part. Une seule image peut attendre
  (`SetMaximumFrameLatency(1)`) : le délai le plus court que ce chemin permet.
- Échauffement : 60 images écartées. Répétitions : 240 images par cas et par tour, 15 tours. Chaque
  tour commence un cas plus loin.
- Une seconde lecture suit : 60 images, une à la fois, sont cherchées à l'écran lui-même. Le banc
  présente une image, puis lit le pixel du milieu de la fenêtre jusqu'à ce qu'il change. Elle sert
  là où le système ne dit pas l'instant d'affichage.
- Comparer : la règle du bruit de DEC-103, entre les moyennes des tours (leur médiane et leur écart
  interquartile). Une image s'affiche à un balayage : une médiane saute d'un balayage à l'autre, une
  moyenne suit la part des images en retard.
- Preuve des boutons : le premier tour lit les pixels de l'écran à la place que Windows donne à ses
  boutons (`DWMWA_CAPTION_BUTTON_BOUNDS`), sans le quart du haut ni celui du bas : la bordure de
  Windows n'est pas un bouton. Plusieurs couleurs disent qu'ils sont dessinés.

## Réglages

Chaque paramètre est une variable d'environnement, lue une fois avant tout ; une valeur mal
comprise arrête le passage (code 2). Ceux de la partie « machine » sont dans
`bench/shared/src/lib.rs`.

| Réglage (`T3DD_PREP_BOUTONS_WINDOWS_…`) | Défaut | Sens |
|---|---|---|
| `FORMS` | les quatre | formes comparées |
| `PACES` | `refresh,tearing` | rythmes |
| `SIZES` | `window,screen` | tailles |
| `ROUNDS` | 15 (1 en essai) | tours ; 10 au moins pour une mesure |
| `IMAGES` | 240 | images gardées par cas et par tour |
| `WARMUP_IMAGES` | 60 | images écartées d'abord |
| `LOOKED_FOR_IMAGES` | 60 | images cherchées ensuite à l'écran |
| `BUFFERS` | 2 | images de la swapchain |
| `FRAME_LATENCY` | 1 | images que le système peut garder en attente |
| `DISCARD` | 0 | 0 : `FLIP_SEQUENTIAL`, le seul effet que la documentation admet pour un visuel (source 3) ; 1 : `FLIP_DISCARD` |
| `WIDTH`, `HEIGHT`, `PLACE` | 960, 600, 40 | fenêtre, en pixels |
| `HEADER_HEIGHT`, `BUTTON_WIDTH` | 40, 46 | en-tête et boutons dessinés, en pixels ; l'en-tête : la moitié de `HEIGHT` au plus |
| `WAIT_LIMIT_MS` | 2000 | attente la plus longue ; au-delà, le passage est refusé ; si seule la lecture de l'écran s'arrête, les délais déjà lus restent |

Niveau de rendu : sans objet. Le contrôle sur GitHub change cinq réglages : 15 tours, rythme
`refresh` seul, 30 images d'échauffement, 30 images gardées, 120 images cherchées à l'écran.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `delay_ms` | ms | instant du balayage qui montre l'image, moins instant lu juste avant `Present` ; médiane, quartiles, p95, extrêmes |
| `seen_ms` | ms | premier instant où le pixel lu à l'écran change, moins instant lu juste avant `Present` ; mêmes figures |
| `more_ms`, sous `delay` et `seen` | ms | médiane des moyennes des tours de la forme, moins celle de `frameless`, même taille et même rythme |
| `noise_ms` | ms | seuil de DEC-103 : sous lui, l'écart ne se lit pas |
| `rounds` | nombre | tours lus de la forme, puis de `frameless` ; sous le nombre qu'une mesure demande, le verdict est « not measured » |
| `more_refreshes` | balayages | `more_ms`, divisé par la durée d'un balayage |
| `images_waiting` | nombre | images parties et pas encore dites affichées, juste après `Present` |
| `refreshes_between_images` | balayages | temps entre deux images affichées l'une après l'autre : 1 = régulier |
| `images_read` | nombre | images dont le système a dit l'instant ; les autres ne comptent pas |
| `modes` | nombre | façon d'afficher dite par `IDXGISwapChainMedia`, quand la swapchain la donne |

L'instant du balayage vient de `GetFrameStatistics` : `SyncQPCTime`, moins les balayages passés
depuis `PresentRefreshCount`. Il ne dit pas quand la lumière quitte l'écran.

## Le dossier de l'`unsafe`

Les appels de Windows vivent dans `crates/t3dd_window_frame_probe`. Aucune crate du moteur n'en
dépend. Elle se supprime quand la part Windows de la spec 403 est écrite. Précision : elle reste
tant que la mesure sur un vrai PC est due.

`t3dd_win32_bridge` étend aussi la bordure, pour l'en-tête du moteur. Le banc ne l'emploie pas : il
compare des fenêtres nues, sans le crochet ni les règles de cet en-tête. Son aide aux essais lit des
pixels, mais elle est absente d'un build `release`.

1. **Recherche (2026-12-25)** d'une voie sans `unsafe`, sur le web : une bibliothèque sûre pour
   Direct3D 12, DXGI, DirectComposition et DWM.
2. **Ce qui écarte chaque piste** :

   | Piste | Pourquoi non |
   |-------|--------------|
   | [`wgpu`](https://docs.rs/wgpu) (`Dx12SwapchainKind::DxgiFromVisual`) | la recherche n'y a trouvé ni l'instant d'affichage, ni l'extension de la bordure |
   | [`d3d12`](https://docs.rs/crate/d3d12/latest/source/src/dxgi.rs) 22.0.0 | ses propres fonctions restent `unsafe` |
   | [`dxplr`](https://docs.rs/crate/dxplr/latest) | se dit instable ; aucun appel de DWM trouvé |
   | [`rusty-d3d12`](https://docs.rs/crate/rusty-d3d12/latest), [`oxidx`](https://docs.rs/crate/oxidx/0.3.0) | vus dans la liste de la recherche, pas examinés en détail |
   | `windows` 0.62, déjà au projet (MIT OR Apache-2.0) | retenue : elle couvre tout, chaque appel est `unsafe` |

3. **Ce que l'`unsafe` enveloppe** : ouvrir, montrer et fermer une fenêtre ; étendre la bordure ;
   créer la carte, la swapchain et le visuel ; dessiner et présenter ; lire l'horloge, l'instant
   d'affichage et les pixels de l'écran. Tout vit sur un seul fil, dans une fonction sûre, `run`.
   Chaque bloc porte son commentaire `SAFETY` et une seule opération.

## La marche sur une vraie machine Windows

Il faut Windows 11, une vraie carte graphique et un écran branché. Fais-la deux fois si possible :
sur un portable (carte intégrée) et sur une machine à carte séparée.

1. Branche le secteur. Ferme les autres programmes. Garde un seul écran allumé.
2. Installe Git et Rust (`rustup`), puis prends la branche du banc.
3. Ouvre PowerShell à la racine du dépôt. Lance la commande du tableau. Ne touche ni la souris ni le
   clavier jusqu'à la fin.
4. Lis `against_frameless`, formes `system-buttons` et `drawn-buttons`, rythme `refresh`.
   `delay.more_refreshes` dit le retard en images ; `delay.verdict` dit s'il dépasse le bruit.
5. Lis `machine.overlay_flags` et `machine.hardware_composition_flags`. Zéro partout : la machine
   n'a pas de plan matériel, et toute fenêtre ordinaire passe par DWM.
6. Pour le mode d'affichage, télécharge PresentMon 2.6.1 (licence MIT, un seul fichier, rien à
   installer). Ouvre un second PowerShell en administrateur. Lance, pour chaque forme :

   ```
   PresentMon-2.6.1-x64.exe --process_name prep-boutons-windows.exe --output_file <forme>.csv --terminate_on_proc_exit
   ```

   Dans le premier PowerShell :

   ```
   $env:T3DD_PREP_BOUTONS_WINDOWS_FORMS = "<forme>"
   $env:T3DD_PREP_BOUTONS_WINDOWS_LOOKED_FOR_IMAGES = "0"
   target\bench\prep-boutons-windows\release\prep-boutons-windows.exe --trial
   ```

   Lis la colonne `PresentMode`. « Composed: Flip » passe par DWM. « Hardware… Independent Flip »
   saute DWM.
7. Le retard est réel si `frameless` saute DWM, si `system-buttons` passe par DWM, et si l'écart
   dépasse le bruit. Rends alors le chiffre au mainteneur : le défaut du réglage
   `system_ui.buttons.drawn_by` change (spec 403).

## Limites

- Une machine de GitHub ne vaut pas mesure (`docs/regles/08-machine-de-reference.md`).
- `seen_ms` lit l'écran par le processeur (`GetPixel`). Cette lecture prend du temps et peut gêner
  l'affichage direct. Elle compare les formes ; elle ne donne pas le retard ressenti.
- Le banc ne sait pas nommer le mode d'affichage : Direct3D 12 n'a pas donné
  `IDXGISwapChainMedia` sur cette machine. PresentMon le dit, sur une vraie machine.
- Aucune page lue ne dit si une image transparente peut sauter DWM. Le matériel sait mélanger un
  plan transparent (source 7) ; ce que Windows en fait reste à mesurer.
- Les boutons dessinés par le banc sont de simples rectangles : ni survol, ni clic.

## Sources (lues le 2026-12-25)

1. [Bordure sur mesure avec DWM](https://learn.microsoft.com/en-us/windows/win32/dwm/customframe) :
   « must have pixel data with an alpha value of 0 » ; `WM_NCCALCSIZE`, `DwmDefWindowProc`.
2. [Le modèle « flip » de DXGI](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model) :
   les trois cas d'affichage direct ; « down to 1 frame of latency […] with graceful fallback to the
   minimum possible when composed ».
3. [`CreateSwapChainForComposition`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgifactory2-createswapchainforcomposition) :
   `FLIP_SEQUENTIAL` exigé.
4. [`DXGI_ALPHA_MODE`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ne-dxgi1_2-dxgi_alpha_mode).
5. [Menu d'ancrage de Windows 11](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu) :
   répondre `HTMAXBUTTON` à `WM_NCHITTEST` ; valable aussi pour des boutons dessinés par nous.
6. [`GetFrameStatistics`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics)
   et [`DXGI_FRAME_STATISTICS`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ns-dxgi-dxgi_frame_statistics).
7. [Plans matériels superposés](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/multiplane-overlay-hardware-requirements) :
   le matériel sait mélanger un plan à alpha prémultiplié.
8. [Glossaire de la composition](https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain-glossary) :
   l'affichage indépendant saute DWM et « allows for lower latencies ».
9. [PresentMon](https://github.com/GameTechDev/PresentMon) 2.6.1, licence MIT : lancé à part, jamais lié.
