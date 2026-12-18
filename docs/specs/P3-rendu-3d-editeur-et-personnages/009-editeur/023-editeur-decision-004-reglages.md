# editeur — amendement 4
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 4 — ce que le lot E2 a fixé : les réglages de l'éditeur, leurs prises d'effet, ses dépendances (2026-12-06)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot E2, à la demande de l'agent qui conduit (ses décisions du 2026-12-06 sur la relecture complète et la conformité finale du lot ; DEC-090, DEC-277) |
| **Nature** | amendement de précision ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe` |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après deux lectures de conformité du lot E2 (la seconde : `.claude/worktrees/comptes-rendus/conformite/e2-conformite-2-2026-12-07.md`, N1, N2 et m-a à m-f versés dans `4cd240e6b`) et trois tours de relecture complète de ses corrections, en l'absence du mainteneur (DEC-090) |

**Point 1 — un nom, jamais deux.** À la table « Réglages » du §9 : la ligne `editor.tooltip.delay_ms` se lit
`controls.look.tooltip_delay_ms` (déclaré au lot E1, le même délai) ; `editor.look.accent` se lit
`controls.look.accent`. Aucun des deux n'est déclaré une seconde fois. Une ligne d'exemple de la fenêtre des
réglages qui montre un réglage (les six de `sample_data::MIRRORED` : la langue → `editor.language`, le thème →
`editor.look.theme`, la densité → `editor.look.density`, l'accent → `controls.look.accent`, la réduction des
animations → `editor.look.reduce_motion`, la taille des poignées → `editor.chart.handle_size` ; et la taille du
texte → `controls.text.scale`) s'écrit par le nom du réglage seul : la fenêtre envoie ce nom et les mots du
réglage, et `preview.setting.set` ou `.clear` refuse le nom de la ligne en nommant le réglage. La ligne montre
ce que tient le réglage, quelle que soit la façon dont il a été écrit.

**Point 2 — l'apparence de la fenêtre.** `editor.look.theme` (`dark`, `light`, `system` : l'apparence du
système, **suivie pendant que l'éditeur tourne** : la fenêtre principale entend son changement et les chartes
sont refaites), `editor.look.density` (`comfortable`, `compact`) et `editor.look.reduce_motion` (`system` par
défaut, l'option d'accessibilité du système ; `on` ou `off`, réglés à la main, passent avant ; le web garde ce
réglage indépendant du système : un écart voulu au web, **choisi par le mainteneur** (« Suit le système
(Recommandé) », questionnaire du 2026-12-07), inscrit à la ligne 12 de la liste des écarts voulus au web). Les
valeurs du
thème clair et de la densité compacte des composants vivent dans `t3dd_controls`, un jeu chacune :
`controls.look_light.*` (§2.1 à §2.3 de la charte ; une couleur qu'elle ne redit pas garde sa valeur sombre) et
`controls.look_compact.*` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `rail_button`,
`slider_rail`, `slider_thumb`, `label_max`, `tile_row`, `panel_head` aux valeurs de §2.7 ; 388 et 268 de l'amendement 2,
point 5) ; celles du cadre de l'éditeur dans `editor.chart_compact.*` (`rail` 42, `tab` 32, §2.7) et
`editor.chart_light.*` (vingt couleurs, §2.1 à §2.4, dont les seize teintes de sortes de fichier du thème clair).
`LookValues::themed` pose les variantes sur le `Look`. La tête d'un panneau (son titre, ses outils, le bouton qui
le ferme, `PanelHead`) a son réglage, `controls.look.panel_head` (`--sc-header` : 40 en confort, 28 en compact,
`controls.look_compact.panel_head`), distinct de la barre du haut de la fenêtre, `controls.look.title_bar`
(`--sc-title-bar`, 40 dans les deux densités ; essai
`the_variants_lay_their_values_and_a_picked_accent_derives_its_family`). Des gabarits de §2.7 **ne sont pas
dessinés** par l'éditeur aujourd'hui, donc sans réglage : `--sc-row-stacked` et `--sc-row-filled` (aucune ligne
à sous-titre ni à fond qui reste), `--sc-track-header` (pas de séquenceur). Un accent choisi par la personne dérive sa famille comme l'éditeur web
(`src/shared/domain/color.ts`, commit `7a9fe9d0`) : le texte posé dessus, le survol, la ligne choisie, par le
contraste de WCAG 2.2 calculé sur la courbe sRGB de `t3dd_math` ; un membre que la personne a réglé est gardé,
dans chaque thème. Les deux valeurs du web sont des réglages (`controls.look.accent_hover_step`,
`controls.look.hover_seen_ratio`, avec `controls.look.accent_soft_share` et `controls.look_light.accent_soft_share`).
**L'encre de l'accent** (`--color-accent-ink`) d'un accent choisi est calculée par la fonction publique
`t3dd_controls::variants::ink_for` : elle va vers le blanc ou le noir, **celui qui contraste le plus avec le
fond** (mieux que le web, qui choisit par la luminance et laisse un gris moyen sous 4,5:1), jusqu'au premier pas
lisible à 4,5:1 ; une encre que la personne a réglée (`editor.chart.accent_ink`, `editor.chart_light.accent_ink`)
est gardée. **La réduction des animations** : le `Look` porte `reduce_motion`, le seul point de passage des
transitions ; **l'éditeur n'en a aucune aujourd'hui** : la ligne est grisée avec sa raison (« aucune animation à
réduire pour l'instant ») et listée par `editor.unbuilt.list` (aujourd'hui `preview.unbuilt.list`), jusqu'à la première transition (essai
`the_appearance_lines_write_their_settings_and_show_what_they_hold`).

**Point 3 — tous les réglages neufs ou changés, par jeu.**

| Jeu | Réglages | Prise d'effet |
|---|---|---|
| `editor.*` | `most_boxes`, `growth`, `wheel_rows`, `key_turn`, `key_steps`, `log_lines` (les six `preview.*` devenus `editor.*`), `language` ; `zoom` et `swarm` | immédiat ; `zoom` et `swarm` au rechargement : chaque fenêtre de l'éditeur prend le zoom en s'ouvrant (sa taille, sa plus petite taille et la densité de ce qu'elle pose), le monde est fait à l'ouverture |
| `editor.history` | `depth` | **immédiat**, comme le §9 le promet : une profondeur plus petite oublie les plus anciens pas, l'historique se dit alors rogné |
| `editor.readout` | `period_ms`, `per_image` | immédiat (la période suivie en direct, le compte de fin aussi) |
| `editor.tooltip` | `host` (`own` par défaut ; `system` dit sur sa ligne « pas encore dans le moteur » et listé par `editor.unbuilt.list`, aujourd'hui `preview.unbuilt.list`, §14.1) | immédiat |
| `editor.click`, `editor.wheel` | `slop_px`, `points_per_step` | immédiat |
| `editor.window` | `open_maximized` | au rechargement (la fenêtre s'ouvre une fois) |
| `editor.window.default_size_pt` | `width`, `height` (un couple n'est pas un type de réglage : un domaine de deux réglages) | au rechargement |
| `editor.project`, `editor.font` | `path` | au rechargement (lus à l'ouverture) |
| `editor.present` | `images_in_flight` ; `assumed_rate_hz` ; `display_margin_ms` (4) et `close_wait_ms` (2000), neufs : la marge avant l'échéance d'une image et l'attente de la fin de l'appareil | `assumed_rate_hz` **immédiat**, comme le §9 le promet : chaque lien redemande la cadence de son écran, chaque fenêtre même après une qui échoue ; sur un écran qui n'en dit aucune, le pas du monde (`apply_step_facts` de l'ECS, l'ancre de cadence déplacée au premier pas non joué) et le quota, l'avance et le budget de la frontière prennent la valeur écrite dès l'image suivante (`Host::follow_rate`, essai `a_rate_assumed_written_between_two_images_takes_the_next_one`). La piste principale n'est jamais rouverte : ses tables sont dimensionnées une fois, à l'ouverture, pour la plus grande demande de toutes les cadences de la plage du réglage (24 à 1 000 Hz), si bien qu'aucun appel sans date n'est refusé, aucun joueur oublié, aucun pas renuméroté (une action datée au-delà de l'avance à la nouvelle cadence est refusée : elle est désormais plus loin dans le temps) ; le choix de suivre le réglage se fait sur l'écran de l'ouverture. Coût, avec les valeurs par défaut de `command.play.*` : 19 200 places d'actions datées au lieu de 9 600 à 60 Hz, et 1 600 places d'ordre au lieu de 640, soit 215 040 octets de plus (deux tables de 9 600 pointeurs de 8 octets, 960 entrées d'ordre de 64 octets), et seulement quand l'écran ne dit pas sa cadence ; les trois autres au rechargement (l'anneau d'images, les fils de présentation et l'appareil naissent à l'ouverture ; les suivre en direct coûterait pendant une image) |
| `editor.view` | `bands` (le compte exact de bandes), `threads_most` et `bands_per_thread` (la règle quand `bands` vaut 0) | au rechargement (les fils de la vue naissent avec elle) |
| `editor.measure` | `least_presented`, `most_idle_wakes` | immédiat (lus à chaque vérification d'une course mesurée) |
| `editor.navigation` | `fly_speed`, `speed_choices`, `boost_factor`, `boost_key` (`shift` ou `alt`), `orbit_turn_per_height`, `look_turn_per_point`, `walk_seconds_per_point`, `dolly_points_per_step`, `fly_step_most_ms` | immédiat (la vitesse de départ va aussitôt à la caméra) |
| `editor.camera` | `travel_most_m` | immédiat ; une commande appelée par son nom au-delà est refusée (`preview.too_far`, au pas 2 `editor.too_far`) ; le pas d'un geste de la fenêtre y est coupé, jamais refusé |
| `editor.look` | `theme`, `density`, `reduce_motion` | immédiat |
| `system_ui.full_screen` | `hold_head`, `reserve_menu_band`, `hover_signs`, `band_fill`, `exit_answer_wait_ms`, `exit_resend_span_ms` (`presentation.md` 16.7 et 16.17) | immédiat (les boutons replacés) |
| `editor.system_buttons` (neuf) | `pointer_recalls` (2), `settle_looks` (15), `settle_every_ms` (100) : les règles de l'éditeur pour suivre ses boutons et son plein écran ; **ni dans `system_ui`**, que `presentation.md` déclare | immédiat |
| `editor.chart` (neuf) | 152 réglages : couleurs, mesures, parts et listes du cadre de l'éditeur, chacun avec son origine (la charte quand elle donne le chiffre ; sinon la valeur de l'aperçu, dite comme telle) ; les bornes appariées rangées, les fondus gardant un écart, la direction de la lumière non nulle et le départ de la caméra dans ses bornes, en un seul endroit (`theme::Chart::of`) | immédiat : la charte est remplacée hors des images et lue sans verrou |
| `editor.chart_light` (neuf) | 20 couleurs du thème clair | immédiat |
| `editor.chart_compact` (neuf) | `rail`, `tab` | immédiat |
| `controls.look_light` (neuf) | 14 réglages (§2.1 à §2.3) | immédiat |
| `controls.look_compact` (neuf) | 13 réglages (§2.7) | immédiat |
| `controls.look` | `accent_hover_step`, `hover_seen_ratio`, `accent_soft_share`, `panel_head` (neufs) | immédiat |

`editor.navigation.boost_key` garde ses deux choix du §9 (`shift`, `alt`). Option sert aussi aux gestes de la
caméra avec un bouton (orbite, glissement, travelling) : **pendant un vol, si Option est la touche
d'accélération, elle accélère et ne lance aucun geste**, car aucune pression ne lance de geste pendant un vol, Option
tenue ou non : le geste qui tient le vol garde la souris ; hors d'un vol, elle fait les gestes comme toujours (essai
`the_key_of_the_boost_chosen_makes_the_flight_faster` pour l'accélération ; la pression pendant un vol, l'auto-essai
la joue par les événements de la fenêtre, au pas `PressInFlight` : le vol continue).

**Point 4 — le grisé.** La fenêtre des réglages grise, avec sa raison, toute ligne d'un ensemble du moteur que
l'éditeur ne lit pas (tous sauf ceux du registre, de l'éditeur et des composants), et la ligne « Réduire les
animations » (point 2) ; les ensembles de l'outil `t3dd_project` restent dans `LEFT_OUT` jusqu'à la demande du
§13.5. Chaque ligne grisée d'un réglage du moteur est listée avec sa raison par `editor.unbuilt.list` (aujourd'hui
`preview.unbuilt.list`), qui la lit dans la session : la commande est jouée à la frontière, l'hôte de l'éditeur
jouant les lectures que la frontière range (`play_boundary_reads`), et la fenêtre et la commande tiennent la raison
d'une seule règle, `EngineSettings::greyed` (essai `the_list_of_what_is_not_built_gives_each_setting_greyed_and_why`).
Chaque section d'un jeu de l'éditeur porte le titre que son jeu déclare (`editor(title = …)`), sur la
page que sa catégorie nomme.

**Point 5 — au §10, les dépendances.**

| Crate | Version | Licence | Pour |
|---|---|---|---|
| `arc-swap` | 1.9.5 (déjà dans l'espace de travail, pour `gpu.md`) | MIT OR Apache-2.0 (`rustversion` dans sa chaîne, même licence) | la charte de l'éditeur, remplacée hors des images et lue sans verrou ni allocation sur le chemin d'une image |
| `objc2-app-kit` | 0.3.2, option `NSPasteboard` | Zlib OR Apache-2.0 OR MIT | le presse-papiers du système (amendement 3, point 3) |
| `objc2-quartz-core` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | l'horloge de Core Animation pour l'échéance d'une image |
| `t3dd_math` pour `t3dd_controls` | — | — | la courbe sRGB du contraste d'un accent (les maths viennent du socle) |
| `t3dd_base` pour `t3dd_controls` (jusqu'ici pour ses essais seuls) | — | — | le millième (`t3dd_base::PERMILLE`) des parts que les composants gardent en millièmes : un seul endroit pour ce nombre |

L'éditeur prend `muda`, `rfd`, `objc2-foundation`, `objc2-app-kit` et `objc2-quartz-core` de l'espace de travail
(`workspace = true`) ; les clés communes `objc2-foundation` et `objc2-app-kit` gardent leur version large : le
fichier `Cargo.lock` fixe la version, et d'autres designs tiennent ces clés. Les nombres partagés viennent du
socle et des composants : `t3dd_math::AXES`, `t3dd_base::{NS_PER_SECOND, MS_PER_SECOND}`, et
`t3dd_controls::numbers`, devenu public (les moitiés, la moitié `HALF`, les doubles, le retour en arrière, les
deux bouts d'un intervalle `SPAN_ENDS`, les trois canaux d'une couleur `RGB_CHANNELS`, chacun écrit là une seule
fois, la couche la plus basse qui le peut, `t3dd_math` gardant sa moitié pour lui ; son millième et ses axes, lus
du socle, restent à la crate) ; `numbers.rs` de
l'éditeur ne garde que ce que ni l'un ni l'autre ne nomme.

**Point 6 — demandes aux autres designs (§13.5).** À `presentation.md` : rien à déclarer pour l'éditeur ; les
trois règles de suivi des boutons restent à l'éditeur (`editor.system_buttons.*`). Si le service de
l'interface du système veut les reprendre, il les déclare sous ses noms et l'éditeur les lit, un nom chacune.

**Ce qui reste au pas 5**, comme le §2 le disait déjà : `editor.region` (EX-40) et `editor.layout.save_delay_ms`
(EX-22).

