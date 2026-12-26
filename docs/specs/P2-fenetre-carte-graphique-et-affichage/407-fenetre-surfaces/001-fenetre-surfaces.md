# 407 — `fenetre-surfaces`

- **Famille** : P2
- **État** : EN COURS. La part macOS est faite (fusionnée le 2026-12-24). Les parts Windows et Linux ne sont pas faites.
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
| 14.5 | macOS : la surface sort d'une réserve unique de fenêtres cachées. Le clavier reste à la fenêtre propriétaire. Les règles de fermeture sont celles de 14.5. |
| 14.6 | Le fait `platform.appearance.scrollbars` ; les événements `system_ui.app_activation_changed` et `system_ui.os_box_opened`. |
| 14.8 | Commandes `system_ui.popup.create`, `.set`, `.destroy` et `.list` ; leurs trois événements ; les réglages `system_ui.popup.*` ; `system_ui.status` dit le chemin pris et l'état de la réserve. |

**Limite avec `fenetre-bulles-systeme`** (spec 408, ligne 410 du plan). Ce lot-ci sert la bulle **dessinée par l'interface**, dans une fenêtre de la réserve qui laisse passer le pointeur. La spec 408 garde la bulle **dessinée par le système**, sa capacité `[tooltip]` et le défaut de `editor.tooltip.host`. Ce lot-ci ne touche à aucun des trois.

**Fichiers** : `crates/t3dd_platform/src/raised.rs`, et les demandes neuves de `client.rs`, `pump.rs`, `header.rs`, `winit_backend.rs` ; `crates/t3dd_metal_bridge/src/system_sheet.rs` (F39) ; `crates/t3dd_system_ui/` (`src/popup.rs`, `src/popup_commands.rs`, `src/shell/popup/`) ; `crates/t3dd_settings/src/fact.rs` ; `crates/t3dd_editor/src/engine_settings.rs` ; `docs/help/en/gpu-and-display/system-popups.md` ; `tools/crates.tsv` et la carte des crates.

**Dépend de** : `fenetre-en-tete` (spec 403) ; `fenetre-alertes-notifications` (spec 405) et `fenetre-boites-fichiers` (spec 406), dont une boîte ferme les surfaces.

**Essais nommés** (14.12) : `popup_flips_at_the_work_area_edge`, `popup_takes_the_scale_of_its_display`, `popup_from_pool_allocates_nothing`, `hidden_pool_costs_no_wake`, `hidden_pool_releases_its_surface_after_keep`, `reclaimed_window_is_said_to_the_interface`.

## Critère de fin

1. Sous macOS, une surface s'ouvre au-dessus de sa fenêtre, entière dans la zone de travail de son écran.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien. La réserve ne demande qu'un réveil, au bout de `keep_ms`.
4. Aucun `unsafe` neuf.
5. Sous Windows et Linux, tout compile. Le service refuse par `system_ui.unavailable`, avec sa raison.
6. Le banc B11 (14.12) se passe sur la machine de mesure, quand l'interface dessine dans ces fenêtres (spec 358, `editeur-services-systeme`).

## Précisions écrites par ce lot

1. **Les contrats vivent dans `t3dd_system_ui`**, comme ceux des alertes. `place_raised` vit dans `t3dd_platform`, comme 14.1 le demande.
2. **Windows répond `system_ui.unavailable`**, aujourd'hui seulement, comme les services voisins. La ligne du fil principal n'y est pas encore écrite. Changer le propriétaire d'une fenêtre y demande aussi un `unsafe`.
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
22. **`system_ui.popup.list` ne donne pas la taille des fenêtres en réserve**, et `system_ui.status` ne donne pas le nombre de fils. 14.8 les demandait : la part Windows et Linux les ajoute, ou dit pourquoi non.
23. **Les enregistrements `SystemUiAnswer`, `RaisedPlaced` et `RaisedClosed` de 14.1 n'existent pas** : les événements du service les remplacent.
24. **La réserve demande les fenêtres qui lui manquent à quatre moments, une fois à chacun** : une surface s'ouvre, une fenêtre du programme se montre, une fenêtre du programme se ferme, un réglage du module change. Le refus d'une fenêtre ne relance jamais la réserve.
25. **L'éditeur refuse encore toute surface de ce service** : il ne prête que ses propres fenêtres. La surface se ferme aussitôt, avec la cause 8 (sa fenêtre a disparu). La spec 358 ouvre ce passage.

## Sources (macOS, API publiques seulement)

Les signatures ont été lues le 2026-12-24 dans les paquets `objc2-app-kit` 0.3.2 et `winit` du dépôt. Les pages d'Apple qui les décrivent :

1. La zone de travail : [`visibleFrame`](https://developer.apple.com/documentation/appkit/nsscreen/visibleframe).
2. Les barres de défilement : [`preferredScrollerStyle`](https://developer.apple.com/documentation/appkit/nsscroller/preferredscrollerstyle).
3. Le programme en usage : [`isActive`](https://developer.apple.com/documentation/appkit/nsapplication/isactive).

## Attend

- **Windows**, à écrire dans un lot suivant ; la question 12 est tranchée (boutons de Windows, spec 403) et ne retient plus rien ici. Il faut d'abord la ligne du fil principal, puis le dossier de l'`unsafe` pour le changement de propriétaire.
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les menus du clic droit, les alertes, les bulles et les boutons.
- Question 13, répondue le 2026-12-24 : « Icône à gauche (Recommandé) ». Elle ne retient rien ici.
- Question 16 (ouverte, Linux seulement) : sous Linux, avec Wayland, comment ouvrir les listes déroulantes et les petites fenêtres par-dessus le contenu ? Reportée (DEC-276) : à poser au mainteneur au départ de la part Linux. Rien de la part Linux ne se code avant sa réponse ; la part macOS et Windows n'en dépend pas.

- **Deux écrans réels d'échelles différentes** : essai non fait. La machine de GitHub n'a qu'un écran. Seuls des essais simulés couvrent ce cas. Il se fait à la main avec la spec 358, quand l'éditeur ouvre ces listes.

## Rapport

La part macOS est faite. Les parts Windows et Linux ne sont pas faites. Relecture complète et conformité faites le 2026-12-24, chacune par un agent neuf.

- **Contrôles** : 51623539675 (macOS et Linux verts), 51639161762 (Windows et Linux verts).
- **Fautes vues rouges** : 51623548211. Treize fautes rouges sans fenêtre, trois rouges avec de vraies fenêtres sous macOS.
- **Vraie fenêtre sous macOS** : `window_popup` vert six fois sur six, dans le même passage.
- **Défaut corrigé après la fusion** : une fenêtre refusée relançait la réserve, qui la redemandait à chaque tour, sans fin (précision 24). Essais : `a_window_refused_is_not_asked_again_until_the_next_surface` ; `a_window_the_editor_did_not_open_is_refused`, pour le refus de l'éditeur.
- **Défauts corrigés à la relecture** : la réserve restait vide quand la fenêtre sous elle se fermait, réduite ou non. Essai : `the_pool_is_made_again_when_the_window_under_it_closes`. Un réglage changé pendant un tour de la boucle pouvait se perdre : corrigé sans essai, car aucun essai ne reproduit cet instant. Quatre fautes de plus vues rouges, sur la machine de travail.
- **Reste** : Windows, Linux, le banc B11, l'essai sur deux écrans, le dessin dans les surfaces (spec 358).
