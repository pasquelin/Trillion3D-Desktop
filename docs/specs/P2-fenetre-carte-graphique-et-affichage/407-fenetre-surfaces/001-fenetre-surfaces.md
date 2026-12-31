# 407 — `fenetre-surfaces`

- **Famille** : P2
- **État** : EN COURS. La part macOS est faite (fusionnée le 2026-12-24). La part Windows est écrite, relue et contrôlée en conformité le 2026-12-26, fusionnée. La part Linux est écrite le 2026-12-26 et fusionnée : X11 est servi. Sous Wayland, le service refuse : l'interface du programme doit dessiner la liste dans la fenêtre, et aucune ne le fait avant la spec 358. Restent le banc B11 et les essais sur de vrais écrans.
- **Ce que c'est** : le temps de la fenêtre pour le service « surfaces (les listes, le sélecteur de couleur et les bulles dans des fenêtres de la réserve unique) » de `system_ui` (contenu écrit ci-dessous)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-surfaces`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : surfaces (les listes, le sélecteur de couleur et les bulles dans des fenêtres de la réserve unique).
- **Fichiers** : non dit dans le découpage ; écrit ci-dessous
- **Dépend de** : non dit dans le découpage ; écrit ci-dessous
- **Critère de fin** : non dit dans le découpage ; écrit ci-dessous
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Choix du mainteneur

1. **Pour nommer ces demandes en Rust : « Il ajoute system_ui ».** Choisi le 2026-12-25. Un jeu ajoute le module `system_ui`.
2. **Pour les listes sous Linux avec Wayland (question 16) : « Dans la fenêtre (Recommandé) ».** Choisi le 2026-12-26, par questionnaire. Nous dessinons la liste et le sélecteur de couleur à l'intérieur de la fenêtre. Ils ne dépassent pas son bord : ils se retournent ou défilent. Ce choix change la partie 14.5 pour ce seul cas : DEC-275 y interdisait de dessiner une liste dans la fenêtre. Nous passerons aux petites fenêtres natives quand winit 0.31 sera stable (0.31.0-beta.5 le 2026-12-08).

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

Une « surface » est une petite fenêtre sans cadre, au-dessus d'une fenêtre de l'interface : une liste, un sélecteur de couleur ou une bulle.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | La demande, la place rendue et les neuf causes de fermeture utiles hors de Wayland. `place_raised` est la seule fonction qui place une surface. |
| 14.5 | macOS, Windows et X11 : la surface sort d'une réserve unique de fenêtres cachées. Le clavier reste à la fenêtre propriétaire. Les règles de fermeture sont celles de 14.5. |
| 14.6 | Le fait `platform.appearance.scrollbars` ; les événements `system_ui.app_activation_changed` et `system_ui.os_box_opened`. |
| 14.8 | Commandes `system_ui.popup.create`, `.set`, `.destroy` et `.list` ; leurs trois événements ; les réglages `system_ui.popup.*` ; `system_ui.status` dit le chemin pris et l'état de la réserve. |

**Limite avec `fenetre-bulles-systeme`** (spec 408, ligne 410 du plan). Ce lot-ci sert la bulle **dessinée par l'interface**, dans une fenêtre de la réserve qui laisse passer le pointeur. La spec 408 garde la bulle **dessinée par le système**, sa capacité `[tooltip]` et le défaut de `editor.tooltip.host`. Ce lot-ci ne touche à aucun des trois.

**Fichiers** : `crates/t3dd_platform/src/raised.rs`, et les demandes neuves de `client.rs`, `pump.rs`, `header.rs`, `winit_backend.rs` ; `crates/t3dd_metal_bridge/src/system_sheet.rs` (F39) ; `crates/t3dd_platform/src/winit_backend/free_unix.rs` (X11) ; `crates/t3dd_math/src/rect.rs` ; `crates/t3dd_win32_bridge/src/raised_window.rs` ; `crates/t3dd_system_ui/` (`src/popup.rs`, `src/popup_commands.rs`, `src/shell/popup/`) ; `crates/t3dd_settings/src/fact.rs` ; `crates/t3dd_editor/src/engine_settings.rs` ; `docs/help/en/gpu-and-display/system-popups.md` ; `tools/crates.tsv` et la carte des crates.

**Dépend de** : `fenetre-en-tete` (spec 403) ; `fenetre-alertes-notifications` (spec 405) et `fenetre-boites-fichiers` (spec 406), dont une boîte ferme les surfaces.

**Essais nommés** (14.12) : `popup_flips_at_the_work_area_edge`, `popup_takes_the_scale_of_its_display`, `popup_from_pool_allocates_nothing`, `hidden_pool_costs_no_wake`, `hidden_pool_releases_its_surface_after_keep`, `reclaimed_window_is_said_to_the_interface`.

## Critère de fin

1. Sous macOS, sous Windows et sous X11, une surface s'ouvre au-dessus de sa fenêtre, entière dans la zone de travail de son écran.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien. La réserve ne demande qu'un réveil, au bout de `keep_ms`.
4. Aucun `unsafe` neuf sous macOS ni sous Linux. Sous Windows, chaque `unsafe` neuf est dans `t3dd_win32_bridge`, et son dossier est ici.
5. Sous Wayland, le service refuse par `system_ui.unavailable`, avec sa raison. L'interface sait qu'elle dessine la liste dans la fenêtre (choix 2).
6. Le banc B11 (14.12) se passe sur la machine de mesure, quand l'interface dessine dans ces fenêtres (spec 358, `editeur-services-systeme`).

## Précisions écrites par ce lot

1. **Les contrats vivent dans `t3dd_system_ui`**, comme ceux des alertes. `place_raised` vit dans `t3dd_platform`, comme 14.1 le demande.
2. **Windows répondait `system_ui.unavailable`** jusqu'au 2026-12-26. La part Windows le sert (précisions W1 à W15). X11 est servi depuis le même jour (précisions L1 à L12). Wayland répond `system_ui.unavailable`, par choix (choix 2).
3. **Une surface se place tout de suite, depuis tout fil.** Le fil principal garde la place des fenêtres et la zone de travail des écrans. La réponse donne donc la place sans attendre.
4. **Une surface a un numéro**, en plus de sa fenêtre : la réserve redonne la même fenêtre à la surface suivante.
5. **La réserve se remplit après la première ouverture**, ou d'avance avec `prewarm`. Elle ne fait aucune fenêtre dans un programme qui n'ouvre aucune surface.
6. **`prewarm` vaut `false` partout.** 14.8 disait `true` dans l'éditeur. Or l'éditeur n'emploie pas encore ce service : trois fenêtres ne serviraient à rien. La spec 358 change ce défaut avec l'éditeur.
7. **`pool_bytes` vaut 0, qui veut dire « la règle de 14.8 »** : la moitié du plus grand écran, par place de la réserve. Le compte est estimé : quatre octets par pixel, trois images par fenêtre.
8. **`pool` s'applique tout de suite.** 14.8 demandait un redémarrage du module.
9. **`stays_open` sert le sélecteur de couleur.** La surface reste ouverte quand la personne clique, tourne la molette ou travaille ailleurs. 14.5 (DEC-277) voulait une fenêtre de l'éditeur, hors de la réserve ; le découpage (pas 8b) la veut dans la réserve. Le service permet la seconde lecture, et n'empêche pas la première : la spec 358 choisit.
10. **Échap ferme les bulles et la dernière surface ouverte.** Un second appui ferme la suivante.
11. **La touche Échap et le clic arrivent aussi à l'interface.** Le service ferme la surface d'abord.
12. **`system_ui.popup.focus_settle_ms` s'ajoute aux réglages.** Le système retire le clavier à une fenêtre un peu avant de le donner à la suivante. Sans ce délai, une liste se fermerait en s'ouvrant.
13. **La fenêtre propriétaire garde le clavier.** winit le donnerait à chaque fenêtre qu'il montre de nouveau. AppKit montre donc la surface, par la fonction F39 de `t3dd_metal_bridge`, sans `unsafe` neuf. Un clic dans la surface lui donne encore le clavier : le service le rend aussitôt à sa fenêtre.
14. **Une boîte ou un menu du clic droit du système ferme les surfaces dès qu'il est demandé**, et non quand il s'affiche. L'événement `system_ui.os_box_opened` part au même moment : 0 une alerte, 1 une boîte de fichiers, 2 un menu (spec 404, précision 24). Une boîte ne s'attache jamais à une surface, mais à la fenêtre au-dessous.
15. **Le fait `platform.appearance.scrollbars` se lit au départ, puis à chaque retour dans le programme.** L'avis du système demanderait un `unsafe`. La personne change ce choix dans les réglages du système, donc hors du programme.
16. **La zone de travail se relit à chaque ouverture et fermeture d'une surface, à chaque retour dans le programme et à chaque changement d'écran.** Une surface mal placée est alors replacée.
17. **Deux fonctions de plus dans `objc2-app-kit`** : `NSScreen` (zone de travail) et `NSScroller` (barres de défilement) ; `NSGeometry` dans `objc2-foundation`. Aucun paquet neuf, tous les appels sont sûrs.
18. **Une fenêtre peut changer de propriétaire, laisser passer le pointeur et rendre sa surface** : trois changements neufs de `t3dd_platform`, employés par la réserve seule. Aucune commande de `window.*` ne les offre.
19. **Une ancre hors de tout écran prend l'écran le plus proche.** Une fenêtre peut dépasser du bord : sa liste ne part pas sur un autre écran.
20. **`system_ui.popup.create` et `.set` n'ont pas d'image** : ce que la surface montre vient de l'interface (spec 358). Jusque-là, la fenêtre est transparente et vide.
21. **`system_ui.popup.destroy` ne rend pas la cause de la fermeture** : l'événement la donne, pour cette surface comme pour les autres.
22. **`system_ui.popup.list` donne la taille des fenêtres en réserve**, et `system_ui.status` donne le nombre de fils, comme 14.8 le demande. Les deux valent sur chaque système servi, depuis le 2026-12-26 (précision W11).
23. **Les enregistrements `SystemUiAnswer`, `RaisedPlaced` et `RaisedClosed` de 14.1 n'existent pas** : les événements du service les remplacent.
24. **La réserve demande les fenêtres qui lui manquent à quatre moments, une fois à chacun** : une surface s'ouvre, une fenêtre du programme se montre, une fenêtre du programme se ferme, un réglage du module change. Le refus d'une fenêtre ne relance jamais la réserve.
25. **L'éditeur refuse encore toute surface de ce service** : il ne prête que ses propres fenêtres. La surface se ferme aussitôt, avec la cause 8 (sa fenêtre a disparu). La spec 358 ouvre ce passage.

### La part Windows

- **W1. Mêmes commandes, réponses, événements et réglages que sous macOS.** Le code des surfaces est commun. Un petit fichier par système dit seulement ce que le système sait (`shell/popup/appkit.rs`, `shell/popup/win32.rs`).
- **W2. Windows compte le bureau en pixels, macOS en points.** Chaque fenêtre et chaque écran dit combien de ses pixels fait une unité du bureau. Une liste qui passe sur un écran d'une autre échelle garde sa taille pour l'œil.
- **W3. La fenêtre de la réserve change de propriétaire** juste avant de se montrer. Windows la ferme et la réduit alors avec sa nouvelle fenêtre, et plus avec la première. Si Windows refuse, elle reste à la première.
- **W4. La surface se montre devant toutes les fenêtres ordinaires**, comme un menu du système. Aucune fenêtre ne prend le clavier, et la fenêtre propriétaire ne change pas de rang.
  La partie 14.5 promet les coins ronds et l'ombre du système à une fenêtre opaque sous Windows 11. La promesse est gardée, mais pas encore tenue. La fenêtre est aujourd'hui transparente (précision 20), et le code ne les demande pas. L'interface dessinera les coins et l'ombre avec la spec 358.
- **W5. Un clic dans la surface ne lui donne jamais le clavier.** Sous macOS elle le prend, puis le service le rend (précision 13). Sous Windows elle ne le prend pas du tout, ni par la souris, ni par le doigt ou le stylet. Un programme en usage garde donc le clavier quand la personne clique dans une surface `stays_open` d'un autre.
- **W6. winit montre la surface.** Une fenêtre faite sans activation n'est jamais activée quand winit la montre. Aucun appel à nous n'est utile ici.
- **W7. La bulle laisse passer le pointeur** par winit (`set_cursor_hittest`). Windows ne montre pas une telle fenêtre avant de connaître son opacité : la frontière la dit opaque. Le dessin dans cette fenêtre se contrôle avec la spec 358.
- **W8. La molette reste à la surface qui est sous le pointeur**, même si Windows la donne à la fenêtre qui a le clavier. La personne règle cela dans Windows. Le service suit donc le pointeur, sur tous les systèmes.
- **W9. Le fait des barres de défilement** se lit par `UISettings.AutoHideScrollBars`, sans `unsafe`, aux moments de la précision 15. Il est absent avant Windows 10 version 1903.
- **W10. Un clic sur la barre de titre du système ne ferme pas la surface.** winit ne dit pas ce clic, comme sous macOS. La surface se ferme dès que la fenêtre bouge. Un en-tête à nous dit ce clic : la surface se ferme aussitôt.
- **W11. `system_ui.popup.list` donne `size_px` pour chaque fenêtre en réserve**, et `system_ui.status` donne `popup_pool_threads`. Ce nombre compte les fenêtres cachées qui tiennent encore une surface : chacune garde un fil de présentation endormi. Il tombe à zéro après `keep_ms`. La liste ne donne pas l'écran d'une fenêtre cachée : elle n'est sur aucun.
- **W12. Une surface refusée ou perdue se dit comme sous macOS** (précisions 24 et 25).
- **W13. Une fenêtre réduite ferme ses surfaces.** Quand Windows rend cette fenêtre, il montre de nouveau les fenêtres qu'il a cachées avec elle. La frontière refuse ce retour : la fenêtre de la réserve reste cachée.
- **W14. Une liste ou une bulle n'a pas de bouton dans la barre des tâches.** winit en demande un pour chaque fenêtre, même possédée. Le service demande donc de s'en passer.
- **W15. La taille et la place se demandent deux fois avant de montrer la surface.** Un écran d'une autre échelle change la taille d'une fenêtre qui y arrive. La taille rendue peut déplacer son coin. Aucun essai sur deux vrais écrans ne le prouve encore.

### La part Linux

**Sous X11, une surface est une fenêtre à part :**

- **L1. Mêmes commandes, réponses, événements et réglages que sous macOS et Windows.** Le code des surfaces est commun. `shell/popup/x11.rs` dit seulement ce que le bureau sait. X11 compte le bureau en pixels, comme Windows (W2).
- **L2. Le gestionnaire de fenêtres ne touche pas aux surfaces** (`override_redirect`). Il ne leur met pas de cadre et ne leur donne jamais le clavier. Un clic dans la surface ne le prend donc pas (S9, S10).
- **L3. Le moteur fait alors ce que le gestionnaire ne fait pas**, dans `t3dd_platform` (`free_unix.rs`) : il lie la surface à sa fenêtre, il la range dans la pile, il dit où elle est. Les menus et les bulles de l'éditeur en profitent aussi.
- **L4. Le lien est la propriété `WM_TRANSIENT_FOR`** (S9). Elle suit la surface quand la réserve la donne à une autre fenêtre.
- **L5. Le rang suit le programme en usage.** Quand une de nos fenêtres a le clavier, la surface est devant toutes les fenêtres. Quand la personne part, la surface passe juste au-dessus de sa fenêtre, sous l'autre programme. Cela sert seulement une surface `stays_open` : les autres se ferment. Le gestionnaire ne connaît pas la surface : s'il range de nouveau ses fenêtres, le moteur remet la surface au-dessus de la sienne (L5 bis). Une surface demandée pendant que la personne est ailleurs s'ouvre devant tout, comme sous Windows (W4).
- **L5 bis. Un fil lit ce que le gestionnaire change** (demande 418) : `t3dd-x11-watch`, car winit ne transmet pas les avis de la racine. Quand l'ordre des fenêtres change, le moteur remet une surface au-dessus de sa fenêtre, et de la fenêtre de celle-ci si elle est une palette, seulement si elle est passée dessous : il ne dispute donc jamais sa place à un autre programme. Une surface mise sous l'autre programme au départ de la personne y reste : le gestionnaire peut descendre la palette après elle. Quand la personne montre un autre bureau virtuel que celui de la fenêtre, le moteur cache la surface sans la fermer, puis la rend au retour. Une surface ouverte par une commande pendant ce temps attend aussi ce retour pour se montrer. Le réglage `window.menus_follow_desktop` éteint ce second point.
- **L6. winit ne dit pas où va une telle fenêtre.** Il attend l'avis du gestionnaire, qui ne vient pas. Le moteur relit donc la place après chaque demande, et `window.list` est juste.
- **L7. La zone de travail se lit à trois endroits, dans cet ordre** :

  | Ce que le bureau écrit | Quand il sert |
  |------------------------|---------------|
  | `_GTK_WORKAREAS_D<n>` : une zone par écran | dès qu'il existe |
  | `_NET_WORKAREA` : une seule zone pour tous les écrans | avec un seul écran |
  | `_NET_WM_STRUT_PARTIAL`, sinon `_NET_WM_STRUT` : la place que chaque barre réserve | avec plusieurs écrans |

  `_NET_WORKAREA` est fausse avec plusieurs écrans : un gestionnaire y écrit l'union, un autre la partie commune (S11). Une barre entre deux écrans se compte depuis le bord du bureau. Elle traverse donc l'écran d'avant, qui garde sa zone.
- **L8. Les moments de lecture sont ceux de la précision 16.** Une barre neuve se voit donc à l'ouverture suivante. La liste qui l'a fait lire est alors replacée. Une connexion au serveur X11 est gardée pour cela ; elle ne réveille rien. `t3dd_platform` en garde une autre, pour toutes ses questions (L3 et le menu de la fenêtre).
- **L9. « Un autre programme en usage » veut dire : aucune de nos fenêtres n'a le clavier.** Une boîte du bureau (portail, `zenity`) est aussi un autre programme : `system_ui.app_activation_changed` le dit donc. Un gestionnaire qui prend le clavier plus de `focus_settle_ms` ferme les listes.
- **L10. Un clic ou la molette hors de nos fenêtres ne se voient pas.** La liste se ferme alors par la perte du clavier. Il n'y a pas de capture du pointeur (14.5). Un clic sur le bureau vide ferme donc la liste seulement si le gestionnaire retire le clavier.
- **L11. Le fait `platform.appearance.scrollbars` se lit par le portail** (14.6 ; 2026-12-31) : `org.gnome.desktop.interface`, `overlay-scrolling`. Chaque changement est suivi, sans retour dans le programme. Il est absent sur un bureau sans cette clé. `system_ui.desktop.get` le dit aussi (`bars_hide`).
- **L12. Une fenêtre de la réserve garde son genre de création** (`PopupMenu`), même reprise pour une bulle. Le gestionnaire ne le lit pas ; un compositeur peut y choisir une ombre.

**Sous Wayland, la surface n'est pas une fenêtre :**

- **L13. `system_ui.popup.create` refuse par `system_ui.unavailable`.** Le refus dit quoi faire : dessiner la liste à l'intérieur de la fenêtre, sans dépasser son bord (choix 2).
- **L14. L'interface le sait avant de demander.** En Rust : `SystemUi::popup_inside_window()`. Par commande : `system_ui.status` donne `"popup":"inside_window"`. La valeur vaut `system` là où la surface est une fenêtre.
- **L15. La session se connaît quand la boucle des fenêtres tourne.** Avant, `system_ui.status` dit `system`. Une surface demandée à ce moment sous Wayland se ferme, avec la cause 8.
- **L16. Le dessin dans la fenêtre est la spec 358**, avec son placement : la liste se retourne ou défile.

**Ce que cela débloque :**

- **Spec 404, menus de Linux** : sous X11, le menu du clic droit et celui de l'application ont leur petite fenêtre : `system_ui.popup.create`. Sous Wayland, ils suivent le choix 2 s'il leur est étendu. Le choix 2 nomme la liste et le sélecteur de couleur seulement.
- **Spec 405, alertes de Linux** : une surface ne convient pas. Une alerte prend le clavier et a un en-tête : elle est une fenêtre `Dialog`, sous X11 et sous Wayland. Une alerte ouverte ferme déjà les surfaces.

## Dossier de l'`unsafe` des surfaces de Windows

1. **Recherche, le 2026-12-26.** Mots cherchés : « change owner window SetWindowLongPtr GWLP_HWNDPARENT », « winsafe SetWindowSubclass WM_MOUSEACTIVATE », « Rust winit no activate owner window ». Sources : liste plus bas.
2. **Pourquoi winit 0.30.13 ne suffit pas** (source lue) :

   | Besoin | Ce que fait winit |
   |--------|-------------------|
   | Changer de propriétaire | Seulement à la création (`with_owner_window`). Faire une fenêtre à chaque ouverture ferait perdre la réserve. |
   | Ne pas activer au clic | Aucun réglage. winit ne traite pas `WM_MOUSEACTIVATE`. Il récrit les styles à chaque changement : un style `WS_EX_NOACTIVATE` posé par nous serait perdu. |
   | Rendre le clavier après coup | `focus_window` simule la touche Alt, que l'interface verrait. |
   | Zone de travail | Aucune fonction. |
   | Programme en usage | Aucune fonction. |

3. **Les autres voies** :

   | Voie | Ce qui l'écarte |
   |------|-----------------|
   | `winsafe` | Paquet neuf, non accordé. `SetWindowLongPtr` et `SetWindowSubclass` y sont aussi `unsafe`. |
   | Projections sûres de `windows` | Aucune ne change le propriétaire d'une fenêtre qu'elles n'ont pas faite. Elles servent pour les barres de défilement (W9). |
   | `windows` 0.62.2, déjà dans le dépôt | Chaque appel de Win32 y est `unsafe`. C'est la voie prise. |

4. **Les appels**, dans `crates/t3dd_win32_bridge/src/raised_window.rs`, un par bloc :

   | Appel | Ce qui le rend juste |
   |-------|-----------------------|
   | `GetWindow` (`GW_OWNER`) | Windows contrôle le numéro de la fenêtre, et rend un numéro. |
   | `SetWindowLongPtrW` (`GWLP_HWNDPARENT`) | Les deux fenêtres vivent : leurs poignées sont prêtées pour tout l'appel. Cette place tient un numéro de fenêtre, jamais une adresse. Le propriétaire se relit après. |
   | `SetWindowPos` (`HWND_TOP`) | La fenêtre vit. L'appel prend des nombres seulement. |
   | `SetWindowSubclass`, `DefSubclassProc`, `RemoveWindowSubclass` | La procédure est une fonction du programme, sans donnée. Windows refuse une fenêtre d'un autre fil. La procédure s'ôte au dernier message de la fenêtre. Elle répond par un nombre à `WM_MOUSEACTIVATE`, à `WM_POINTERACTIVATE` et au retour de `WM_SHOWWINDOW` (`SW_PARENTOPENING`). |
   | `GetWindowLongPtrW` (`GWL_EXSTYLE`), `SetLayeredWindowAttributes` | La fenêtre vit. Les appels prennent des nombres seulement. |
   | `MonitorFromPoint`, `GetMonitorInfoW` | Windows contrôle le numéro de l'écran. La structure dit sa taille et vit pendant l'appel. |
   | `GetForegroundWindow`, `GetWindowThreadProcessId`, `GetCurrentProcessId` | Windows contrôle le numéro. Le nombre rendu vit pendant l'appel. |

   Pour les essais seuls (`test_support.rs`) : `GetWindow` (`GW_HWNDPREV`, `GW_OWNER`), `IsWindowVisible` et `GetLayeredWindowAttributes` lisent la surface montrée. `SendInput` tourne aussi la molette. `SetWindowPos` (`HWND_TOPMOST`, puis `HWND_NOTOPMOST`) découvre la fenêtre de l'essai. Windows contrôle chaque numéro de fenêtre.

## Sources (macOS, API publiques seulement)

Les signatures ont été lues le 2026-12-24 dans les paquets `objc2-app-kit` 0.3.2 et `winit` du dépôt. Les pages d'Apple qui les décrivent :

1. La zone de travail : [`visibleFrame`](https://developer.apple.com/documentation/appkit/nsscreen/visibleframe).
2. Les barres de défilement : [`preferredScrollerStyle`](https://developer.apple.com/documentation/appkit/nsscroller/preferredscrollerstyle).
3. Le programme en usage : [`isActive`](https://developer.apple.com/documentation/appkit/nsapplication/isactive).

## Sources (Windows ; lues le 2026-12-26)

- S1. [`SetWindowLongPtrW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptrw) : « GWLP_HWNDPARENT is used to change the owner of a top-level window, not the parent of a child window ».
- S2. [Fenêtres possédées et fenêtres en couches](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features) : « An owned window is always above its owner in the z-order » ; une fenêtre en couches ne se voit pas avant `SetLayeredWindowAttributes`.
- S3. [`WM_MOUSEACTIVATE`](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mouseactivate) : `MA_NOACTIVATE`, « Does not activate the window, and does not discard the mouse message ».
- S3 bis. [`WM_POINTERACTIVATE`](https://learn.microsoft.com/en-us/windows/win32/inputmsg/wm-pointeractivate) : `PA_NOACTIVATE`. [`WM_SHOWWINDOW`](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-showwindow) : `SW_PARENTOPENING`, et `DefWindowProc` montre ou cache la fenêtre.
- S4. [`SetWindowPos`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos).
- S5. [`MONITORINFO`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-monitorinfo) : `rcWork`, la zone de travail, en coordonnées du bureau.
- S6. [`GetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow) : la réponse peut être vide pendant un changement ; le programme se lit alors hors d'usage.
- S7. [`UISettings.AutoHideScrollBars`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.autohidescrollbars) : Windows 10, version 1903.
- S8. [`winsafe`](https://docs.rs/winsafe/latest/winsafe/struct.HWND.html) ; les sources locales de `winit` 0.30.13 et de `windows` 0.62.2.

## Recherche et sources (Linux ; lues le 2026-12-26)

Mots cherchés : « _NET_WORKAREA multiple monitors struts per monitor popup placement X11 », « Xlib override_redirect window stacking popup menu ICCCM transient focus ».

- S9. [EWMH 1.5](https://specifications.freedesktop.org/wm-spec/latest-single/), §8.2 : pour une fenêtre `override_redirect` ouverte au nom d'une autre, « the Client SHOULD set WM_TRANSIENT_FOR ». §3.9 : `_NET_WORKAREA`, un rectangle par bureau virtuel, sans mot sur les écrans. `_NET_WM_STRUT_PARTIAL` : douze nombres, comptés depuis le bord du bureau entier, pas de l'écran.
- S10. [ICCCM](https://x.org/releases/X11R7.6/doc/xorg-docs/specs/ICCCM/icccm.html), « Pop-up Windows » : la personne ne peut ni déplacer, ni ranger, ni donner le clavier à une fenêtre `override_redirect`, « since the window manager is not managing them ». « Window Move » : le gestionnaire envoie l'avis de déplacement que winit attend (L6).
- S11. [`openbox/screen.c`](https://github.com/danakj/openbox/blob/master/openbox/screen.c) : `_NET_WORKAREA` y reçoit l'union de tous les écrans. [Xfce, 2009](https://mail.xfce.org/pipermail/xfce4-dev/2009-August/027270.html) : le même défaut. [Wine, 2020](https://list.winehq.org/archives/list/wine-devel@list.winehq.org/thread/G65KUNS7SNST3FEJN2UXMAMQS4AXYELX) : « a single rectangle as intersected work areas of all monitors ».
- S12. [`gdkscreen-x11.c`](https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gdk/x11/gdkscreen-x11.c) : `_GTK_WORKAREAS_D<n>`, une zone par écran. Lu pour le format seulement. [EWMH, 2018](https://mail.gnome.org/archives/wm-spec-list/2018-December/msg00000.html) : une proposition de zones par écran, non retenue.
- S13. [`winit`](https://crates.io/crates/winit) : 0.30.13 est la dernière version stable ; 0.31.0-beta.5 date du 2026-12-08.

Ce que winit 0.30.13 donne déjà sous X11, et ce que `x11rb` ajoute sans `unsafe` (sources du paquet lues) :

| Besoin | winit | `x11rb` 0.13.2, déjà dans le dépôt |
|--------|-------|-----------------------------------|
| Fenêtre sans gestion, son genre | oui, à la création | inutile |
| Pointeur qui traverse la bulle, molette, clic dans nos fenêtres | oui | inutile |
| Montrer sans donner le clavier | oui | inutile |
| Lier à sa fenêtre | non | `WM_TRANSIENT_FOR` |
| Ranger dans la pile | `set_window_level` passe par le gestionnaire : sans effet ici | `ConfigureWindow` |
| Dire la place après un déplacement | seulement l'avis du gestionnaire | inutile : `outer_position` demande au serveur |
| Zone de travail | non | les propriétés de L7 |
| Échelle d'un écran | oui, par écran | inutile |

Aucune dépendance neuve dans le dépôt : `x11rb` devient une dépendance de `t3dd_system_ui` sous Linux, à la version que `t3dd_platform` emploie.

## Attend

- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les menus du clic droit, les alertes, les bulles et les boutons.
- Question 13, répondue le 2026-12-24 : « Icône à gauche (Recommandé) ». Elle ne retient rien ici.
- **Linux, le dessin dans la fenêtre sous Wayland** : spec 358 (L16).
- **Linux, les barres de défilement** : la lecture du choix par le portail (L11).
- **Linux, l'échelle d'une surface dans `window.list`** : winit garde celle de la création quand la surface change d'écran. L'interface dessine à l'échelle de la réponse, qui est juste.
- **Deux écrans réels d'échelles différentes** : essai non fait. La machine de GitHub n'a qu'un écran. Seuls des essais simulés couvrent ce cas. Il se fait à la main avec la spec 358, quand l'éditeur ouvre ces listes.

## Rapport

**Suite du 2026-12-31** : la barre de défilement lue par le portail (L11). `what_the_desktop_says_is_read_or_left_out` est vu rouge sous Linux (52967550040).

### macOS

La part macOS est faite. Relecture complète et conformité faites le 2026-12-24, chacune par un agent neuf.

- **Contrôles** : 51623539675 (macOS et Linux verts), 51639161762 (Windows et Linux verts).
- **Fautes vues rouges** : 51623548211. Treize fautes rouges sans fenêtre, trois rouges avec de vraies fenêtres sous macOS.
- **Vraie fenêtre sous macOS** : `window_popup` vert six fois sur six, dans le même passage.
- **Défaut corrigé après la fusion** : une fenêtre refusée relançait la réserve, qui la redemandait à chaque tour, sans fin (précision 24). Essais : `a_window_refused_is_not_asked_again_until_the_next_surface` ; `a_window_the_editor_did_not_open_is_refused`, pour le refus de l'éditeur.
- **Défauts corrigés à la relecture** : la réserve restait vide quand la fenêtre sous elle se fermait, réduite ou non. Essai : `the_pool_is_made_again_when_the_window_under_it_closes`. Un réglage changé pendant un tour de la boucle pouvait se perdre : corrigé sans essai, car aucun essai ne reproduit cet instant. Quatre fautes de plus vues rouges, sur la machine de travail.
- **Essai sur un vrai écran**, le 2026-12-27 (macOS, tête `34863c4ae`) : `window_popup` vert trois fois sur trois.
- **Reste** : le banc B11, l'essai sur deux écrans, le dessin dans les surfaces (spec 358).

### Windows

La part Windows est écrite le 2026-12-26. Relecture complète faite le même jour, par un agent neuf.

- **Conformité** : faite le 2026-12-26. La part est prête à fusionner. Aucun écart bloquant ni majeur ; sept écarts mineurs corrigés.
- **Contrôles verts**, sur le commit `ddf325bb6` : 52009628935 (macOS, Linux) et 52009628954 (Windows, avec de vraies fenêtres).
- **Faute de W15 vue rouge**, comme voulu : 52002383170.

- **Vraies fenêtres sous Windows** : `window_popup`, sur la machine de GitHub, vert quand il est lancé seul (51925899409, 51927175507), puis quatre fois sur quatre après les autres essais, dans la commande du contrôle (51941839450). La main du système clique, tourne la molette et change de programme.
- **Fautes vues rouges sur de vraies fenêtres** (mêmes passages, branche effacée) : propriétaire non changé ; surface laissée derrière sa fenêtre ; clic qui active ; opacité non dite ; zone de travail prise pour l'écran entier ; programme en usage mal lu ; pointeur arrêté par la bulle.
- **Fautes vues rouges sans fenêtre**, sur la machine de travail : taille lue en points ; place du propriétaire lue en points ; molette donnée au propriétaire ; surface non adoptée ; zone de travail non lue ; changement de propriétaire non demandé ; nombre de fils faux ; taille absente de la réserve.
- **Défauts corrigés à la relecture** : une surface fermée revenait à l'écran, vide, quand la personne rendait sa fenêtre réduite (W13, vu rouge sur une vraie fenêtre, 52001268059) ; un bouton dans la barre des tâches pour chaque surface (W14) ; une surface remontrée à une mauvaise taille sur un écran d'une autre échelle (W15).
- **Fautes de la relecture vues rouges** : le même passage pour la place d'une liste fermée et le nombre de fils.
- **Défaut de l'essai corrigé** : l'essai du propriétaire lisait la table du moteur. Il restait vert avec sa faute. Il lit maintenant la fenêtre de Windows.
- **Clavier de l'essai** : le terminal de la machine de GitHub couvre presque tout l'écran. Quand les essais se suivent dans une seule commande, Windows ouvre la fenêtre de `window_popup` derrière lui et refuse de la mettre devant (passages 51927965860 et 51935182208, rouges). L'essai découvre donc sa fenêtre, puis y clique, comme une personne. Un clic seul ne suffit pas : il tombe sur le terminal.
- **Non fait** : deux écrans d'échelles différentes sur du vrai matériel ; le dessin dans une bulle, qui reste à la spec 358 ; le banc B11 ; la molette que Windows donne à la fenêtre du clavier, essayée sur un double seulement ; le doigt et le stylet, sans essai ; la barre des tâches, non regardée.

### Linux

La part Linux est écrite le 2026-12-26. Relecture complète faite le 2026-12-27, par un agent neuf. Elle attend la conformité, par un autre agent neuf.

- **Vraies fenêtres sous X11** : `window_popup`, sur la machine de GitHub, avec les gestionnaires `xfwm4` et `openbox`. La main du serveur X11 clique, tourne la molette et change de programme. Une barre et un autre programme sont joués par l'essai.
- **Refus sous Wayland** : le même essai, dans `sway` sans écran. Il lit le refus et `inside_window`, en Rust et par les commandes.
- **Contrôles verts** : 52025296401 (Linux, avant la relecture) ; après la relecture, sur le commit `ccc9e30a8`, 52061330398 (macOS, et Linux avec de vraies fenêtres) et 52061330495 (Windows, avec de vraies fenêtres).
- **Fautes vues rouges sur de vraies fenêtres**, sous les deux gestionnaires (52024564473, branche effacée), chacune avec son propre message : lien avec la fenêtre non écrit ; surface laissée devant l'autre programme ; surface rangée sous sa fenêtre ; surface non remontée au retour ; place non dite ; zone de travail non lue ; programme toujours dit en usage ; pointeur arrêté par la bulle ; surface confiée au gestionnaire.
- **Fautes vues rouges sans fenêtre** (52019827267) : zone d'un écran seul non lue ; cette zone prise avec plusieurs écrans ; dernier pixel d'une barre oublié ; écran vidé par la barre du voisin ; zones par écran non lues ; rectangles qui se touchent dits communs. Même passage, sous `sway` : Wayland dit servi.
- **Défauts de l'essai corrigés** : il ouvrait sa fenêtre avant que le gestionnaire soit prêt, et une surface avant que sa fenêtre ait le clavier (52022925162, rouge sans faute). Il attend maintenant l'un et l'autre.
- **Un échec non expliqué** : une fois, sous `openbox`, la fenêtre a perdu le clavier pendant qu'une surface revenait (52027363578 : un rouge sur seize départs à froid). Quatre-vingt-dix départs de plus sont verts (52028659316). La cause n'est pas trouvée. L'essai dit maintenant si la surface a pris le clavier, ou si la fenêtre l'a seulement perdu. La relecture a rejoué ce seul moment 1050 fois sous `openbox`, avec chaque avis du serveur écrit : aucun rouge (52057421498). Dans les trois traces gardées, montrer la surface ne produit aucun avis de clavier. Le code du moteur ne demande le clavier que si une surface l'a pris. winit dit toute perte, même celle d'un instant, quand un autre programme saisit le clavier. Une perte plus courte que `focus_settle_ms` ne ferme aucune surface.
- **Défaut trouvé à la relecture, corrigé depuis** (demande 418, L5 bis) : une surface `stays_open` au-dessus d'une palette passait derrière la fenêtre principale quand la personne partait. Le gestionnaire descendait la palette après le rangement du moteur.
- **Attentes réduites à la relecture** : les demandes de rangement partent ensemble, comme la lecture des barres de tous les programmes. Gain non mesuré.
- **Non fait** : deux vrais écrans, d'échelles différentes ou non (le serveur de l'essai n'en a qu'un ; les zones de plusieurs écrans sont essayées sans fenêtre) ; un compositeur de bureau courant, sous X11 ou Wayland ; une personne devant un vrai bureau Linux ; le doigt et le stylet.
