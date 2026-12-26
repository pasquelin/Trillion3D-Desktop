# 407 — `fenetre-surfaces`

- **Famille** : P2
- **État** : EN COURS. La part macOS est faite (fusionnée le 2026-12-24). La part Windows est écrite le 2026-12-26, relecture à faire. La part Linux reste due (question 16, répondue).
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

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

Une « surface » est une petite fenêtre sans cadre, au-dessus d'une fenêtre de l'interface : une liste, un sélecteur de couleur ou une bulle.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | La demande, la place rendue et les neuf causes de fermeture utiles hors de Wayland. `place_raised` est la seule fonction qui place une surface. |
| 14.5 | macOS et Windows : la surface sort d'une réserve unique de fenêtres cachées. Le clavier reste à la fenêtre propriétaire. Les règles de fermeture sont celles de 14.5. |
| 14.6 | Le fait `platform.appearance.scrollbars` ; les événements `system_ui.app_activation_changed` et `system_ui.os_box_opened`. |
| 14.8 | Commandes `system_ui.popup.create`, `.set`, `.destroy` et `.list` ; leurs trois événements ; les réglages `system_ui.popup.*` ; `system_ui.status` dit le chemin pris et l'état de la réserve. |

**Limite avec `fenetre-bulles-systeme`** (spec 408, ligne 410 du plan). Ce lot-ci sert la bulle **dessinée par l'interface**, dans une fenêtre de la réserve qui laisse passer le pointeur. La spec 408 garde la bulle **dessinée par le système**, sa capacité `[tooltip]` et le défaut de `editor.tooltip.host`. Ce lot-ci ne touche à aucun des trois.

**Fichiers** : `crates/t3dd_platform/src/raised.rs`, et les demandes neuves de `client.rs`, `pump.rs`, `header.rs`, `winit_backend.rs` ; `crates/t3dd_metal_bridge/src/system_sheet.rs` (F39) ; `crates/t3dd_win32_bridge/src/raised_window.rs` ; `crates/t3dd_system_ui/` (`src/popup.rs`, `src/popup_commands.rs`, `src/shell/popup/`) ; `crates/t3dd_settings/src/fact.rs` ; `crates/t3dd_editor/src/engine_settings.rs` ; `docs/help/en/gpu-and-display/system-popups.md` ; `tools/crates.tsv` et la carte des crates.

**Dépend de** : `fenetre-en-tete` (spec 403) ; `fenetre-alertes-notifications` (spec 405) et `fenetre-boites-fichiers` (spec 406), dont une boîte ferme les surfaces.

**Essais nommés** (14.12) : `popup_flips_at_the_work_area_edge`, `popup_takes_the_scale_of_its_display`, `popup_from_pool_allocates_nothing`, `hidden_pool_costs_no_wake`, `hidden_pool_releases_its_surface_after_keep`, `reclaimed_window_is_said_to_the_interface`.

## Critère de fin

1. Sous macOS et sous Windows, une surface s'ouvre au-dessus de sa fenêtre, entière dans la zone de travail de son écran.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien. La réserve ne demande qu'un réveil, au bout de `keep_ms`.
4. Aucun `unsafe` neuf sous macOS. Sous Windows, chaque `unsafe` neuf est dans `t3dd_win32_bridge`, et son dossier est ici.
5. Sous Linux, tout compile. Le service refuse par `system_ui.unavailable`, avec sa raison.
6. Le banc B11 (14.12) se passe sur la machine de mesure, quand l'interface dessine dans ces fenêtres (spec 358, `editeur-services-systeme`).

## Précisions écrites par ce lot

1. **Les contrats vivent dans `t3dd_system_ui`**, comme ceux des alertes. `place_raised` vit dans `t3dd_platform`, comme 14.1 le demande.
2. **Windows répondait `system_ui.unavailable`** jusqu'au 2026-12-26. La part Windows le sert (précisions W1 à W12). Linux répond encore `system_ui.unavailable`.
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
22. **`system_ui.popup.list` ne donne pas la taille des fenêtres en réserve**, et `system_ui.status` ne donne pas le nombre de fils. 14.8 les demandait. Fait le 2026-12-26, sur chaque système servi (précision W11).
23. **Les enregistrements `SystemUiAnswer`, `RaisedPlaced` et `RaisedClosed` de 14.1 n'existent pas** : les événements du service les remplacent.
24. **La réserve demande les fenêtres qui lui manquent à quatre moments, une fois à chacun** : une surface s'ouvre, une fenêtre du programme se montre, une fenêtre du programme se ferme, un réglage du module change. Le refus d'une fenêtre ne relance jamais la réserve.
25. **L'éditeur refuse encore toute surface de ce service** : il ne prête que ses propres fenêtres. La surface se ferme aussitôt, avec la cause 8 (sa fenêtre a disparu). La spec 358 ouvre ce passage.

### La part Windows

- **W1. Mêmes commandes, réponses, événements et réglages que sous macOS.** Le code des surfaces est commun. Un petit fichier par système dit seulement ce que le système sait (`shell/popup/appkit.rs`, `shell/popup/win32.rs`).
- **W2. Windows compte le bureau en pixels, macOS en points.** Chaque fenêtre et chaque écran dit combien de ses pixels fait une unité du bureau. Une liste qui passe sur un écran d'une autre échelle garde sa taille pour l'œil.
- **W3. La fenêtre de la réserve change de propriétaire** juste avant de se montrer. Windows la ferme et la réduit alors avec sa nouvelle fenêtre, et plus avec la première. Si Windows refuse, elle reste à la première.
- **W4. La surface se montre devant toutes les fenêtres ordinaires**, comme un menu du système. Aucune fenêtre ne prend le clavier, et la fenêtre propriétaire ne change pas de rang.
- **W5. Un clic dans la surface ne lui donne jamais le clavier.** Sous macOS elle le prend, puis le service le rend (précision 13). Sous Windows elle ne le prend pas du tout.
- **W6. winit montre la surface.** Une fenêtre faite sans activation n'est jamais activée quand winit la montre. Aucun appel à nous n'est utile ici.
- **W7. La bulle laisse passer le pointeur** par winit (`set_cursor_hittest`). Windows ne montre pas une telle fenêtre avant de connaître son opacité : la frontière la dit opaque. Le dessin dans cette fenêtre se contrôle avec la spec 358.
- **W8. La molette reste à la surface qui est sous le pointeur**, même si Windows la donne à la fenêtre qui a le clavier. La personne règle cela dans Windows. Le service suit donc le pointeur, sur tous les systèmes.
- **W9. Le fait des barres de défilement** se lit par `UISettings.AutoHideScrollBars`, sans `unsafe`, aux moments de la précision 15. Il est absent avant Windows 10 version 1903.
- **W10. Un clic sur la barre de titre du système ne ferme pas la surface.** winit ne dit pas ce clic, comme sous macOS. La surface se ferme dès que la fenêtre bouge. Un en-tête à nous dit ce clic : la surface se ferme aussitôt.
- **W11. `system_ui.popup.list` donne `size_px` pour chaque fenêtre en réserve**, et `system_ui.status` donne `popup_pool_threads`. Ce nombre compte les fenêtres cachées qui tiennent encore une surface : chacune garde un fil de présentation endormi. Il tombe à zéro après `keep_ms`. La liste ne donne pas l'écran d'une fenêtre cachée : elle n'est sur aucun.
- **W12. Une surface refusée ou perdue se dit comme sous macOS** (précisions 24 et 25).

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
   | `SetWindowSubclass`, `DefSubclassProc`, `RemoveWindowSubclass` | La procédure est une fonction du programme, sans donnée. Windows refuse une fenêtre d'un autre fil. La procédure s'ôte au dernier message de la fenêtre. |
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

- W1. [`SetWindowLongPtrW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptrw) : « GWLP_HWNDPARENT is used to change the owner of a top-level window, not the parent of a child window ».
- W2. [Fenêtres possédées et fenêtres en couches](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features) : « An owned window is always above its owner in the z-order » ; une fenêtre en couches ne se voit pas avant `SetLayeredWindowAttributes`.
- W3. [`WM_MOUSEACTIVATE`](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mouseactivate) : `MA_NOACTIVATE`, « Does not activate the window, and does not discard the mouse message ».
- W4. [`SetWindowPos`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos).
- W5. [`MONITORINFO`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-monitorinfo) : `rcWork`, la zone de travail, en coordonnées du bureau.
- W6. [`GetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow) : la réponse peut être vide pendant un changement ; le programme se lit alors hors d'usage.
- W7. [`UISettings.AutoHideScrollBars`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.autohidescrollbars) : Windows 10, version 1903.
- W8. [`winsafe`](https://docs.rs/winsafe/latest/winsafe/struct.HWND.html) ; les sources locales de `winit` 0.30.13 et de `windows` 0.62.2.

## Attend

- **Windows** : la ligne de `t3dd_win32_bridge` dans `tools/frontieres-autorisees.txt`, que l'agent qui conduit écrit ; puis la relecture complète et la conformité.
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les menus du clic droit, les alertes, les bulles et les boutons.
- Question 13, répondue le 2026-12-24 : « Icône à gauche (Recommandé) ». Elle ne retient rien ici.
- Question 16, répondue le 2026-12-26 : « Dans la fenêtre (Recommandé) ». La réponse vaut pour Wayland.
  - Nous dessinons la liste et le sélecteur de couleur à l'intérieur de la fenêtre. Ils ne dépassent pas son bord : ils se retournent ou défilent.
  - Nous passerons aux petites fenêtres natives quand winit 0.31 sera stable (0.31.0-beta.5 le 2026-12-08).
  - La part Linux reste due.

- **Deux écrans réels d'échelles différentes** : essai non fait. La machine de GitHub n'a qu'un écran. Seuls des essais simulés couvrent ce cas. Il se fait à la main avec la spec 358, quand l'éditeur ouvre ces listes.

## Rapport

### macOS

La part macOS est faite. Relecture complète et conformité faites le 2026-12-24, chacune par un agent neuf.

- **Contrôles** : 51623539675 (macOS et Linux verts), 51639161762 (Windows et Linux verts).
- **Fautes vues rouges** : 51623548211. Treize fautes rouges sans fenêtre, trois rouges avec de vraies fenêtres sous macOS.
- **Vraie fenêtre sous macOS** : `window_popup` vert six fois sur six, dans le même passage.
- **Défaut corrigé après la fusion** : une fenêtre refusée relançait la réserve, qui la redemandait à chaque tour, sans fin (précision 24). Essais : `a_window_refused_is_not_asked_again_until_the_next_surface` ; `a_window_the_editor_did_not_open_is_refused`, pour le refus de l'éditeur.
- **Défauts corrigés à la relecture** : la réserve restait vide quand la fenêtre sous elle se fermait, réduite ou non. Essai : `the_pool_is_made_again_when_the_window_under_it_closes`. Un réglage changé pendant un tour de la boucle pouvait se perdre : corrigé sans essai, car aucun essai ne reproduit cet instant. Quatre fautes de plus vues rouges, sur la machine de travail.
- **Reste** : Linux, le banc B11, l'essai sur deux écrans, le dessin dans les surfaces (spec 358).

### Windows

La part Windows est écrite le 2026-12-26. Relecture complète et conformité à faire.

- **Vraies fenêtres sous Windows** : `window_popup`, sur la machine de GitHub, vert quand il est lancé seul (51925899409, 51927175507), puis quatre fois sur quatre après les autres essais, dans la commande du contrôle (51941839450). La main du système clique, tourne la molette et change de programme.
- **Fautes vues rouges sur de vraies fenêtres** (mêmes passages, branche effacée) : propriétaire non changé ; surface laissée derrière sa fenêtre ; clic qui active ; opacité non dite ; zone de travail prise pour l'écran entier ; programme en usage mal lu ; pointeur arrêté par la bulle.
- **Fautes vues rouges sans fenêtre**, sur la machine de travail : taille lue en points ; place du propriétaire lue en points ; molette donnée au propriétaire ; surface non adoptée ; zone de travail non lue ; changement de propriétaire non demandé ; nombre de fils faux ; taille absente de la réserve.
- **Défaut de l'essai corrigé** : l'essai du propriétaire lisait la table du moteur. Il restait vert avec sa faute. Il lit maintenant la fenêtre de Windows.
- **Clavier de l'essai** : le terminal de la machine de GitHub couvre presque tout l'écran. Quand les essais se suivent dans une seule commande, Windows ouvre la fenêtre de `window_popup` derrière lui et refuse de la mettre devant (passages 51927965860 et 51935182208, rouges). L'essai découvre donc sa fenêtre, puis y clique, comme une personne. Un clic seul ne suffit pas : il tombe sur le terminal.
- **Non fait** : deux écrans d'échelles différentes sur du vrai matériel ; le dessin dans une bulle, qui reste à la spec 358 ; le banc B11 ; la molette que Windows donne à la fenêtre du clavier, essayée sur un double seulement.
