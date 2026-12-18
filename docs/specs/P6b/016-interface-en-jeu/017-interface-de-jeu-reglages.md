# interface-de-jeu — 9. Surface de commande … Dans l'éditeur (partie 2/2)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le type `couleur` est une couleur sRVBA écrite en
hexadécimal (demandé à `reglages.md` s'il manque, §13.5). « Charte » : la valeur de
`trillion3d-interface.md`, provenance Trillion3D (T3D-9), point de départ à juger par le mainteneur.
« À mesurer » : le banc nommé tranchera ; la valeur est l'hypothèse prise.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `ui.theme.active` | choix `dark`, `light`, `system`, `contrast_dark`, `contrast_light` | `dark` ; charte (thème de référence) ; `system` suit le fait d'apparence du système, demandé à `presentation.md` (§13.5) | — | — | utilisateur | immédiat (palette, tuiles) | — |
| `ui.theme.<thème>.color.<jeton>` (jetons : `chassis`, `panel`, `surface`, `elevated`, `border`, `viewport`, `viewport_line`, `monitor`, `mesh`, `scrim`, `scrim_deep`, `text`, `muted`, `accent_ink`, `accent`, `accent_content`, `accent_hover`, `accent_soft`, `accent_veil`, `danger`, `warning`, `success`, `info`, `create`, `create_hover`, `create_content`, `domain.<sorte>` pour les quinze sortes, `axis.x`, `axis.y`, `axis.z`, `selection_outline`, `drop_accept`, `drop_refuse`) | couleur | charte §2.1 à §2.5, une valeur par thème ; thèmes à fort contraste : à `editeur.md` ; les noms des jetons de couleur sont des mots courants du métier qui disent ce qu'ils colorent (le châssis, le panneau, la surface, ce qui est élevé), gardés pour leur sens ; un jeton de repli `image_missing` (§3.10) s'ajoute ; `scrim` et `scrim_deep` (les voiles) ne servent qu'à l'hôte `layer` d'un jeu, jamais dans l'éditeur (DEC-275, ligne 3 ; essai `no_scrim_in_editor`) | toute couleur ; les paires déclarées doivent tenir leur contraste (refus nommé sinon) | sRVBA | projet | immédiat (palette) | — |
| `ui.accent.custom` | couleur ou vide | vide : l'accent du thème | contraste du blanc dessus ≥ 4,5:1 après dérivation, sinon refus | sRVBA | utilisateur | immédiat | — |
| `ui.density.active` | choix `comfortable`, `compact` | `comfortable` ; charte §2.7 | — | — | utilisateur | étalé (mise en page des racines) | — |
| `ui.metric.<densité>.<gabarit>` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `header`, `tab`, `title_bar`, `rail`, `rail_button`, `rail_inset`, `row_stacked`, `row_filled`, `row_media`, `row_pad`, `slider_rail`, `slider_thumb`, `track_header`, `label_share_permille`, `label_max`) | entier | charte §2.7 (confort 28, 16, 20, 6, 12, 40, 40, 40, 48, 36, 14, 36, 44, 48, 4, 4, 14, 140, 300 ‰, 200 ; compact 24, 14, 18, 4, 8, 28, 32, 40, 42, 32, 14, 32, 38, 42, 4, 3, 12, 120, 300 ‰, 180) ; `title_bar` est la hauteur de **notre en-tête**, commune à toutes les fenêtres de l'éditeur (DEC-275, §3.15.6) | 0 à 1 024 | points (‰ pour la part) | projet | étalé | — |
| `ui.radius.small`, `ui.radius.middle`, `ui.radius.large` | entier | 4, 6, 10 ; charte §2.8 | 0 à 64 | points | projet | immédiat (dessin) | — |
| `ui.border.width` | entier | 1 ; charte §2.8 | 0 à 8 | points | projet | immédiat | — |
| `ui.shadow.furniture`, `ui.shadow.floating` | (décalage, flou, opacité) | (1, 2, 25 %), (8, 24, 55 %) ; charte §2.8 | décalage 0 à 64, flou 0 à 128, opacité 0 à 100 % | points, % | projet | immédiat | — |
| `ui.space.<pas>` (`hair`, `tight`, `snug`, `normal`, `roomy`, `wide`) et `ui.space.bar_margin` | entier | 2, 4, 6, 8, 10, 12 ; 8 ; charte §2.7 (l'échelle des écarts et des marges, la marge d'une barre) | 0 à 256 | points | projet | étalé (mise en page) | — |
| `ui.icon.size.<taille>` (`tiny`, `small`, `normal`, `large`, `huge`) | entier | 12, 14, 16, 22, 32 ; charte §2.9 | 6 à 256 | points | projet | étalé | — |
| `ui.overlay_bar.blur`, `ui.overlay_bar.opacity_permille`, `ui.overlay_bar.opacity_hover_permille` | entier | 8 ; 800 ; 900 ; charte §2.8 (les barres posées sur la vue) | 0 à 128 ; 0 à 1 000 ; 0 à 1 000 | points ; ‰ | projet | immédiat (composition) | — |
| `ui.motion.curve` | quatre flottants (courbe de Bézier cubique, points de contrôle) | 0,25 ; 0,1 ; 0,25 ; 1 ; la courbe d'adoucissement par défaut des pages web, que la charte §2.8 nomme `ease` (valeur de la norme CSS des transitions) | chaque coordonnée 0 à 1 en abscisse, −2 à 3 en ordonnée | — | projet | immédiat | — |
| `ui.type.<style>.size`, `.weight`, `.family`, `.case`, `.tracking_permille`, `.tabular` (styles `micro`, `mini`, `tiny`, `note`, `body`, `field`, `text`, `heading`, `section`, `group`, `block`, `value`, `readout` ; nos noms, la correspondance avec les noms de la charte (`xs`, `sm`, `base`, `lg`) se fait à l'export, DEC-060) | entier, entier, choix, choix, entier, booléen | charte §2.6 (9, 10, 11, 12, 13, 14, 16, 18 ; graisses 400, 500, 600 ; capitales des titres de section ; chiffres tabulaires des lectures) | taille 6 à 96 ; graisse 100 à 900 ; interlettrage −200 à 500 ‰ | points, ‰ d'em | projet | étalé (texte) | — |
| `ui.text.line_height_permille` | entier | 1 250 ; indice de l'interface de jeu de Trillion3D (origine non établie) ; à mesurer | 800 à 3 000 | ‰ de la taille | projet | étalé | — |
| `ui.motion.duration_ms` | entier | 120 ; charte §2.8 | 0 à 2 000 | ms | projet | immédiat | — |
| `ui.blend_space` | choix `srgb`, `linear` | `srgb` : le rendu à l'œil de l'éditeur web, que le mainteneur compare (DEC-081) ; question 7 | — | — | projet | immédiat (tuiles retracées) | — |
| `ui.tooltip.delay_ms`, `ui.tooltip.grace_ms` | entier | 1 000, 100 ; charte §4.14 | 0 à 10 000 ; 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.tooltip.offset`, `ui.tooltip.max_chars` | entier | 8 points, 42 caractères ; charte §4.14 | 0 à 64 ; 10 à 200 | points, caractères | projet | immédiat | — |
| `ui.pointer.drag_threshold_px` | entier | règle : le seuil de glisser du système quand il se lit, sinon 4 (charte, l'aperçu) | 0 à 64 | pixels physiques | utilisateur | immédiat | — |
| `ui.pointer.double_ms` | entier | règle : l'intervalle de double clic du système, sinon 500 | 100 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.pointer.long_press_ms` | entier | règle : celui du système (toucher), sinon 500 | 100 à 3 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_ms` | entier | règle : la cadence du système, sinon 530 ; 0 = fixe ; fixe si `ui_access.reduce_motion` | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_stop_ms` | entier | 10 000 ; raison : un champ focalisé laissé seul ne doit pas produire d'images sans fin (D16) | 0 à 600 000 (0 : jamais d'arrêt) | ms | projet | immédiat | — |
| `ui.scroll.wheel_lines` | entier | règle : le nombre de lignes du système par cran, sinon 3 | 1 à 100 | lignes | utilisateur | immédiat | — |
| `ui.scroll.inertia_half_life_ms`, `ui.scroll.inertia_min_speed` | entier | 200 ms, 20 points/s ; à mesurer (sensation, comparée aux systèmes) | 10 à 5 000 ; 1 à 1 000 | ms, points/s | utilisateur | immédiat | — |
| `ui.nav.cross_axis_weight_permille` | entier | 3 000 ; à mesurer (essais de navigation sur les écrans d'exemple) | 0 à 100 000 | ‰ | projet | immédiat | — |
| `ui.nav.repeat_delay_ms`, `ui.nav.repeat_ms` | entier | règle : la répétition du clavier du système, sinon 400 et 100 | 50 à 2 000 ; 10 à 1 000 | ms | utilisateur | immédiat | — |
| `ui.nav.wrap` | booléen | `true` ; XAG 112 (retour au début d'une liste) | — | — | projet | immédiat | — |
| `ui.hit.cell_px` | entier | 64 ; à mesurer (`prep-ui-mise-en-page` : coût du passage de routage contre mémoire) | 8 à 1 024 | pixels physiques | moteur | rechargement (racine) | — |
| `ui.rows.overscan` | entier | 4 ; raison : une rangée de marge par moitié de cran de molette ; à mesurer | 0 à 256 | rangées | projet | immédiat | — |
| `ui.rows.estimate` | entier | règle : la hauteur de contrôle de la densité | 1 à 1 024 | points | projet | immédiat | — |
| `ui.surface.zoom_min`, `ui.surface.zoom_max` | flottant | 0,05 ; 8 ; raison : un graphe de 10⁴ nœuds tient à l'écran, une lettre de 12 points se lit à 96 points | 0,001 à 1 ; 1 à 1 000 | facteur | projet | immédiat | — |
| `ui.surface.cell` | entier | 256 ; à mesurer (`prep-editeur-graphe`) | 16 à 65 536 | points du contenu | projet | rechargement (surface) | — |
| `ui.surface.text_min_px` | flottant | 6 ; raison : sous six pixels une lettre ne se lit plus | 0 à 64 | pixels physiques | projet | immédiat | — |
| `ui.surface.wheel_per_doubling` | entier | 400 ; à mesurer (la notion de la charte règle 10, sa valeur `[à vérifier]` dans Trillion3D) | 10 à 10 000 | pixels de molette | utilisateur | immédiat | — |
| `ui.drag.open_delay_ms` | entier | 600 ; charte §5.5 | 0 à 10 000 | ms | utilisateur | immédiat | — |
| `ui.drag.edge`, `ui.drag.edge_speed` | entier | 24 points, 600 points/s ; à mesurer | 0 à 256 ; 10 à 10 000 | points, points/s | projet | immédiat | — |
| `ui.drag.ghost_opacity_permille` | entier | 400 ; charte §5.5 | 0 à 1 000 | ‰ | projet | immédiat | — |
| `ui.menu.submenu_delay_ms` | entier | règle : celui du système quand il se lit, sinon 200 | 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.notice.duration_ms`, `ui.notice.max` | entier | 6 000 (l'aperçu), 5 ; à juger par le mainteneur ; pour la pile d'avis d'un jeu (hôte `layer`) ; dans l'éditeur, la durée est celle du système | 500 à 600 000 ; 1 à 32 | ms, avis | utilisateur ; projet | immédiat | — |
| `ui.notice.system_levels` | ensemble de niveaux (`info`, `success`, `warning`, `error`) | tous ; raison : DEC-275 (« notification = notif system ») ; la personne en retire si le système en reçoit trop | — | — | utilisateur | immédiat | — |
| `ui.raised.max_depth` | entier | 8 ; raison : un menu, un sous-menu, un volet, une bulle, un dialogue et sa liste, avec marge | 2 à 64 | surfaces ouvertes par racine | moteur | immédiat | — |
| `ui.raised.max_work_share_permille` | entier | 1 000 ; raison : « la zone de travail entière, ce que font les menus du système, le contenu défilant au-delà » (accord avec `presentation.md` 14.5 ; le seul réglage de la hauteur d'une surface ouverte, porté par l'interface, qui mesure le contenu) | 100 à 1 000 | ‰ de la zone de travail de l'écran de l'ancre | utilisateur | immédiat | — |
| `ui.raised.instances_initial` | entier | 2 048 ; raison : une liste de quelques dizaines de rangées, avec texte, icône et coche, tient en moins de mille primitives ; le double évite toute croissance pour un sélecteur de couleur ou une palette | 64 à 1 048 576 | primitives par racine de la réserve | moteur | à la première prise d'une fenêtre | — |
| `ui.menu.resolved_bytes` | entier | 64 Kio ; raison : deux cents rangées résolues (libellé dans la langue, raccourci écrit, drapeaux), soit un menu du clic droit très long, avec marge ; un menu plus long est refusé et dit | 4 Kio à 16 Mio | octets | moteur | à l'installation | — |
| `ui.alert.arm_delay_ms` | entier | 1 000 ; raison : plus long qu'une rafale de frappe ou qu'une touche tenue qui arrive au moment où la confirmation s'ouvre (une personne qui tape ne voit pas la boîte avant ce temps), assez court pour ne pas gêner un choix voulu après lecture ; à juger par le mainteneur (défaut retenu, dit dans le résumé) | 0 à 10 000 (0 : armement immédiat, refusé pour une confirmation qui fait perdre le travail d'une personne, dont le délai ne descend pas sous 300) | ms | utilisateur | immédiat | — |
| `ui.raised.game_host` | choix `layer`, `system` | `layer` ; raison : un jeu dessine ses menus dans son image, comme les jeux en général ; défaut retenu (question 18) ; `system` exige le module `system_ui` dans le projet, sinon refus à la configuration | — | — | projet | à l'ouverture d'une racine | — |
| `ui.tooltip.host` | choix `own_window`, `system` | règle : `system` sous macOS et Windows, `own_window` sous Linux et là où le système n'en a pas ; `reasoning` : la réponse du mainteneur à la question 14 (DEC-276 (2)) ; le seul réglage des bulles (accord, `presentation.md` 14.16) | — | — | utilisateur | immédiat | — |
| `ui.scrollbar.visibility` | choix `system`, `always`, `while_scrolling` | `system` (suivre la préférence du système, le fait `platform.appearance.scrollbars` publié par `presentation.md` 14.6) ; `reasoning` : la réponse du mainteneur à la question 15 (DEC-276 (3)) | — | — | utilisateur | immédiat | — |
| `ui.rows.block` | entier | 64 ; raison : un bloc de hauteurs tient dans quelques lignes de cache et se coupe rarement ; à mesurer (`prep-ui-mise-en-page`) | 8 à 4 096 | rangées par bloc | moteur | à la création d'une liste | — |
| `ui.drag.image_max_px` | entier | 256 ; raison : l'image remise au glisser-déposer du système reste lisible et se trace vite | 32 à 1 024 | pixels physiques (côté le plus long) | projet | immédiat | — |
| `ui.layer.mode` | choix `auto`, `tiles`, `live` | `auto` ; à mesurer (`prep-ui-couche`) | — | — | plateforme | rechargement (racines) | `live` au plus bas niveau si la mémoire est petite (règle) |
| `ui.live.promote_images`, `ui.live.demote_images` | entier | 3, 30 ; à mesurer (`prep-ui-couche`) | 1 à 1 000 | images | moteur | immédiat | — |
| `ui.tiles.px` | entier | 256 ; à mesurer (`prep-ui-couche`) | 32 à 2 048 | pixels physiques | plateforme | rechargement (racines) | — |
| `ui.tiles.format` | choix `rgba8_srgb`, `rgba16f` | `rgba8_srgb` ; raison : l'interface est une image sRVB (étude §2.10) | — | — | projet | rechargement | — |
| `ui.tiles.budget_bytes` | entier | règle : trois fois la somme des pixels des fenêtres ouvertes × 4 octets | 1 Mio à 4 Gio | octets | plateforme | immédiat (éviction) | plus bas aux niveaux bas (règle) |
| `ui.tiles.keep_margin` | entier | 1 ; raison : une tuile de marge rend un petit défilement gratuit | 0 à 64 | tuiles | moteur | immédiat | — |
| `ui.atlas.page_px` | entier | règle : la plus grande taille de texture de la carte, au plus 4 096 | 256 à 16 384 | pixels | plateforme | rechargement (atlas) | — |
| `ui.atlas.pages_max` | entier | règle : 8 sur une carte d'au moins 2 Gio, 2 sinon | 1 à 256 | pages | plateforme | immédiat | — |
| `ui.atlas.keep_ms` | entier | 2 000 ; raison : un glyphe vu il y a moins de deux secondes reviendra sans doute | 0 à 600 000 | ms | moteur | immédiat | — |
| `ui.text.atlas_max_px` | entier | 48 ; à mesurer (`prep-ui-texte`, DEC-191) | 0 à 512 (0 : courbes seules) | pixels physiques | projet | immédiat | — |
| `ui.text.subpixel_steps` | entier | 4 ; l'aperçu (quart de pixel) ; à mesurer | 1 à 16 | positions par pixel | projet | rechargement (atlas) | — |
| `ui.text.hinting` | choix `light`, `none`, `full` | `light` ; l'aperçu, DEC-191 | — | — | projet | rechargement (atlas) | — |
| `ui.text.lcd` | booléen | `false` ; étude §2.4 (pas un défaut caché ; repli en gris sur OLED) | — | — | utilisateur | rechargement (atlas) | — |
| `ui.text.cache_bytes` | entier | règle : 8 Mio, 32 Mio si la machine a plus de 16 Gio | 256 Kio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.text.sync_budget_us` | entier | 200 ; à mesurer (`prep-ui-ecritures`) | 0 à 10 000 | µs par étape | moteur | immédiat | — |
| `ui.curves.max_bands`, `ui.curves.cubic_tolerance_units` | entier ; flottant | 16 ; 0,5 unité de la police ; à mesurer (`prep-ui-texte`) | 1 à 64 ; 0,01 à 16 | bandes ; unités de dessin | moteur | rechargement (courbes) | — |
| `ui.curves.budget_bytes` | entier | règle : 16 Mio, 4 Mio sur une carte de moins de 2 Gio | 1 Mio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.edit.multiline_paste` | choix `join_space`, `refuse` | `join_space` ; `reasoning` : un collage de plusieurs lignes dans un champ d'une ligne garde des mots séparés, et le champ le dit (GUI-F23, spec `interface-en-jeu.md` §17.2) | — | — | utilisateur | immédiat | — |
| `ui.edit.reserve_bytes`, `ui.edit.multiline_reserve_bytes`, `ui.edit.undo_depth` | entier | 256, 4 096, 100 ; raison : un nom tient en 256 octets, un message court en 4 Kio | 16 à 16 Mio ; 1 à 10 000 | octets ; pas | projet | à la création d'un champ | — |
| `ui.drafts.keep_closes`, `ui.drafts.keep_bytes` | entier | 16 fermetures, 1 Mio ; raison : garder les brouillons, défilements et focus des dernières fermetures d'écran ou de racine coûte peu (des textes de champ) et rend chaque fermeture réversible (DEC-270) | 0 à 1 024 ; 0 à 256 Mio | fermetures ; octets | utilisateur | immédiat | — |
| `ui.image.keep_bytes` | entier | 16 Mio ; raison : une image lâchée par commande garde ses pixels pour son retour ; une image plus grosse se lâche quand même, et le retour garde alors la texture elle-même jusqu'à `ui.drafts.keep_closes` lâchers (aucune copie) | 0 à 1 Gio | octets | moteur | immédiat | — |
| `ui.clipboard.max_bytes` | entier | 1 Mio ; raison : un collage plus grand est refusé et dit, jamais coupé en silence | 1 Kio à 256 Mio | octets | projet | immédiat | — |
| `ui.locale` | identifiant de langue | règle : la langue du système, sinon `fr` (référence de la charte) | les langues livrées | — | utilisateur | étalé | — |
| `ui.locale.pseudo`, `ui.locale.pseudo_growth_permille` | booléen ; entier | `false` ; 400 (étude §2.9 : 30 à 50 %) | — ; 0 à 2 000 | — ; ‰ | session | étalé | — |
| `ui.instances.initial` | entier | 16 384 ; raison : un écran d'éditeur courant sans croissance | 256 à 16 777 216 | primitives par racine | moteur | à l'ouverture d'une racine | — |
| `ui.report_interval_ms` | entier | 1 000 ; même règle que `present.report_interval_ms` | 100 à 60 000 | ms | moteur | immédiat | — |
| `ui.scale.rule` | choix `density`, `shorter_side`, `width`, `height`, `fit`, `fill`, `steps` | racine de jeu : `shorter_side` ; racine d'éditeur et d'outil : `density` (§3.2) ; raison : un jeu garde ses proportions d'un écran à l'autre, un outil suit la densité comme une application du système | — | — | projet (par racine, `ui.root.set`) | étalé (mise en page des racines) | — |
| `ui.scale.reference_w`, `ui.scale.reference_h` | entier | 1 920, 1 080 ; la résolution à laquelle XAG 101 donne ses tailles minimales (étude §2.8) | 160 à 16 384 | points | projet | étalé | — |
| `ui.scale.min`, `ui.scale.max` | flottant | 0,5 ; 4 ; raison : en dessous, un texte de 12 points tombe sous 6 pixels ; au-dessus, un HUD de 1080p sur un écran de 8K | 0,1 à 1 ; 1 à 16 | facteur | projet | étalé | — |
| `ui.scale.steps` | liste de paires (taille de racine en points, facteur) | vide ; pour la règle `steps` seulement | au plus 16 paires ; tailles croissantes | points, facteur | projet | étalé | — |
| `ui.scale.snap_steps` | entier | 8 ; raison : un huitième de pixel par point garde les traits d'un pixel nets à toute échelle courante (1, 1,25, 1,5, 2) ; à juger à l'écran (C-11) | 0 à 64 (0 : aucun arrondi) | pas par unité | projet | étalé | — |
| `ui.hit.cell_entries` | entier | 16 ; raison : la profondeur d'un contrôle d'éditeur sous un point (racine, panneau, section, ligne, champ) avec marge ; à mesurer (`prep-ui-mise-en-page`) | 4 à 64 | entrées par cellule | moteur | rechargement (racine) | — |
| `ui.hit.read_retries` | entier | 4 ; même règle que `input.read_retries` (`presentation.md` §3.9) | 1 à 64 | relectures | moteur | immédiat | — |
| `ui.focus.map_slots` | entier | 512 ; raison : les éléments focalisables d'une fenêtre d'éditeur (panneaux, champs d'un panneau de détails visible, rangées en vue) avec marge ; quatre mots par ligne, 16 Kio par racine ; au-delà, une entrée vers un élément hors de la table fait attendre le passage (§3.7), jamais une entrée mal dirigée, comptée (`route.map_overflow`) ; à mesurer par `bench/latence` (scénario « touche après un clic d'interface ») | 32 à 65 536 | éléments | moteur | rechargement (racine) | — |
| `ui.route.inbox_records` | entier | 4 096 ; raison : la boîte d'arrivée tient ce que l'interface reçoit entre deux étapes ; une souris à 8 000 Hz sur une surface qui demande les mouvements en donne 133 par image à 60 Hz, une rafale de touches quelques dizaines : 4 096 laissent une marge de trente images ; 320 Kio pour le module (une entrée de boîte fait 80 octets) ; pleine, le passage s'arrête sans rien perdre et la publication suivante le relance (§3.22) | 256 à 1 048 576 | entrées | moteur | rechargement (module) | — |
| `ui.route.hand_requests` | entier | 256 ; raison : une étape donne quelques changements de main (un focus, une surface, une capture) ; 256 couvrent une ouverture d'écran entière ; une place est toujours gardée pour une réponse attendue ; pleine pour le reste, l'étape le garde pour sa publication suivante (§3.22) | 16 à 65 536 | demandes par racine | moteur | rechargement (racine) | — |
| `ui.route.rest_min_interval_us` | entier | règle : la période de l'écran de la fenêtre, lue (DEC-105) ; raison : au repos, une entrée n'a d'effet visible qu'à l'image suivante, donc router plus souvent ne montre rien plus tôt ; 0 route chaque arrivée ; une relance par une publication n'attend jamais cet intervalle ; il borne aussi la cadence des lots d'étape sans image d'une fenêtre réduite ou sans sortie (§3.7, « Quand l'étape ne tourne pas » ; sur un hôte sans écran, la règle prend le pas nominal de la piste principale, le seul rythme qui existe sans étage de sortie, `frame.md` §3.5) | 0 à 100 000 | µs | moteur | immédiat | — |
| `ui.route.free_zone_cells` | entier | 256 ; raison : un rectangle de 16 × 16 cellules de 64 px couvre 1 024 px de côté autour du pointeur, assez pour qu'une souris rapide y reste d'un passage à l'autre ; son calcul coûte au plus ce nombre de lectures de cellules, et seulement quand le pointeur libre est sur une vue de l'application ou dans une zone calme ; 0 n'en publie aucune : aucune relecture au curseur libre, et chaque mouvement compte comme une arrivée ; à mesurer (`bench/latence`, scénario « caméra au curseur libre », et `bench/editeur-au-repos`) | 0 à 4 096 | cellules | moteur | immédiat | — |
| `ui.hit.claimed_chords` | entier | 64 ; raison : les raccourcis d'une portée de l'éditeur tiennent en quelques dizaines | 8 à 1 024 | accords | moteur | rechargement (racine) | — |
| `ui.text.raster_slabs` | entier | règle : quatre par worker de fond que l'ordonnanceur donne (`Scheduler::worker_counts`) | 1 à 1 024 | tampons | plateforme | rechargement (texte) | — |
| `ui_access.text_scale_permille` | entier | règle : le fait `platform.a11y.text_scale` quand le système le donne, sinon 1 000 ; `origin = "standard: charte §2.6, XAG 101"` | 850 à 1 400, par pas de 50 (charte §2.6) ; une famille d'appareils peut demander plus (`ui_access.min_text_px.*`) | ‰ | utilisateur (`writer = player`) | étalé (texte, mise en page) | — |
| `ui_access.contrast` | choix `standard`, `high` | règle : le fait `platform.a11y.high_contrast`, sinon `standard` ; `origin = "standard: XAG 102"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.color_vision` | choix `typical`, `protan`, `deutan`, `tritan`, `achromat` | `typical` (aucun système courant ne publie ce fait) ; `origin = "standard: Game Accessibility Guidelines, couleur"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.reduce_motion` | booléen | règle : le fait `platform.a11y.reduce_motion`, sinon `false` ; `origin = "standard: XAG 117"` (« Visual distractions and motion settings », vérifié le 2026-11-30) | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitles` | booléen | règle : le fait `platform.a11y.captions` quand le système le donne, sinon `false` ; `origin = "standard: Game Accessibility Guidelines, sous-titres"` | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitle_scale_permille` | entier | 1 000 ; le dessin est à P6b | 500 à 3 000 | ‰ | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.min_text_px.<famille>` (`console`, `desktop`, `mobile`, `xr`) | entier | 26, 18, 18, 18 ; XAG 101 (à 1080p ; mobile à 100 ppp, proportionnel) | 6 à 200 | pixels de référence | projet | immédiat | — |
| `ui_access.min_contrast_permille`, `ui_access.min_contrast_large_permille`, `ui_access.min_contrast_high_permille` | entier | 4 500, 3 000, 7 000 ; XAG 102 | 1 000 à 21 000 | ‰ de rapport | projet | immédiat | — |
| `ui_debug.show.damage`, `.tiles`, `.live`, `.walls`, `.hit` | booléen | `false` | — | — | session | immédiat | — |

`frame.ui.budget_permille` (budget de l'étape) appartient à `frame.md`. La famille `ui_access.*`
est **réservée** par `reglages.md` §3.18, qui n'y pose aucun nombre en P1 et renvoie à P3b : ce design
la **déclare** (lignes ci-dessus, module `ui_access`), dans la forme que la famille exige (`scope =
user`, `writer = player`, défaut dérivé des faits `platform.a11y.*`, `origin = "standard: …"`). Les
faits que ces règles lisent (`platform.a11y.text_scale`, `.high_contrast`, `.reduce_motion`,
`.captions`) sont ceux que `presentation.md` §3.18 publie, sous ces noms (relu le 2026-11-30).

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `UI_INSTANCE_BYTES` | 64 | format : la taille d'un enregistrement que les shaders lisent |
| `UI_CLIP_CHAIN_MAX` | 2 | structure : le nombre de découpes arrondies que le shader évalue par fragment |
| largeur de `TokenId` | 16 bits | structure : un champ de l'enregistrement d'instance |
| largeur d'un code d'intention propre | 16 bits | structure : la table d'un composant |

### Dans l'éditeur

Décision : DEC-063. L'obligation commence à P3c. Ici : **sans objet** pour un panneau, parce que
l'éditeur lui-même est bâti sur ce système et que ses panneaux sont à `editeur.md`. Deux outils de
diagnostic existent pourtant, utiles dès P3b :

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| régions abîmées, tuiles, couche vivante, murs, grille de choix, par-dessus l'interface | vue de diagnostic | `t3dd_ui_debug` | `ui-debogage` | réglages `ui_debug.show.*`, `ui.layer.get`, `ui.stats` |
| compteurs de l'interface (passages, dessins, temps), en mode immédiat | vue de diagnostic : dans l'éditeur, **une fenêtre du système à elle** (DEC-275 : rien de flottant dans une fenêtre) ; dans un jeu, sa couche de débogage. Les teintes des régions abîmées, des tuiles et des murs, elles, se peignent dans le contenu de chaque racine, comme un mode d'affichage, pas comme une surface posée dessus | `t3dd_ui_debug` | `ui-debogage` | `ui.stats` |

Rien n'est accessible uniquement par ces vues : elles lisent les commandes de la table ci-dessus.

