# editeur — amendements 15-19
Index : [editeur.md](../editeur.md)

### Amendement 15 — les trois composants du calibreur : les volets d'un onglet, le volet d'une image reçue, la courbe d'un compte (2026-12-12)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `composants-calibreur` (§14.2, rang 3 ; branche `lot/composants-calibreur`, partie de `develop` à `ef20eb271`), le 2026-12-12 |
| **Nature** | amendement de précision : le lot n'avait pas de table d'essais ; il nomme ses fichiers, ses composants, ses réglages, ses essais et ses sources ; **aucune promesse n'est retirée** (DEC-264) ; aucune commande, aucun code d'erreur, aucune dépendance neuve ; aucun `unsafe`. Le numéro 14 est pris sur `lot/doublons-28-petits` ; 15 est le suivant libre sur toutes les branches |
| **Validé par** | l'agent qui conduit, le 2026-12-13 (DEC-233), après la relecture complète, la conformité finale et le contrôle complet du lot ; le calibreur (`mires.md` amendement 1) validé par le mainteneur (DEC-315) |

**1. Ce que le lot livre, et d'où il vient.** Les trois composants que `mires.md`, amendement 1, A1.12
(« Composants ») demande à `t3dd_controls` avant le temps 0 du calibreur, et que le §3.12 et la ligne
`composants-calibreur` de la file unique (§14.2, rang 3) donnent à ce lot : la division d'un onglet en
un à quatre volets (A1.2 C), le volet qui montre une image reçue (A1.2 D et H), la courbe d'un compte sur
la durée (A1.2 H). Chacun suit le contrat du §3.5 (l'état dans le composant, fait une fois ; `event` rend
une intention ; `draw` dessine au rectangle ; le style vient de `Look`), n'a qu'une écriture (DEC-265) et
réemploie ce qui existe : la poignée de partage (`Sash`) pour les gouttières, l'état vide (`EmptyState`)
pour un volet sans image, le rectangle et ses centrages (amendement 13), la courbe de transfert sRGB du
socle (`t3dd_math::color`). Recherche faite avant d'écrire (`mires.md` A1.14) : aucun composant de
volets, d'image reçue ni de courbe n'existait sous un autre nom dans `widgets/` ni dans l'éditeur (la
« bulle à courbes » du compteur, `readout.rs`, n'écrit que des chiffres). Ils passeront au contrat de
`interface-de-jeu.md` §3.5 en place, au pas 12, comme les autres (§3.11).

**2. Les fichiers.** Neufs, sous `crates/t3dd_controls/src/widgets/` : `panes.rs`, `image_pane.rs`,
`count_curve.rs`, chacun avec ses essais. Leurs lignes de `widgets.rs` : les trois `mod`, leurs `pub use`,
trois lignes du tableau des composants, et trois champs de `Look` (`panes`, `curve`,
`image_pixels_kept`) lus par `Look::chart`. **Hors de la ligne du lot, dits ici** (la consigne de l'agent
qui conduit demande que tailles, marges et nombre de points viennent de réglages déclarés) : cinq
réglages `controls.look.*` déclarés dans `settings.rs` (`LookValues`), et leurs cinq défauts nommés dans
`theme.rs` (`Setting default (<clé>):`). La fenêtre Réglages les montre sans rien de plus : elle lit le
registre (essai existant `every_setting_of_the_registry_has_one_line_on_the_page_that_names_its_domain`).
**Aussi hors de la ligne du lot, entrés en relecture** : `crates/t3dd_controls/src/canvas.rs`
(`Canvas::resize_kept` ouvert à la crate, tour 1) et `crates/t3dd_controls/src/widgets/sash.rs`
(`Sash::holds`, tour 2).

**Ces réglages ne contredisent pas `mires.md` (« le calibreur n'écrit aucun réglage neuf », amendement 1).**
Cette phrase porte sur le calibreur : il ne déclare aucun réglage du moteur ni des mires, et les
réglages se changent dans la fenêtre Réglages qui existe. Les cinq réglages de ce lot sont ceux de
l'apparence de trois composants de `t3dd_controls` (`controls.look.*`, comme les cent autres de la
charte) : la règle n° 4 demande qu'une taille, une part ou un nombre de places d'un composant soit un
réglage, et tout composant de la crate en déclare ainsi.

**3. Les composants.**

- **`PaneSplit`, avec `PaneLayout`** (`panes.rs`). Les cinq dispositions de A1.2 C, celles de la vue de
  scène du web (`trillion3d-interface.md` §7.3, « jusqu'à quatre volets ») : `Single` ; `SideBySide` ;
  `Stacked` ; `Three` (un grand volet au début, deux l'un sur l'autre à la fin) ; `Four` (deux par deux).
  `PaneLayout::holding(n)` donne la disposition qui loge `n` volets (« l'onglet passe à la disposition
  qui le loge » : 1, 2 côte à côte, 3, 4 ; aucune pour 0 ni au-delà de `MOST_PANES`). **`PaneLayout::ALL`**
  donne les cinq dispositions dans l'ordre où une liste les offre, et **`PaneLayout::panes`** le nombre de
  volets que chacune loge : leur appelant est la liste des dispositions de l'onglet Calibreur au temps 0
  (A1.2 C, « l'onglet et ses dispositions », pas 7 du §14.2), qui offre chaque disposition et sait combien
  de mires elle montre ; d'ici là, seuls les essais les lisent. `lay` rend où sont
  les volets, dans l'ordre de lecture (haut gauche, haut droite, bas gauche, bas droite ; pour trois, le
  grand puis les deux de la fin ; `PanesLaid::panes`, que l'hôte lit au temps 0 pour dessiner chaque mire
  dans son volet), et les morceaux de gouttière ; **volets et gouttières pavent le
  rectangle de l'onglet exactement, à toute taille**, une gouttière plus large que la place la prenant
  toute. Chaque frontière (entre colonnes, entre rangées) est gardée comme une part de sa place, si bien
  qu'un onglet redimensionné garde ses proportions ; une poignée (`Sash`) la tire, sans laisser un volet
  plus étroit que `controls.look.pane_least` ; les flèches la déplacent quand elle a le focus.
  `event` rend `SplitIntent::Changed` pendant le geste (la part déjà montrée) et `Committed` au lâcher,
  que l'hôte change en commande (`editor.calibrator.*`, au temps 0). `cursor_at` donne la barre de
  redimensionnement sur une gouttière. `draw` ne dessine que les gouttières (le cadre de la fenêtre, la
  couleur `chassis`, entre les volets ; l'accent sur une poignée qui a le focus) : ce que montre un volet
  est à l'hôte, aux rectangles de `lay`. **Choix faits en l'absence du mainteneur (DEC-090), d'après la
  logique de l'éditeur étudié (DEC-277)** : les frontières se tirent, comme les poignées entre les zones
  de l'éditeur (§3.4) et entre les nœuds de l'éditeur étudié (spec §19.1) ; la vue à quatre volets du
  web n'en a pas, l'éditeur de bureau fait mieux ; la disposition de trois est « un grand au début, deux
  à la fin », la première des quatre dispositions à trois vues que la spec relève (§19.4 : « une grande
  à gauche, à droite, en haut, en bas ») ; deux volets ouverts vont côte à côte (la largeur d'un écran
  l'emporte sur sa hauteur). Les autres dispositions de la spec (EX-62 : douze au moins) ne sont pas
  demandées au calibreur (A1.2 C en nomme cinq) : elles viendront avec la vue de scène, au pas 11, par
  le même composant (une variante de plus de `PaneLayout`).
- **`ImagePane`** (`image_pane.rs`). L'hôte lui donne une image de rouge, vert, bleu et alpha (`show`,
  qui la copie dans une mémoire qui ne grandit que pour une image plus grande que toutes les
  précédentes, et refuse une longueur qui ne va pas avec ses côtés : `ImageRefused`). L'image est
  montrée entière, à la plus grande taille qui garde ses proportions, centrée, le reste du volet au fond
  du panneau (la règle « contain » des CSS) ; sans image, l'état vide d'un panneau (son glyphe et sa
  phrase, donnés par l'hôte). **L'image est mise à l'échelle une fois**, quand elle ou la taille où elle
  se montre change, jamais à chaque image de la fenêtre ; redessinée, ses pixels sont seulement copiés.
  À sa taille, ses pixels sont copiés tels quels. Plus petite, chaque pixel montré est la moyenne de la
  lumière de ceux qu'il couvre : l'image est lue en lumière linéaire sur seize bits (ses canaux sont
  sRGB), prémultipliée par son alpha, pondérée par un triangle aussi large que le pas entre deux pixels
  montrés, en nombres entiers (des poids dont la somme vaut exactement 2¹⁴, si bien que toute somme
  tient sur trente-deux bits), en deux passes (en travers, puis en bas, ligne à ligne dans l'ordre de la
  mémoire), puis réécrite en sRGB par une table de 2¹⁴ pas : un motif fin garde sa luminosité. Plus
  grande, chaque pixel reste un carré net (`controls.look.image_pixels_kept`, vrai par défaut : on juge
  une image du moteur, et les visionneuses d'images des outils graphiques montrent un pixel agrandi comme
  un carré) ou se lisse entre ses voisins. **`prepare(look, rect)`** fait la mise à l'échelle tout de
  suite : un hôte qui reçoit ses images hors de la boucle de sa fenêtre (le temps 1 du calibreur décode
  le PNG de l'enfant hors de la boucle, A1.2 D) la fait là, et `draw` ne fait plus que copier.
- **`CountCurve`** (`count_curve.rs`). Les valeurs qu'un hôte lit, l'une après l'autre, **sur toute la
  durée du volet** (A1.2 H), dans une mémoire fixée à sa création (`controls.look.curve_values`
  places) : chaque place garde la première, la plus basse, la plus haute et la dernière des valeurs
  qu'elle réunit ; tant qu'il reste de la place, chaque valeur en prend une ; quand toutes sont prises,
  elles sont réunies deux à deux (tour 4), si bien que la moitié tient de nouveau toute la durée et que
  chacune réunit ensuite deux fois plus de valeurs : aucune allocation, aucun pic perdu. `push` écrit en
  place ; une valeur qui n'est pas un nombre fini est laissée de côté. Dessinée en une ligne de l'accent
  sur la surface d'un contrôle, épaisse de `controls.look.curve_line`, de la première valeur au début de
  la boîte à la plus neuve au bout de la ligne ; la hauteur va de zéro (ou de la plus basse valeur, si elle est sous zéro, avec alors la
  ligne du zéro, couleur des bords) à la plus haute valeur gardée. Quand plusieurs valeurs tombent dans
  une colonne de pixels, la colonne trace l'étendue de leur plus basse à leur plus haute avec la ligne
  qui vient de la colonne d'avant (la première, la plus basse, la plus haute et la dernière de chaque
  colonne : la méthode M4, qui trace à cette largeur exactement ce que tracerait chaque valeur) ; un pic
  ne tombe jamais entre deux colonnes. Quand elles sont moins nombreuses que les colonnes, la ligne les
  joint droit. Rien n'est dessiné hors de la boîte. Les chiffres en direct (A1.2 H) s'écrivent par les
  composants de texte existants, pas par la courbe.

**Aucun n'est redessiné quand rien ne change** : chacun a `stale`, qui dit s'il doit l'être (le volet :
une image montrée ou retirée, un autre rectangle ; la courbe : une valeur lue, un autre rectangle ou une
autre épaisseur ; les volets : la disposition, une frontière, le focus d'une poignée, le rectangle, la
gouttière) ; un changement de style ou de mots est à l'hôte, qui repeint alors tout (amendement 11,
point 2). **Aucun n'alloue en se redessinant**, ni la courbe en lisant une valeur, ni le volet en
recevant une image des mêmes côtés : prouvé par des essais.

**4. Les réglages** (au §9, à la suite de `controls.look.*`) :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Dans le jeu livré |
|---|---|---|---|---|---|---|---|
| `controls.look.pane_least` | réel | 140, **par raisonnement** : aussi étroit que la plus petite colonne de l'éditeur (`editor.layout.column_least`), un volet n'est jamais plus étroit qu'un panneau | 1 à 4 096 | point | utilisateur | immédiat | — |
| `controls.look.pane_split` | réel | 0,5, **par raisonnement** : des parts égales, aucun volet d'une division neuve n'est favorisé | 0 à 1 | part | utilisateur | à la prochaine division faite (`reload(resource("split_in_panes"))` : une division garde ses parts) | — |
| `controls.look.curve_values` | entier | 2 048, **par raisonnement** : quelques milliers de places, autant que les colonnes d'un volet large, dans une mémoire de quelques dizaines de kibioctets ; au-delà, les places se réunissent deux à deux, si bien que toute la durée du volet tient dans cette mémoire quelle que soit la cadence des lectures (aucune cadence d'écran supposée, DEC-148) | 2 à 65 536 | place | utilisateur | à la prochaine courbe faite (`reload(resource("curve_of_a_count"))` : les places sont prises à sa création) | — |
| `controls.look.curve_line` | réel | 1, **par raisonnement** : l'épaisseur d'un filet de la charte (un pixel à un pixel par point, `trillion3d-interface.md` §4.10) | 1 à 64 | point | utilisateur | immédiat | — |
| `controls.look.image_pixels_kept` | booléen | vrai, **par raisonnement** : un volet montre une image du moteur à juger, et les visionneuses d'images des outils graphiques montrent un pixel agrandi comme un carré | — | — | utilisateur | immédiat (l'image est remise à l'échelle) | — |

**5. Les techniques, vérifiées sur internet (DEC-313).**

- *La courbe.* La méthode M4 (U. Jugel, Z. Jerzak, G. Hackenbroich, V. Markl, « M4: A
  Visualization-Oriented Time Series Data Aggregation », PVLDB 7(10), 2014,
  https://www.vldb.org/pvldb/vol7/p797-jugel.pdf, lu le 2026-12-11) : pour chaque colonne de pixels,
  « the tuples with the minimum and maximum value, and additionally the first and last tuples » suffisent
  à un tracé de ligne sans erreur à cette largeur. La décimation de Chart.js
  (https://www.chartjs.org/docs/latest/configuration/decimation.html, lu le 2026-12-11) offre « min-max »,
  qui « will preserve peaks », et LTTB, qui garde l'allure mais peut perdre un pic : **rejetée**, car le
  pic d'un compte (une allocation, un réveil de trop) est justement ce qu'on cherche. Nous ne gardons pas
  quatre valeurs par colonne : la ligne est tracée en parcourant les valeurs une fois, chaque colonne
  réunissant l'étendue des segments qui la traversent (même résultat, aucune mémoire de plus, O(valeurs +
  colonnes)). L'anneau est une mémoire réservée une fois, écrite en place.
- *L'image.* Le « contain » des CSS (W3C, CSS Images Module Level 3, `object-fit`,
  https://www.w3.org/TR/css-images-3/, lu le 2026-12-11 : « sized to maintain its natural aspect ratio
  while fitting within the element's content box »). La mise à l'échelle par convolution séparable, le
  support du filtre élargi du rapport quand l'image rétrécit (Pillow, « Filters »,
  https://pillow.readthedocs.io/en/stable/handbook/concepts.html, lu le 2026-12-11 : BILINEAR « on all
  pixels that may contribute to the output value », et son tableau de qualité ; fast_image_resize,
  https://docs.rs/fast_image_resize, lu le 2026-12-11 : convolution séparable en virgule fixe pour les
  pixels de huit bits). La lumière linéaire : fast_image_resize « does not convert image into linear
  colorspace during a resize process ... you have to convert it to a linear color space before
  resizing », et J. Novak, « What every coder should know about gamma », 2016,
  https://blog.johnnovak.net/2016/09/21/what-every-coder-should-know-about-gamma/ (lu le 2026-12-11),
  section « Image resizing » : nous convertissons dans la boucle, par table, sans copie de l'image. Le
  triangle plutôt que Lanczos (le meilleur du tableau de Pillow) : ses lobes négatifs font des franges sur
  les bords nets dont une image d'essai est faite ; le triangle n'en fait aucune et garde la moyenne.

**6. Les essais**, chacun vu rouge avec sa faute posée, puis vert (`cargo test -p t3dd_controls`,
472 verts et 2 ignorés après la conformité de la reprise du lot) :

| Essai | Fichier | La faute qu'il voit (posée, vue rouge) |
|---|---|---|
| `each_layout_places_its_panes_with_no_hole_and_no_overlap_at_every_size` | `panes.rs` | la rangée du bas posée sans la gouttière (deux volets se chevauchent) ; une gouttière plus large que la place qui reste gardée (un trou, un pixel hors de l'onglet) ; cinq dispositions, cinq parts, trois densités, des tailles de 0 à 301 pixels |
| `a_span_cut_keeps_its_length` | `panes.rs` | la même gouttière non bornée |
| `a_tab_passes_to_the_layout_that_holds_its_panes` | `panes.rs` | trois volets donnés à la disposition de quatre |
| `the_panes_lie_in_the_order_of_reading` | `panes.rs` | les quatre volets posés colonne par colonne |
| `a_gutter_dragged_moves_its_boundary_within_the_least_side_of_a_pane` | `panes.rs` | le plus petit côté d'un volet nul (le volet tiré à rien) |
| `a_split_unchanged_is_not_drawn_again` | `panes.rs` | les parts oubliées de ce qui a été dessiné (une frontière déplacée ne redessine pas) |
| `a_split_draws_only_its_gutters_and_allocates_nothing` | `panes.rs` | une liste des volets faite à chaque dessin |
| `the_image_keeps_its_proportions_in_a_pane_of_any_size` | `image_pane.rs` | l'image étirée au volet |
| `an_image_at_its_own_size_lands_pixel_for_pixel` | `image_pane.rs` | le rouge et le bleu permutés ; une image à sa taille passée par la moyenne (un code de travers) |
| `an_image_shrunk_keeps_the_mean_of_its_light` | `image_pane.rs` | la moyenne prise sur les nombres sRGB (128 au lieu de 188) |
| `an_image_shrunk_keeps_its_colour` | `image_pane.rs` | le rouge et le bleu permutés dans le chemin moyenné ; une image à moitié claire posée sur le fond par moitié |
| `an_image_enlarged_keeps_its_pixels_square_unless_smoothed` | `image_pane.rs` | une image agrandie toujours lissée |
| `a_pane_with_no_image_shows_the_empty_state` | `image_pane.rs` | l'état vide non dessiné |
| `an_image_of_the_wrong_length_is_refused` | `image_pane.rs` | une image trop courte acceptée |
| `a_pane_unchanged_is_not_drawn_again_and_a_new_image_allocates_nothing` | `image_pane.rs` | une image neuve des mêmes côtés ne rend pas le volet à redessiner ; l'image copiée dans une mémoire neuve (une allocation) |
| `an_image_prepared_is_only_copied_when_drawn` | `image_pane.rs` | `prepare` qui ne met rien à l'échelle |
| `while_the_size_moves_the_image_is_copied_and_scaled_once_at_rest` | `image_pane.rs` | chaque taille d'un redimensionnement mise à l'échelle |
| `a_copy_while_the_size_moves_takes_the_pixel_under_the_centre_of_each` | `image_pane.rs` | le pixel pris au coin au lieu du centre ; une ligne répétée recopiée à moitié ; la première ligne montrée par la découpe sautée ; une ligne de même largeur que l'image qui oublie les pixels coupés à gauche (huit tailles, dont trois de la largeur de l'image, sans découpe et coupées à gauche, à droite, en haut et en bas) |
| `the_sharp_scaling_and_the_copy_take_the_same_pixel_at_every_size` | `image_pane.rs` | la mise à l'échelle nette qui prend le pixel sous le centre en flottants (4 667 désaccords sous 400 pixels, dont 2 montrés sur 49, pixel 24) ; toutes les paires de côtés jusqu'à 400, depuis le premier pixel et depuis le tiers |
| `a_copy_while_the_size_moves_allocates_nothing` | `image_pane.rs` | une copie de l'image faite pendant le redimensionnement |
| `a_row_copied_lands_within_the_clip_and_allocates_nothing` | `canvas.rs` | une ligne recopiée hors de la découpe |
| `every_value_is_kept_in_places_joined_two_by_two` | `count_curve.rs` | une réunion qui ne double pas les valeurs d'une place (la place d'après une réunion ne garde qu'une valeur) |
| `an_old_peak_stays_after_many_joinings` | `count_curve.rs` | une réunion qui ne garde que la plus haute de la seconde place |
| `the_curve_follows_the_newest_value` | `count_curve.rs` | la plus neuve posée au début de la boîte |
| `the_curve_holds_in_its_box` | `count_curve.rs` | le dessin sans découpe, la hauteur plus grande que la boîte |
| `a_peak_between_two_columns_is_never_lost` | `count_curve.rs` | une seule valeur gardée par colonne de pixels (le pic perdu) |
| `few_values_are_joined_by_a_line` | `count_curve.rs` | un segment qui ne donne que sa dernière colonne (des trous) |
| `a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again` | `count_curve.rs` | les lectures oubliées de ce qui a été dessiné ; une copie de l'anneau à chaque valeur |
| `an_image_scaled_into_a_pane_timed` | `image_pane.rs` | une mesure à la main (`#[ignore]`), comme celle de l'ombre de `paint.rs` : rien n'est jugé |

**7. Ce qui n'est pas fait, et ce qui n'est pas mesuré.**

- **Le coût d'une mise à l'échelle n'est pas publié.** La mesure à la main a tourné sur la machine sous
  une charge de 123 (douze cœurs) : ses chiffres (de quelques millisecondes pour une image de 1920 × 1080
  copiée à pixels gardés, à plus de 100 ms pour une image lissée dans un volet de tout l'écran) ne valent
  rien. Ce qu'on sait sans eux : une grande image mise à l'échelle **sur la boucle** de la fenêtre lui
  coûte une image ; c'est pourquoi `prepare` existe, et **le temps 1 du calibreur doit l'appeler hors de
  la boucle**, avec le décodage du PNG (A1.2 D). Pendant qu'on tire le bord d'une fenêtre, le volet remet
  son image à l'échelle à chaque taille : à mesurer au calme, avec la mire `editor-cadence` (pas 3b) ou
  `bench/editeur-interface-locale`, avant que des images n'arrivent en flot (temps 5, par la surface
  partagée de T-EDI-1, qui ne passera pas par ce chemin du processeur). Le banc qui tranche ce chiffre
  revient à l'agent de mesures.
- **Les commandes** des volets (`editor.calibrator.*` : choisir une disposition, tirer une frontière)
  sont au temps 0 du calibreur (pas 7) : ce lot ne rend que des intentions.
- **L'inversion des volets en arabe** suit celle des panneaux, au pas 5 (écart C 5) : aujourd'hui, le
  début est à gauche.
- **Aucune zone de profilage** : `t3dd_controls` ne dépend pas de `t3dd_profiling` ; les zones de
  l'hôte (`editor.image.panel`, amendement 11, point 9) couvrent le dessin d'un volet.
- **Aucune page du manuel** : ces composants n'ont pas de surface pour la personne avant le temps 0 ;
  ses réglages sont dans la référence générée du registre.
- **Aucun essai en fenêtre** : il se fait à la fin, groupé (consigne de l'agent qui conduit).

**Repris au tour 1 de la relecture complète (2026-12-12).** Le volet d'une image ne garde plus la
passe en travers de l'image entière (environ 71 Mo pour une image 4K dans un volet plein écran) : la
passe en bas avance ligne montrée par ligne montrée, avec un anneau d'autant de lignes qu'une ligne
montrée en prend (environ deux fois le pas, plus deux) ; les poids sont faits par arrondi cumulé (leur
somme vaut 2¹⁴ exactement, sans correction après coup), chaque somme bornée à seize bits ; l'image mise
à l'échelle prend sa taille sans remettre ses pixels à zéro (`Canvas::resize_kept`, ouvert à la crate,
`canvas.rs`) ; `stale` prend le `Look` (pixels gardés ou lissés, fond) ; des côtés dont les octets ne
se comptent pas sont refusés (`ImageRefused::TooLarge`). Les volets gardent le plus petit côté d'un
volet à la pose quand la place en tient deux, la part gardée intacte ; une disposition qui perd une
frontière lâche sa poignée ; le curseur de redimensionnement reste tant qu'une poignée est tenue ; un
mouvement de moins d'un pixel ne rend rien ; un lâcher sans place rend la part gardée ; une part non
finie prend le défaut. La ligne de la courbe est aussi épaisse en travers qu'en hauteur, jamais plus
haute que sa boîte. Le défaut de `controls.look.curve_values` passe à 2 048 (point 4), pour que sa
promesse tienne. Essais neufs, chacun vu rouge avec sa faute posée : `an_image_shrunk_keeps_only_a_ring_of_rows`
(l'image entière gardée), `an_image_shrunk_to_a_few_pixels_keeps_its_white` (18 331 pixels dans 3 :
chaque poids arrondi seul), `an_image_too_large_to_count_is_refused` (un compte qui fait le tour),
`a_share_at_an_end_lays_its_pane_at_the_least_side_and_is_kept` (aucun plus petit côté à la pose ; une
part non finie prise pour zéro), `a_handle_held_keeps_its_bar_moves_by_whole_pixels_and_lets_go_with_its_boundary`
(aucun curseur tenu ; un mouvement de 0,4 pixel rendu ; un lâcher sans place rendant zéro ; une poignée
gardée quand sa frontière disparaît), `a_thick_line_is_thick_across_and_held_by_a_low_box` (une ligne
d'une colonne) ; et dans `a_pane_unchanged_is_not_drawn_again_and_a_new_image_allocates_nothing`, `stale`
aveugle aux pixels gardés ou au fond.

**Repris au tour 2 (2026-12-12).** **`sash.rs` entre au lot** : la poignée gagne `Sash::holds()` (sur le
modèle de `ScrollBar::holds`), que `PaneSplit` lit au lieu d'une marque à lui : le curseur de
redimensionnement reste aussi quand une flèche est pressée pendant un glisser. **Un appui et un lâcher
sur une gouttière sans mouvement n'écrivent aucune part** (au lâcher ou à la perte du focus sans
`Changed` depuis l'appui, `SplitIntent::None`) : la frontière dessinée, tenue au plus petit côté d'un
volet, n'est pas la part gardée ; seuls un vrai déplacement ou un pas au clavier en écrivent une (essai
`a_press_and_a_release_with_no_move_write_no_share`, rouge quand le lâcher rend la frontière dessinée,
`Committed(Across, 0.14)` pour une part de 0). La ligne épaisse de la courbe ne pose plus de blocs qui
se chevauchent : chaque colonne de pixels est remplie une fois, sur l'union des rangées des colonnes de
la courbe qui la couvrent (plus petit haut et plus grand bas, glissants dans un anneau aussi large que
la ligne, réservé une fois et qui ne grandit que pour une ligne plus épaisse) ; essai
`a_thick_line_filled_once_by_column_is_the_line_of_the_blocks` (le même rendu que les blocs, de 1 à 7
pixels d'épaisseur ; vu rouge sur la dernière colonne de la boîte quand la fenêtre glissante était
coupée au bout de la courbe). La doc de `ImagePane::stale` dit que le reste du `Look` et les mots de
l'état vide sont à l'appelant. Le défaut de `curve_values` reste 2 048 ; son origine ne promet plus une
valeur par colonne d'une largeur d'écran (point 4). `TapTable::most` est porté par les deux tables, lu
par celle des rangées seulement : sa doc dit pourquoi.

**Repris au tour 3 (2026-12-12).** `CountCurve::new` prend le `curve` du `Look` (le nombre de valeurs et
l'épaisseur de la ligne) et réserve dès sa création l'anneau des rangées pour cette épaisseur : dessinée
avec elle ou une plus fine, la courbe n'alloue rien, dès son premier dessin ; une ligne plus épaisse
(une autre densité, un réglage changé) le fait grandir une fois. L'essai
`a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again` compte dès le
premier dessin (rouge quand l'anneau se réserve au premier dessin). La ligne épaisse ne calcule que les
colonnes de pixels de la boîte. Chaque appui que prend une poignée repart sans mouvement, même après un
lâcher perdu (essai `a_press_and_a_release_with_no_move_write_no_share`, étendu, rouge quand seul le
passage de lâchée à tenue efface le mouvement) ; les docs de `SplitIntent::Committed` et de
`PaneSplit::event` disent qu'un lâcher, ou une perte du focus, sans mouvement depuis l'appui rend
`SplitIntent::None`.

**Repris après la conformité (2026-12-12).** La courbe garde toute la durée du volet en mémoire
fixe, ses places réunies deux à deux quand elles sont toutes prises (point 3 ; essais
`every_value_is_kept_in_places_joined_two_by_two` et `an_old_peak_stays_after_many_joinings`, ce dernier
rouge quand une réunion ne garde que la plus haute de la seconde place). **Pendant qu'on redimensionne,
rien de lourd sur la boucle** : tant que la taille du volet bouge d'un dessin à l'autre, l'image déjà mise
à l'échelle est seulement recopiée à la nouvelle taille, chaque pixel le plus proche, et le volet reste
à redessiner ; dessinée de nouveau à une taille qui ne bouge plus, l'image est mise à l'échelle une
fois (ou par `prepare`, hors de la boucle) ; essai
`while_the_size_moves_the_image_is_copied_and_scaled_once_at_rest` (aucune mise à l'échelle pendant
une suite de tailles, une seule au repos ; rouge quand chaque taille est mise à l'échelle).
`pane_split` et `curve_values` déclarent leur prise d'effet (`reload(resource(…))`), `pane_split` vient
du raisonnement, `pane_least` et `curve_line` ont une borne basse d'un point, l'origine de
`curve_values` ne suppose aucune cadence ; `TENT_REACH` est dit choix fixé du filtre (le contrôle des
valeurs en dur n'admet que les sortes `math`, `format`, `standard` et `structure` : il est marqué
`structure`, sa phrase dit le choix et sa raison) ; une part non finie prend le défaut compilé du
réglage, et la doc de `PaneSplit::new` le dit ; chaque conversion `as` qui reste porte sa phrase
d'invariant ; le tableau de `widgets.rs` cite `prepare`, `set_layout`, `set_share` et `focus` ; la doc
des deux modules dit qu'un « volet » est ici une part d'un onglet, pas une fenêtre du système
(`t3dd_editor/src/panes.rs`). Le lot attendait, pour sa fusion, l'accord du mainteneur sur `mires.md`
amendement 1 (dit par la conformité, porté par l'agent qui conduit) : il est donné, questionnaire du
2026-12-12 (DEC-315).

**Repris à la reprise du lot (2026-12-12).** `develop` fusionné dans la branche (les amendements 16 et
17 gardés à leur place, après celui-ci ; aucun composant de L3 ni de L2b n'est réécrit ici : ce lot
n'emploie ni `Slider`, ni `SliderField`, ni les mots d'une ligne de propriété). Le numéro 15 relu libre
sur toutes les branches (14 sur `lot/doublons-28-petits`, 16 et 17 sur `develop`). **La copie faite
pendant un redimensionnement** (relue au tour 1 de la reprise) :
- **chaque pixel est celui sous son centre**, comme la mise à l'échelle nette le prend
  (`TapTable::lay`) : la colonne du pixel `x` de `largeur` montrés, depuis une image large de `l`,
  vaut `⌊(2x + 1)·l / (2·largeur)⌋`, et la ligne de même ; l'image ne saute plus d'un demi-pixel
  quand la mise à l'échelle nette arrive au repos (décision de l'agent qui conduit) ;
- **aucune division par pixel** : le long d'une ligne, la colonne avance du quotient et du reste de
  `2·l` sur la base `2·largeur` (un analyseur différentiel en entiers, la méthode des tracés à pas
  entiers : une addition et, quand le reste déborde, un pas de plus ; « Digital differential analyzer
  (graphics algorithm) », Wikipédia, lu le 2026-12-12), la même colonne que la division, une seule
  division par ligne (une division de 64 bits par pixel en coûtait de l'ordre de dix millions par image
  pour un volet de tout un écran de 4 112 × 2 658 pixels) ; une ligne aussi large que l'image est
  copiée d'un bloc ;
- **une ligne de l'image répétée en hauteur est recopiée** de la ligne peinte juste au-dessus, d'une
  copie dans la mémoire de la toile (`Canvas::copy_row`, ouvert à la crate dans `canvas.rs`, sans
  allocation), sans refaire le pas ;
- **les lignes que cache la découpe ne sont pas calculées** : la boucle part de la première ligne
  montrée et s'arrête à la dernière (`Canvas::clip_rows`) ;
- une place trop grande pour se compter (`checked_mul`) saute sa ligne ;
- **la règle du pixel sous le centre ne s'écrit qu'une fois** (conformité de la reprise) : `under_centre`
  la calcule en entiers, et la mise à l'échelle nette (`TapTable::lay`) comme la copie (`Centres`, le pas
  le long d'une ligne et d'une colonne) la prennent toutes deux ; elles donnent toujours le même pixel,
  et l'image ne saute pas quand la copie laisse la place à la mise à l'échelle au repos. Chaque
  conversion `as` du lot porte sa phrase d'invariant ; celles des essais, une phrase par module.

Essais `a_copy_while_the_size_moves_takes_the_pixel_under_the_centre_of_each`,
`a_copy_while_the_size_moves_allocates_nothing` et `a_row_copied_lands_within_the_clip_and_allocates_nothing`
(au point 6, chacun vu rouge avec sa faute posée).

**8. Ce que cet amendement touche.** Le §3.5 gagne trois composants à sa liste (`PaneSplit`, `ImagePane`,
`CountCurve`) ; le §9 gagne les cinq lignes du point 4 ; la ligne `composants-calibreur` du §14.2 garde
son contenu et sa place, ses fichiers lus selon le point 2. Le statut et le bloc « Validation » ne
changent pas.

### Amendement 16 — le pas 2 : l'inventaire des gestes, les données gardées, les commandes neuves, les menus et raccourcis en données (2026-12-12)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `editeur-commandes` (pas 2, branche `lot/editeur-commandes`, partie de `develop` à `2448fe18f`), le 2026-12-12, **avant de coder**, comme la ligne du pas 2 le demande |
| **Nature** | **validé par l'agent qui conduit le 2026-12-12 (DEC-233), après cinq tours de la relecture complète, la conformité finale et la relecture de ses retouches, et le contrôle complet du lot** ; amendement de précision : il écrit l'inventaire que le §9 demande au départ du pas 2, et comment le lot tient chaque part de sa ligne là où le design ne le disait pas ; **aucune promesse n'est retirée** (DEC-264) ; quatre réglages neufs, déclarés et montrés dans la fenêtre Réglages (`editor.chart.column_most`, `editor.recent_projects_most`, `editor.collections_most`, `editor.scroll_unknown_most` : la table « Réglages » du §9 les reçoit, point 10), une feature neuve de la crate (`self-test`, point 10), aucune dépendance neuve, aucun `unsafe`. Les numéros 14 et 15 sont pris (`lot/doublons-28-petits`, `lot/composants-calibreur`) : 16 est le premier libre sur toutes les branches, relu le 2026-12-12 |
| **Validé par** | — |

**Point 1 — l'inventaire complet des gestes sans commande** (lu à `2448fe18f` : chaque `Hit` de `ui.rs` et sa suite dans `app.rs` `play`, chaque intention rendue par un composant et lue par `app.rs`, `panels.rs`, `documents.rs`, `view_tools.rs`, `editor_windows.rs`, `config.rs`, chaque ligne de `shell::MENUS` et de `sysmenu.rs`, chaque touche de `command.rs` `KEYS`, chaque événement de fenêtre de `app.rs` `window_event`, `settings_event`, `editor_window_event`, `panel_window_event`). Il **remplace** le tableau « Les gestes encore sans commande » du §9 et le complète ; chaque ligne d'avant y est. **Dix-neuf gestes ; douze commandes neuves ou étendues (dix neuves, deux étendues)** :

| # | Geste | Où dans le code (`2448fe18f`) | Commande au pas 2 |
|:-:|-------|-------------------------------|-------------------|
| 1 | ouvrir un document : la carte d'un récent (son bouton, sa tuile ouverte), `Fichier › Documents récents`, `--open document.N` | `app.rs` `play` (`Hit::RecentOpen`), `menu_event` (`sysmenu::recent_of`), `panels.rs` `library_tiles_event` (`TileIntent::Open`) → `Documents::open_document` | `editor.document.open {document}` (neuve) |
| 2 | choisir l'onglet d'un document (la bande, la liste du débordement) | `documents.rs` `event_band`, `event_surface` (`TabIntent::Choose`) | `editor.document.choose {tab}` (neuve) |
| 3 | fermer l'onglet d'un document | `documents.rs` `event_band` (`TabIntent::Close`) | `editor.document.close {tab}` (neuve) |
| 4 | tirer une poignée entre deux zones | `app.rs` `give_sash`, qui écrit `session.editor.layout.sizes` | `editor.layout.size.set {edge, size}` (neuve), un appel par image pendant le geste |
| 5 | replier ou rouvrir une section d'un panneau (propriétés, réglages du jeu, qualité, génération), toutes d'un coup (le bouton de la tête), la famille des récents de l'accueil, une catégorie de la palette | `app.rs` `play` (`Hit::Fold`, `Hit::FoldAll`, `Hit::RecentFold`), `panels.rs` `Folds::toggle`, `FoldPlaces::fold_all`, `Shelves::fold_all` | `editor.fold.set {panel, section, open}` (neuve) ; le bouton « tout » en joue une par section |
| 6 | un choix gardé par une liste d'une barre d'outils de la vue : le mode, le pas de la grille, de l'angle, de l'échelle | `view_tools.rs` `ViewTools::chose` (`self.chosen.mode`, `self.chosen.numbers`, `ToolAsk::None`) | `editor.view_tool.set {list, line}` (neuve) |
| 7 | montrer les fichiers en grille ou en liste ; la taille de leurs tuiles | `app.rs` `take_bar` (`BarIntent::View`, `BarIntent::Tile`) | `editor.files_view.set {grid, tile}` (neuve) |
| 8 | créer une collection (le « + » de la colonne des dossiers) | `app.rs` `give_folders` (`inputs.collections.push`) | `editor.collection.create {name}` (neuve), rend son rang |
| 9 | la valeur d'une liste d'un panneau qui ne porte pas de réglage du moteur (l'ordre de l'arbre, la famille et l'opération de la génération, la vue du jeu…) | `app.rs` `choose_in_list` (`inputs.list_chosen`) | `editor.field.choose {field: "list.<nom>", value}` (neuve) |
| 10 | le fichier choisi dans un champ de fichier (le ciel de la scène, les fichiers des réglages du jeu) | `app.rs` `take_asset` (`inputs.asset_chosen`) | `editor.field.choose {field: "asset.<rang>", value}` |
| 11 | le modèle de la génération | `app.rs` `give_focused` (`Hit::Model`, `inputs.model_chosen`) | `editor.field.choose {field: "model", value}` |
| 12 | la valeur validée d'un champ d'un formulaire d'exemple (génération, personnage, qualité, monde, effets, ciel, HLOD) | `panels.rs` `give_form` (l'intention de `Form::event_form` jetée) | `editor.field.choose {field: "form.<rang>.<champ>", value}` à `Committed` et `Cancelled` ; ce qui est tapé avant reste au champ |
| 13 | la sorte et le modèle choisis d'une bibliothèque (l'accueil, la bande), la catégorie de la palette | `panels.rs` `library_column_event`, `library_tiles_event` (`view.kind`, `view.template`) ; `Shelves` (sa catégorie) | `editor.field.choose {field: "library.<place>.kind"`, `"library.<place>.template"`, `"palette.category", value}` |
| 14 | tenir ou lâcher un axe d'un vecteur (le cadenas d'un axe, gardé par entité) | `app.rs` `give_vector` (`VectorIntent::Held`, `inputs.held_axes`) | `editor.field.choose {field: "axis_held.<axe>", value, entity}` : le champ `entity` est l'argument de l'entité, facultatif ailleurs |
| 15 | faire défiler un panneau autre que l'arbre de la scène (la palette, les propriétés, les réglages du jeu, la qualité, les dossiers et la liste des fichiers, les tuiles, le journal, l'historique, les formulaires) | `app.rs` `wheel`, `panels::Scroll::by`, les `ScrolledTree` et `Tiles` de chaque panneau | `editor.scroll.move {panel, lines}` étendu (le panneau en argument ; sans lui, l'arbre de la scène, comme avant) |
| 16 | ouvrir un dossier de projet | aucun geste ne le joue à `2448fe18f` : la ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` sont grises (`shell.rs`) | `editor.project.open {folder}` (neuve) ; la ligne du choix du projet l'appelle avec le dossier que la boîte du système rend (`asks.rs`) ; la lecture du dossier se fait hors de l'image (le fil de lecture d'`editor_windows.rs`) ; le projet ouvert entre en tête des récents, qu'il garde |
| 17 | la page, la recherche et la ligne de la fenêtre Réglages : une page choisie dans sa liste, une recherche tapée, `Aide › Raccourcis` qui ouvre la page des raccourcis, `--settings <page>`, `--open <ligne>` | `config.rs` `Config::choose`, la recherche ; `app.rs` `menu_event` (`self.config_page = Some(PageId::Shortcuts)`), `follow_settings` (`config_page`, `config_press`) | `editor.settings.open {page?, search?, name?}` étendu (une seule extension, accordée avec `editeur-reglages.md` §9 et son amendement 2, point 16) |
| 18 | les événements de fenêtre qui changent ce que l'éditeur garde : le plein écran pris ou quitté par le bouton vert du système ; la fenêtre Réglages, une fenêtre de l'éditeur fermées par leur bouton du système ; une fenêtre qui ne s'ouvre pas | `app.rs` `fullscreen_from_window` (`editor.fullscreen = filled`), `follow_settings` (`settings_open = false`), `follow_windows` (`windows[place] = false`), `close_*_by_system` | les commandes qui existent : `editor.fullscreen.set`, `editor.settings.close`, `editor.window.set {open: false}` |
| 19 | **la remise en place d'un geste abandonné au début de la fabrication d'un monde** | `app.rs` `give_up_edits`, `GivenUp::put_back` | **aucune** : la seule exception (amendement 1, point 1 (a)), nommée par l'essai, levée au pas 6 |

**Ce qui n'est pas une action** (le §9 le dit ; le lot le précise sur ce qu'il a lu) : le survol, le focus et la zone qui a la main (`hand.rs`, `editor.focused`), une liste ou un menu ouvert, les touches tapées dans un champ avant sa validation, la poignée tenue ; **les champs d'une boîte de dialogue que l'éditeur oublie en la fermant** (la fenêtre « Nouveau document » : sa sorte, son modèle, son nom, son dossier, tant que sa création n'existe pas ; la recherche de la fenêtre Modules ; l'ordre du tableau des Licences) ; la tuile sous le pointeur et la carte d'un récent choisie avant d'être ouverte ; les volets de la barre d'état. Ce que l'éditeur garde au-delà du geste ou de la boîte est une donnée gardée, écrite par une commande.

**Point 2 — les données gardées ne s'écrivent que dans l'application d'une commande.** Elles passent dans une seule structure, `Kept` (`session.rs`), champ privé de `Editor` : la lecture par `Editor::kept()` (partout), l'écriture par `Editor::kept_mut(Writ)` seulement. `Writ` est un jeton vide dont le seul constructeur est privé à `command.rs` : seuls les gestionnaires des commandes en font un. **Le compilateur garde la règle** : une écriture hors d'une commande ne compile pas. `Kept` tient l'entité choisie, l'outil, les panneaux ouverts, la disposition et ses tailles, la vue agrandie, le défilement de chaque panneau, la racine de l'arbre, les branches des dossiers, le dossier et son ordre, la façon de compter du compteur, le plein écran, les recherches, la fenêtre Réglages et ce qu'elle montre, les fenêtres de l'éditeur, les modules, les parties de la scène, les filtres du journal ; et, neufs, les documents (ouverts, choisi, récents), les sections repliées, les choix des barres de la vue, la vue des fichiers, les collections, les valeurs des champs d'exemple, les axes tenus, le projet et ses récents. **Restent hors de `Kept`**, écrits par la boucle, parce qu'ils ne sont pas un choix de la personne : la caméra pour ce qui suit la fenêtre (son objectif, `set_lens`) et le réglage (sa vitesse au changement de `editor.navigation.fly_speed`), la profondeur de l'historique (son réglage) et le document devant (qu'il lit des documents gardés), le monde demandé et le monde en fabrication, le focus, les demandes à la boucle qu'elle consomme (ramener une fenêtre devant, vider le journal). **L'essai** `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (`selftest.rs`) : l'auto-essai compare, à chaque image, une copie de `Kept` et la version des éditions du monde à celles de l'image d'avant ; un changement sans aucun appel appliqué depuis fait échouer l'auto-essai en nommant le geste, sauf l'image où une remise en place a eu lieu (la seule exception, nommée) ; l'essai unitaire joue cette règle sur des images données, la faute posée (un changement sans appel) rouge, l'exception verte. L'auto-essai en fenêtre la joue sur chaque geste de son script, à la passe groupée.

**Point 3 — les commandes neuves.** Toutes de classe `control`, aucune destructrice, aucune ne s'annule (ce sont des données de l'éditeur, jamais d'un document : §2, Q-2 à Q-5) ; chacune a son plan d'essai à blanc, qui refuse comme l'application refuserait et dit en une ligne ce qui changerait ; chacune a son essai, vu rouge avec sa faute posée puis vert.

| Commande | Arguments | Refus | Effet |
|----------|-----------|-------|-------|
| `editor.document.open` | `document` (rang parmi les documents du projet) | `editor.unknown` | ouvre le document, ou choisit son onglet s'il l'est ; il passe en tête des récents |
| `editor.document.set_chosen` | `tab` | `editor.unknown` | choisit l'onglet |
| `editor.document.close` | `tab` | `editor.unknown` | ferme l'onglet ; le suivant est choisi à sa place, sinon le précédent ; aucun : l'accueil |
| `editor.layout.size.set` | `edge` (le rang de la poignée, `ui::Edge::ALL`), `size` (points pour une colonne et la bande basse ; part de 0 à 1 pour un partage de moitiés) | `editor.unknown`, `editor.bad_size` (hors des bornes de la charte : `column_least` à `column_most`, `split_range`) | règle la taille ; la disposition suit à l'image ; pendant le geste, la zone suit le pointeur à l'écran aussitôt (l'écho, hors de `Kept`, comme le texte tapé avant validation) et un seul appel part par image (le dernier point, comme la caméra, amendement 11 point 4) |
| `editor.fold.set` | `panel` (rang ; `PANEL_COUNT` : l'accueil), `section` (0 à 31 : un bit d'un mot, une borne fixe de structure ; au-delà, refusé aussitôt par les bornes des arguments), `open` | `editor.unknown` | replie ou rouvre la section |
| `editor.view_tool.set` | `list` (le rang de la liste dans la barre du haut de la vue), `line` | `editor.unknown` | garde le choix de la liste (le mode, le pas de la grille, de l'angle, de l'échelle) |
| `editor.files_view.set` | `grid`, `tile` (côté des tuiles en points ; 0 : celui de la charte ; sinon de `controls.look.tile_least` à `tile_most`) | `editor.bad_size` | la façon dont le panneau des fichiers les montre |
| `editor.collection.create` | `name` | `editor.no_name`, `editor.full` (les collections gardées tiennent `editor.collections_most`) | une collection neuve, rendue par son rang (`{rank}`) |
| `editor.field.set` | `field` (le nom du champ, table du point 1, lignes 9 à 14 : `list.generation.family`, `form.0.1`…), `value` (en mots : un rang, un nombre, un texte, `true`), `entity_index` et `entity_generation` (pour un axe tenu ; zéro : aucune entité) | `editor.unknown_name` (aucun champ de ce nom), `editor.setting_refused` (une valeur qui ne lui va pas), `editor.gone` | la valeur du champ ; un champ qui porte un réglage du moteur n'est pas un des siens : il s'écrit par `setting.set` (refusé ici, son nom dit) |
| `editor.project.open` | `folder` ; `opened` (`false` par défaut : la fenêtre seule le dit `true`, une fois le dossier lu) | `editor.no_name` ; `editor.not_read` (`opened` pour un dossier que la fenêtre n'a pas lu) ; un dossier illisible, dit au journal à la lecture, hors de l'image | sans `opened` : le dossier demandé, lu hors de l'image ; avec : le projet lu entre en tête des récents, le choix et le défilement du navigateur repartent ; l'hôte y démarre à l'ouverture suivante |
| `editor.recent_project.remove` | `folder` | `editor.no_name`, `editor.unknown_name` (aucun récent de ce dossier) | le projet quitte les récents ; la fenêtre l'appelle pour un récent dont le dossier n'existe plus, comme « Ouvrir récent » des systèmes |
| `editor.scroll.move` (étendue) | `panel?` (rang ; sans lui : l'arbre de la scène), `lines` | `editor.unknown`, `editor.bad_size` (un nombre de lignes qui n'en est pas un) | fait défiler la place de `lines` lignes de la molette, depuis la place montrée, bornée à sa fin (ou à `editor.scroll_unknown_most` tant qu'elle n'est pas connue) |
| `editor.settings.open` (étendue) | `page?` (le nom d'une page, `page_named`), `search?`, `name?` (le nom d'une ligne : sa page, défilée jusqu'à elle, le focus sur son contrôle), `in_place` (`false` par défaut ; `true` : la fenêtre ouverte reste où elle est, ce que la fenêtre demande pour elle-même) | `editor.unknown_name` (aucune page, aucune ligne de ce nom — pour une ligne du moteur avant le schéma, gardée puis jouée à sa venue, `editeur-reglages.md` amendement 2 point 16) | ouvre la fenêtre, ou la ramène devant, sur ce qu'elle nomme ; sans argument, comme aujourd'hui |

L'essai `open_by_name_scrolls_to_the_line_and_focuses_it` (`config.rs`) : la fenêtre ouverte par le nom d'une ligne, sans être montrée, est sur la page de la ligne, défilée de façon que la ligne soit entière dans la vue, et le focus est sur son contrôle ; faute posée : le défilement oublié, rouge. `--settings <page>` et `--open <ligne>` passent par cette commande ; `--open` d'une ligne du moteur avant le schéma est **gardée, puis pressée** : son nom attend la venue du schéma (amendement 2 d'`editeur-reglages.md`, point 16), puis la ligne est pressée comme celle d'une liste de l'éditeur (le geste de `--open`, le point de la ligne de commande de `play_as_a_person`).

**Point 4 — la table des menus et des raccourcis en données de commandes** (§3.3, Q-11 ; `commandes.md` §3.10). Chaque `Action` dit sa commande par sa `CommandRef` (la constante `REF` que la macro des commandes engendre : une commande forcément inscrite), plus par un texte : `Action::command()` ; `Action::request` en prend le nom. La table des menus (`shell::MENUS`), les touches (`KEYS`), les actions qu'une touche joue (`BOUND`), les barres de la vue, les menus du clic droit et le choix du projet ne nomment que des actions, donc des commandes. **La parité interne** : l'essai `every_row_key_and_button_names_a_command_of_the_registry` parcourt toutes ces liaisons et résout chacune par le registre gelé (`Registry::resolve`) ; une liaison qui ne résout pas une commande inscrite le fait échouer (la faute posée : une `CommandRef` d'un nom absent). **Le raccourci par son nom** (PIL-1, la ligne d'`editor.shortcut.set` au §9) : chaque action qu'une touche joue a un nom stable, celui de sa commande, suivi de `:` et d'une variante quand deux actions jouent la même commande (`editor.camera.step:forward`, `editor.tool.set:move`, `editor.camera.move:turn_left`) ; `editor.shortcut.set {action}` prend ce nom (un nom inconnu : `editor.unknown`) ; le fichier des raccourcis s'écrit par noms (version 2) et lit encore la version 1 (par numéros, qui ne changent pas), pour que les raccourcis d'une personne ne se perdent pas.

**Point 5 — les directions du vol lues par la touche physique** (amendement 1, point 2 (a), ce qui la lève ; codé, point 9). Une direction se lit par la place de la touche sur le clavier (`KeyEvent::physical_key`, documentation de winit 0.30.13, relue le 2026-12-12) et par ses modificateurs **moins la touche d'accélération** (`editor.navigation.boost_key`). La capture d'une direction garde la place de la touche pressée (son signe sur la disposition de référence, `place_sign`), non le signe qu'elle tape : sous une disposition AZERTY, la touche à la place de W reste « avant ». **Admise** : toute combinaison sans ⌘ ni Contrôle (une lettre, un chiffre, un signe, avec ou sans Option ou Maj, quand ni l'une ni l'autre n'est la touche d'accélération). **Refusée**, dits à la page et par `editor.bad_keys` comme aujourd'hui : une combinaison avec ⌘ ou Contrôle, et une qui tient la touche d'accélération — **les deux refus que l'amendement 1 soumet au mainteneur (§13.4), inchangés** ; l'écart du §13.1 se réduit à eux. EX-32 reste « en partie » jusqu'à sa réponse.

**Point 6 — la remise en place d'un geste abandonné** reste la seule écriture sur le monde hors d'une commande (amendement 1, point 1 (a)) : la boucle note l'image où elle a lieu (`given_back`), que l'essai du point 2 nomme comme sa seule exception ; toute autre écriture le fait échouer.

**Point 7 — `preview` → `editor`.** Le module du registre, les noms des commandes, des types de leurs arguments (`editor.entity_args`…), des codes d'erreur (`editor.making`…), les essais, le journal des événements, les commentaires et les textes d'origine des réglages (« la valeur de l'aperçu » devient « la valeur de la première version de l'éditeur ») ; le module Rust des commandes s'appelle `commands` (`command::commands::SET`), pour ne pas prendre le nom du module `crate::editor`. Aucun alias : l'ancien nom part dans le lot. Critère : aucune occurrence du mot dans `crates/t3dd_editor`.

**Point 8 — les sources de la méthode (DEC-313)**, lues le 2026-12-12 :

- *Menus et raccourcis comme données qui nomment une commande.* Visual Studio Code, `contributes.keybindings` et `contributes.menus` (https://code.visualstudio.com/api/references/contribution-points) : « Contribute a key binding rule defining what command should be invoked when the user presses a key combination », et un élément de menu « contains the command that should be invoked when selected and the condition under which the item should show » ; Zed, *Key bindings* (https://zed.dev/docs/key-bindings) : « Almost all of Zed's functionality is exposed as actions », une touche liée à une action par son nom, ses arguments en tableau (`["workspace::ActivatePane", 0]`). Nous faisons de même, et plus : la liaison est une constante engendrée (elle ne peut pas nommer une commande absente), l'essai de parité la résout par le registre, et le nom d'un raccourci est celui de sa commande, que le terminal, MCP et UTCP appellent.
- *L'annulation des gestes continus et les journaux d'actions rejouables.* Qt, `QUndoCommand::mergeWith` et `id()` (https://doc.qt.io/qt-6/qundocommand.html) : la compression de commandes de même identité, l'annulation de la commande fondue valant celle des deux ; Godot, `UndoRedo.MERGE_ENDS` (https://docs.godotengine.org/en/stable/classes/class_undoredo.html) : « Keeps only the first action's "undo" operations and the last action's "do" operations. Useful for sequential changes to a single value » ; Blender, les drapeaux des opérateurs (https://docs.blender.org/api/current/bpy_types_enum_items/operator_type_flag_items.html) : `REGISTER` (« Display in the info window »), `UNDO_GROUPED` (« Push a single undo event for repeated instances of this operator »). Ce lot en retient : un geste continu de l'éditeur (une poignée tirée) envoie **un appel par image, le dernier état**, et ne pose **aucun pas d'annulation** (une donnée de l'éditeur ne s'annule pas) ; chaque appel est au journal des appels, si bien que le rejeu redonne la même disposition (PIL-8). La fusion des pas d'un geste d'un document (la poignée d'une entité) reste au pas 6, sur les transactions de `commandes.md` §3.8, qui la font par le moteur.

**Point 9 — ce que le code a fixé (2026-12-12), là où les points 1 à 8 disaient autrement.**

- *Deux noms changent, par la grammaire des commandes* (`commandes.md`, `t3dd_command::grammar::VERBS` : « each verb has one meaning, and the list grows only by amendment ») : `choose` n'est pas un verbe. `editor.document.choose` s'appelle **`editor.document.set_chosen`** (la forme `verbe_objet`, comme `editor.camera_target.set_chosen`), et `editor.field.choose` s'appelle **`editor.field.set`**. Rien d'autre ne change : arguments, refus, effets du point 3.
- *Les codes.* Quatre codes neufs, chacun avec ses mots en quinze langues (`labels.rs`) : `editor.bad_size` (une taille qu'une poignée, une tuile ou un défilement ne prend pas ; `RefusedSize`), **`editor.unknown_name`** (aucun champ, aucune page, aucune ligne, aucune action qu'une touche joue de ce nom ; `editor.unknown` reste pour un numéro ; `RefusedUnknownName`), `editor.full` (une liste gardée à son maximum ; `RefusedFull`) et `editor.not_read` (un projet dit lu que la fenêtre n'a pas lu ; `RefusedNotRead`). Le tableau du point 3 les porte.
- *`editor.field.set`* porte `field`, `value` et, pour un axe tenu, `entity_index` et `entity_generation` (zéro : aucune entité), l'argument facultatif d'une entité n'existant pas dans la réflexion des arguments ; la valeur refusée répond `editor.setting_refused`, un axe tenu sans entité ou pour une entité partie `editor.gone`. Les valeurs d'un formulaire s'écrivent en mots : `true`, un nombre, un texte, `#rrggbb`, deux nombres séparés d'une espace pour une étendue.
- *`editor.scroll.move`* : `panel` est facultatif (sans lui, l'arbre de la scène, en rangées, comme avant) ; les autres places défilent en lignes de la molette (une ligne, un contrôle de haut), gardées par place ; après les panneaux viennent la colonne des dossiers du navigateur, puis la bibliothèque de l'accueil. **Toutes branchées** (la molette, et la barre de chacune qui en a une) : la palette, les propriétés, les réglages du jeu, la qualité, la génération, la liste et les tuiles du navigateur, sa colonne des dossiers, les tuiles de la bibliothèque de la bande et de l'accueil, le journal (vers ses lignes plus anciennes) et l'historique (en remontant depuis sa fin). Le journal, l'historique et la génération ne défilaient pas avant ce lot : ils montraient ce qui tenait ; ils défilent désormais, bornés à leur fin. Le panneau des problèmes est un état vide : rien à faire défiler. Une seule règle montre une place telle que gardée, après un geste et après une commande. Essais : `every_place_that_scrolls_keeps_its_own_scroll_by_the_command` et `the_history_and_the_generation_are_drawn_scrolled_as_kept`.
- *`editor.settings.open`* : `page`, `search` et `name` sont des `Option<String>` ; une page choisie dans la liste de la fenêtre, une recherche tapée y passent (la fenêtre les montre aussitôt, la commande les garde). `--settings <page>` l'appelle ; **`--open <ligne>` garde son geste** : après la commande qui ouvre la fenêtre, il presse la ligne (ouvrir sa liste est le geste d'une personne, pas une donnée gardée), comme avant ; aller à une ligne par son nom, sans rien ouvrir, est `name`.
- *Les menus et raccourcis* : chaque action nomme sa commande par la constante `REF` que la macro engendre (`commands::<Gestionnaire>Command::REF`), les gestionnaires étant `pub(crate)` pour que leur type se nomme hors du module ; le module Rust des commandes s'appelle `commands`. Les noms des actions qu'une touche joue sont écrits une fois, avec la liste (`BOUND_LIST`).
- *Les données gardées hors de `Kept`, écrites ailleurs qu'une commande, nommées* : ce que les fichiers de la personne rendent à l'ouverture (`Editor::restore_kept`, avant toute commande, contrôlé en débogage) ; l'entité choisie qui suit sa poignée neuve quand un monde fait par sa commande arrive de son fil (`Editor::carry_chosen`, la même entité) ; les raccourcis de la séance (`Session::shortcuts`), écrits par `editor.shortcut.set` et lus du fichier à l'ouverture. L'auto-essai admet l'image où arrive un monde fait par sa commande (la fin de cette commande), en plus de la seule exception du point 6.
- *Les fichiers hors de la ligne du pas 2*, pour une ou quelques lignes, dits ici faute d'avoir pu le demander avant : `editor.rs` (`Sizes::of`, `Sizes::with`, la règle unique d'une taille de poignée), `labels.rs` (deux refus), `guard.rs` (la première ligne du fichier des raccourcis, version 2), `engine_settings.rs` (un essai), et pour les seuls mots `preview` : `settings.rs` (le réglage `editor.chart.library_preview` devient `editor.chart.library_chosen`), `theme.rs`, `args.rs`, `sysmenu.rs`, `presenter.rs`, `ui.rs`, `navigation.rs`, `swarm.rs`, `history.rs`, `sample_data.rs` ; dans `t3dd_controls` : `widgets/category.rs` (`Shelves::categories`, `folded`, `set_folded`, `show`, `query` hors des essais, `set_query`, `offset`, `scroll_to` : ce que l'hôte garde de la palette, rendu) et l'export de `FormIntent` (`widgets.rs`) ; `docs/help/en/editor/editor.md`. Les tours de relecture ont touché aussi, pour une ou quelques fonctions chacun : `asks.rs` (la boîte du système d'un dossier), `shell.rs` et `sysmenu.rs` (Fichier › Ouvrir un projet, Fichier › Projets récents), `selftest.rs` (la barrière `self-test`), `Cargo.toml` de la crate (la feature `self-test`) ; dans `t3dd_controls` : `widgets/form.rs` (`Form::editing`), `widgets/number.rs` (`NumberField::is_pressed`, un clic lâché hors du champ abandonné), `widgets/scroll.rs` (`scroll::most`, `Rows::most`), `widgets/folders.rs` et `widgets/menu.rs` (`scroll::bounded`), `widgets/tree.rs` (la fin rendue par le dessin), `widgets/composed_tests.rs` (leurs essais).
- *Le point 5, codé.* Une direction se lit par la place de sa touche (`command::placed_key`, la table `PLACE_SIGNS` des lettres, des chiffres et de la virgule, sans allocation ; sinon une touche nommée). La capture d'une direction reçoit cette place (`Config::capture_takes_places`). `may_hold` lit `editor.navigation.boost_key`, comme la fenêtre, la commande et la lecture du fichier. Les mots de `ShortcutKeyAlone` disent la règle neuve dans les quinze langues. Les essais de l'ancienne règle sont mis à jour ; essais neufs : `a_way_of_the_flight_is_read_by_the_place_of_its_key`, `a_way_of_the_flight_is_given_any_keys_but_command_control_and_the_boost`, `a_way_of_the_flight_captures_no_key_held_with_the_boost_and_warns_of_it`, `a_file_giving_the_flight_keys_held_with_the_boost_leaves_them_out`.
- *`editor.project.open {folder}`, codé*, sur le redémarrage de l'hôte de L1 d'`editeur-reglages.md` (amendement 2, point 13). La commande garde le dossier demandé et les projets ouverts, le plus récent d'abord ; elle refuse un dossier non nommé (`editor.no_name`). Le dossier se lit hors de l'image, sur un fil à lui (`project-reader`, un à la fois, rejoint dès sa réponse ; à la fermeture, il est lâché sans être attendu : il ne fait que lire un dossier, n'écrit rien, et sa réponse ne trouve plus personne ; il s'ajoute aux fils du §5). Lu, le navigateur montre le projet et `editor.project.path` est écrit pour lui : l'hôte démarre dessus **à l'ouverture suivante** de l'éditeur, par le redémarrage du point 13. Un dossier illisible est refusé au journal avec le message du système. Essai sans fenêtre : `a_project_is_opened_by_its_command_and_a_folder_that_is_no_project_is_refused`. **Ce qui reste, au pas suivant** :
  - redémarrer l'hôte pendant que l'éditeur tourne. L'attente bornée du point 13 se fait avant la première image ; la faire pendant la marche demande de quitter l'hôte hors de l'image (la demande H à `core.md`) : **inscrit au pas 8 `editeur-fenetre`** (§14.2), le seul report qui reste.

  La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) ouvrent désormais la boîte du système d'un dossier (`asks::folder`, `rfd`, sans attente : la boucle lit sa réponse à chaque tour), qui appelle `editor.project.open` ; `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord (point 10).

  La commande sert dès maintenant au terminal (pas 3).

**Point 10 — ce que les deux relectures complètes ont fait corriger (2026-12-12).**

- *Les codes déclarés.* Chaque commande du pas 2 déclare les codes qu'elle rend (`errors(...)`), pour que le relevé d'un appel garde leur rang (essai `every_code_the_new_commands_refuse_with_is_declared`).
- *Les bornes hautes, par des réglages déclarés.* Une poignée ne règle aucune colonne plus large que `editor.chart.column_most` (réglage neuf, 8 192 points par défaut). Une tuile ne prend aucun côté au-delà de `controls.look.tile_most`, et un côté à 0 garde celui de la charte. Les projets récents sont gardés dans la limite de `editor.recent_projects_most` (16) : au-delà, le plus ancien est oublié. Les collections sont gardées dans la limite de `editor.collections_most` (256) : au-delà, une collection neuve est refusée par un code à elle, `editor.full`, et le plan refuse par la même règle que l'appel (`collection_room`). Le curseur des tuiles borne lui-même les points qu'il envoie à `[tile_least, tile_most]` : ses bouts en pixels arrondis passaient ces bornes d'une fraction de point à certaines densités (1,1 : 229 px font 208,18 points), et la commande les refusait. Un côté refusé n'écrit rien : la fenêtre remet alors les tuiles au côté gardé (essai `the_ends_of_the_slider_of_the_tiles_are_kept_at_any_density`).
- *La fin d'un défilement.* Chaque place qui défile dit, en lignes de la molette, jusqu'où elle descend, telle que son contenu a été posé. Toutes la disent, à chaque dessin : les tuiles, le journal, l'historique (sa fin est son haut quand ils sont vides), les panneaux de lignes, la palette (`Shelves::draw_listed` rend sa fin), la colonne des dossiers et la liste des fichiers (`ScrolledTree::draw` et `draw_columns` rendent la leur, sans refaire leurs rangs). La fin s'écrit à un seul endroit, `scroll::most` de `t3dd_controls` (`max(0, contenu − hauteur)`), qu'emploient `scroll::bounded`, `Rows::most`, la palette, l'arbre, les menus, la colonne des dossiers et les tuiles (DEC-265). Une position se borne de même par une seule fonction, `scroll::bounded` (les menus, la colonne des dossiers, les tuiles), jamais par un `clamp` écrit à la main. La liste dit la sienne sur la place qu'elle partage avec les tuiles (essai `every_place_that_scrolls_notes_its_end_as_drawn`). La session reçoit cette fin (`Editor::scroll_ends`, donnée de la boucle, jamais un choix de la personne). La commande et la fenêtre gardent chaque place entre son haut et sa fin par une seule règle (`session::scrolled`). Une molette tournée au-delà de la fin revient donc aussitôt (essai `a_place_scrolled_past_its_end_stops_there_and_comes_back_at_once`). Cette règle part, pour la commande comme pour la fenêtre, de la place montrée (`scroll_shown`) et non de la valeur gardée au-delà de la fin : gardée à 20 pour une fin à 10, un cran vers le haut donne 9 des deux côtés, sans saut de la vue ni cran perdu. C'est ce que fait `scrollBy` du CSSOM, qui part de la position courante, déjà bornée.
  - La fin d'un panneau de lignes posé entier est signée : `max(0, décalage + bas des lignes − pied de la zone)`, comme la position bornée du CSSOM. Quand les lignes finissent plus haut que le pied (une section repliée), la fin passe sous le décalage ; elle ne vaut plus le décalage de dessin.
  - Une place gardée au-delà de sa fin (son contenu a rétréci) se montre à sa fin (`session::scroll_shown`). Après les appels d'une frontière, la fenêtre montre chaque place depuis la valeur gardée, bornée à sa fin telle que dessinée (`places_to_show`), jamais depuis ce qu'elle montrait. Elle ne le fait que si le compte des écritures a bougé, si une fin a changé, ou si un appel de défilement a reçu sa réponse (refusé, il n'écrit rien). Une place dont le geste n'est pas encore envoyé, ou dont l'appel attend encore sa réponse, garde ce que son geste montre : une frontière peut laisser des appels à la suivante (`apply_surface_writes`, sa place comptée), et la fenêtre tient la file des places de ses appels de défilement dans leur ordre. L'accueil se montre par la même valeur, suivie une fois (`scroll_seen`). Un rétrécissement passager (une bibliothèque repliée puis rouverte, une recherche effacée) n'abaisse donc rien pour de bon : la place revient où elle est gardée (essai `a_place_shrunk_a_moment_comes_back_where_it_is_kept`). La comparaison porte sur cette valeur bornée, si bien qu'une place hors de sa fin ne redessine pas la couche à chaque écriture. L'accueil suit la même règle.
  - Une place dont la fin n'est pas connue (des lignes coupées, un panneau pas encore dessiné : un panneau de lignes la remet à « inconnue » avant de poser) ne descend pas plus bas que le réglage neuf `editor.scroll_unknown_most` (10 000 lignes). Un terminal qui envoie −10³⁰ lignes ne bloque donc plus une place en bas.
  - Un déplacement en pixels se convertit en lignes signées par une seule fonction (`session::pixels_moved_to_lines`), à côté de `pixels_to_lines`.
- *Le vol.* Une direction ne prend jamais un signe hors des places de la table (`.`, `;`, `/`, `-`, `[`) : elle ne volerait jamais. Les places, leurs noms et leurs signes forment une seule table (`PLACE_SIGNS`). Une direction qui a reçu la touche devenue touche d'accélération ne tient plus rien : ses touches par défaut volent à sa place. Un fichier de raccourcis de la version 1 est dit au journal seulement quand une direction du vol y a reçu une lettre, lue désormais par sa place : `Shortcuts::read` le rend.
- *Le plan et l'appel jugent par la même règle :* `shortcut_held` pour `editor.shortcut.set`. Le plan d'`editor.field.set` juge l'entité et le champ, contre les valeurs de l'ouverture quand aucun monde n'est prêté.
- *Les formulaires.* Un formulaire dit quel champ est encore en cours de saisie (`Form::editing`, `t3dd_controls`). Un nombre glissé l'est jusqu'au relâchement (`NumberField::is_pressed`) : rien ne part à chaque mouvement du pointeur, la valeur part une fois relâchée, comme un curseur Qt sans suivi (essai `a_number_dragged_is_given_until_it_is_let_go`). Relâché hors de la fenêtre, le contrôle qui a pris l'appui reçoit le relâchement en travers où le pointeur était en dernier, mais au-dessus de la fenêtre, là où aucun contrôle ne se trouve (`release_point`). Un glissement le long d'une ligne (un nombre, un curseur) garde donc ce qu'il a donné. Un clic, lui, est abandonné, comme une application de bureau l'abandonne : un onglet fermé, une rangée choisie, un nombre qui passerait en saisie (essai `a_tab_pressed_then_let_go_out_of_the_window_is_not_closed`). Un seul point de relâchement sert à tous, la poignée entre deux zones comprise. Le dernier point n'est tenu que pendant l'appui. C'est la capture du pointeur du web, où le relâchement revient au contrôle qui a pris l'appui. Un champ déjà envoyé, dont l'appel attend sa réponse, ne repart pas. Une saisie abandonnée (Échap) montre la valeur gardée, qu'un terminal a pu écrire pendant la saisie, au lieu de renvoyer l'ancienne par-dessus (`panels::form_show_kept`). Après chaque événement, chaque autre champ qui diffère de ce qui est gardé passe à `editor.field.set` (`panels::form_to_keep`), quoi qu'ait fini sa saisie : Tab, Entrée qui envoie, un clic sur un autre contrôle qui agit aussitôt. Ce qui suit les données gardées laisse le champ en cours de saisie et ne redemande une image que pour une valeur prise (essai `a_value_of_a_form_is_kept_once_final_whatever_ended_its_edit`). C'est la sémantique de l'événement `change` du web : il part quand la valeur est validée, pas à chaque frappe.
- *Le compteur de version.* Toute écriture des données gardées passe par un seul endroit qui la compte (`Editor::kept_version`), `toggle_maximized`, `reset_layout`, `set_open` et `carry_chosen` compris. La fenêtre ne suit les données gardées que quand ce compte a bougé : elle compare un compte, jamais tout ce qu'elles tiennent, à chaque image. Ce qui en dépend de l'écran (le côté des tuiles et les défilements, en pixels) se refait aussi à un changement de densité (écran, zoom), qui fait partie de ce qui est comparé, et à un changement du look ou du texte, qui oublie ce qui a été suivi (`follow_due`, essai `what_is_kept_is_shown_again_at_another_density_or_look`).
  - Ce qu'un contrôle a envoyé (la palette, les champs des formulaires) ne se mémorise que jusqu'à la frontière qui applique ses appels. Pour les champs, `SentSince` compte les appels d'`editor.field.set` que la fenêtre a envoyés et qui attendent leur réponse. Il n'est oublié qu'une fois tous ces appels répondus, gardés ou refusés, car une frontière peut en laisser à la suivante. Si un champ envoyé n'a rien écrit (refusé), les champs suivent de nouveau ce qui est gardé. Pour la palette, le compte des écritures est noté avec ce qu'elle montrait. Un clic sur A après un B venu d'un terminal part donc bien (essai `a_value_shown_again_after_a_write_from_elsewhere_is_sent`).
  - Le journal compte ses lignes gardées par le filtre et la recherche une fois par changement du journal, du filtre ou de la recherche (`Log::kept_count`), jamais à chaque dessin. Il garde un compte sans recherche (la barre d'état) et un avec (le panneau), pour que l'un ne fasse pas recompter l'autre à chaque image.
- *La fenêtre Réglages.*
  - Une ligne nommée avant le schéma de l'hôte est atteinte une fois que la fenêtre a fait ses lignes (règle `goes_to_later`), car la demande se suit après le schéma.
  - Une recherche se compare par ses mots (`settings_asked`).
  - Une réouverture rejoue la page et la recherche, jamais la ligne.
  - Ce que la fenêtre demande pour elle-même ne la ramène jamais devant : elle le dit par l'argument `in_place` d'`editor.settings.open`, qui ne lève pas la demande de passer devant, au lieu d'effacer cette demande après coup. La demande s'ajoute (`|=`) : celle d'un terminal à la même frontière n'est jamais reprise.
- *L'accueil laissé par le dernier onglet* garde ses replis et son défilement : `Documents::follow` les lui rend après l'avoir remis sur les scènes. `Documents` ne tient plus qu'une copie de `DocumentsKept`, sans doublon de champs ni de règles.
- *Le projet.* Un projet n'entre parmi les récents qu'une fois lu : la fenêtre l'annonce par `editor.project.open {folder, opened: true}`, qui ne redemande rien et a son propre texte de plan. Seule la fenêtre peut le dire : elle note chaque dossier qu'elle a lu dans une petite liste (`Editor::project_read`, donnée de la boucle, jamais écrite par une commande, bornée à part par une borne fixe de structure, `PROJECTS_READ_MOST` (8) : la fenêtre lit un dossier à la fois et envoie son appel aussitôt, si bien que deux attendent seulement quand une lecture finit avant la frontière ; la borne garde la mémoire contre un appel jamais appliqué). L'appel n'admet qu'un dossier de cette liste, et ne l'en retire qu'une fois appliqué ; refusé, le dossier n'y était pas. Deux projets demandés à la suite, dont le second est lu avant la frontière, entrent donc tous deux, sans fausse erreur au journal. Tout autre est refusé par un code déclaré, `editor.not_read`, au plan comme à l'appel. C'est seulement là, la lecture réussie, que le dossier choisi, les branches et le défilement du navigateur sont remis à zéro : une lecture qui échoue laisse le navigateur comme il était. Il est rangé sous le sujet « projet » du journal. L'appel que la fenêtre fait elle-même porte sa source à elle, « fenêtre » (`Source::Window`), non la souris.
- *Ouvrir un projet, les projets récents* (la promesse du point 1 ligne 16 et du §9, tenue ; DEC-090, décision du conducteur). La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) montrent la boîte du système d'un dossier (`asks::folder`, `AsyncFileDialog::pick_folder` de `rfd`, déjà employé pour les fichiers) ; le dossier choisi part par `editor.project.open`. `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord, par le nom de leur dossier, comme `Fichier › Documents récents` liste les documents (le menu `File › Open Recent` des applications de bureau) ; un clic en rouvre un par la même commande. Ils se gardent d'une ouverture à l'autre dans un fichier des préférences de la personne, à côté de la disposition et des raccourcis (`recent-projects.txt`, sa première ligne `trillion3d-editor-recent-projects 1`, un dossier par ligne ; illisible, mis de côté et dit au journal comme les autres), lu à l'ouverture dans la limite d'`editor.recent_projects_most`, écrit à la fermeture. Essais : `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`, `the_recent_projects_read_back_as_they_were_written`.
- *Les projets récents, relus* (2026-12-12).
  - Un clic sur un récent ouvre le dossier que le menu montrait (`ProjectsMenu::shown`, `project_clicked`), jamais celui qui tient ce rang à l'instant : un projet ouvert entre-temps ne décale rien (essai `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`). Une seule fonction lit l'identité d'une ligne de la barre (`place_of`).
  - Deux récents du même nom se distinguent par le dossier qui les contient.
  - Le dossier est rendu absolu (`std::path::absolute`, qui ne lit aucun disque) avant d'être gardé, dans les récents comme dans `editor.project.path`.
  - Baisser `editor.recent_projects_most` coupe aussitôt ce que le menu montre et ce que le fichier garde (`Session::recent_projects_shown`) ; ce qui est gardé l'est au prochain projet ouvert.
  - Le fichier des récents s'écrit hors de l'image, sur un fil à lui (`recent-projects-writer`, il s'ajoute aux fils du §5), dès que la liste change ; à la fermeture, ce fil écrit le dernier état et il est attendu.
  - Un dossier qui tient un signe de contrôle (un saut de ligne) n'est pas gardé dans le fichier ; une ligne vide ou mauvaise est sautée sans jeter tout le fichier.
  - Tout fichier des préférences (la disposition, les raccourcis, les récents) s'écrit d'abord dans un fichier voisin, puis il est renommé par-dessus (`write_whole`) : une fermeture coupée ne laisse jamais un demi-fichier.
  - Un récent dont le dossier n'existe plus (le fil de lecture le dit, hors de l'image) est retiré par une commande neuve, `editor.recent_project.remove {folder}` (`editor.no_name`, `editor.unknown_name`), comme le fait « Ouvrir récent » des systèmes ; le journal dit le refus de la lecture et la commande. La boîte du dossier attend qu'aucune autre boîte ni question du système ne soit ouverte.
  - Défaire la suppression d'une entité lui rend ses axes tenus : ils sont gardés dans le pas d'annulation (`Edit::Removed`, `Edit::Made`) et reposés sous la poignée neuve (essai `a_remove_undone_gives_back_the_axes_the_entity_held`). Oublier une entité n'écrit ce qui est gardé que si elle était choisie ou tenait un axe.
  - L'auto-essai construit sans la feature `self-test` le dit à son journal et à la sortie d'erreur ; sa commande documentée l'allume (`cargo run --release -p t3dd_editor --features self-test -- --self-test`, le manuel et le §12).
- *Chaque exemple des commandes est accepté* : l'essai `every_example_of_the_commands_of_the_editor_is_accepted` joue chaque exemple de `commands::SET`, en plan puis appliqué, sur une séance où ce qu'il touche existe ; les exemples faux sont corrigés (`list.generation.family`, un dossier sans chemin de machine, une ligne d'exemple `general.autosave`).
- *Les axes tenus* s'écrivent par une seule fonction (`panels::hold_axis`), pour ce qui est gardé comme pour ce que les propriétés montrent aussitôt ; ils suivent leurs entités quand un monde refait les reprend (`carry_chosen`) et s'oublient avec une entité retirée (`panels::carry_axes`).
- *L'auto-essai hors du livré, pour sa part neuve* : ce que l'essai du journal des appels compare à chaque image (`KeptSeen`, `kept_without_command`, la copie de ce qui est gardé et les comptes de la boucle) n'existe que dans une construction qui allume la feature neuve `self-test` de la crate ; le reste de l'auto-essai sort du livré au lot nommé `editeur-auto-essai-hors-livre` (pas 4b, §14.2).
- *Les gestes.* La palette n'envoie ce qu'elle montre qu'une fois. Le curseur du côté des tuiles envoie un appel par image, comme une poignée. Le pli de tout un panneau suit une seule règle, dans les essais comme dans le code.
- **Ce qui reste, sans risque à défaire ici :** les copies des choix dans `Inputs` (listes, fichiers, modèle, axes, collections, vue des fichiers). Le dessin les lit, et la peinture n'a pas la session ; elles suivent le compteur de version. Le pas 5 `editeur-disposition` les retire (§14.2).
- *Les sources, lues le 2026-12-12 (DEC-313) :*
  - MDN, *HTMLElement: change event* (https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement/change_event) : « Unlike the input event, the change event is not necessarily fired for each alteration to an element's value ». La valeur se garde quand elle est validée, pas à chaque frappe.
  - Qt, `QAbstractSlider` (https://doc.qt.io/qt-6/qabstractslider.html) : « The slider forces the value to be within the legal range: minimum <= value <= maximum ». La valeur gardée est bornée à sa fin, pas seulement ce qui est dessiné.
  - Bevy, *change detection* (https://docs.rs/bevy_ecs/latest/bevy_ecs/change_detection/index.html) : des compteurs (*ticks*) disent qu'une donnée a changé, sans la comparer. D'où un compteur de version des données gardées.
  - Qt, `QAbstractSlider`, propriété `tracking` (même page) : « If tracking is disabled, the slider emits the valueChanged() signal only when the user releases the slider ». Un glissement en cours est une saisie, gardée au relâchement.
  - W3C, *CSSOM View*, défilement d'une vue (https://drafts.csswg.org/cssom-view/) : « Let y be max(0, min(y, viewport scrolling area height − viewport height)) ». La fin est signée puis bornée à 0, et la position est bornée à cette fin.
  - winit, `WindowEvent::ScaleFactorChanged` (https://docs.rs/winit/latest/winit/event/enum.WindowEvent.html) : la densité change quand l'écran change de résolution ou d'échelle, ou quand la fenêtre passe sur un autre écran. Ce qui est posé en pixels se refait alors, sans écriture des données gardées.
  - W3C, *CSSOM View*, `scrollBy()` (https://drafts.csswg.org/cssom-view/) : « Add the value of scrollX to the left dictionary member », puis le défilement est borné. Un cran part de la position courante, déjà bornée.
  - MDN, *Element: setPointerCapture()* (https://developer.mozilla.org/en-US/docs/Web/API/Element/setPointerCapture) : « Subsequent events for the pointer will be targeted at the capture element until capture is released (via Element.releasePointerCapture() or the pointerup event is fired) ». Le relâchement revient au contrôle qui a pris l'appui, même hors de la fenêtre.
  - MDN, *Element: click event* (https://developer.mozilla.org/en-US/docs/Web/API/Element/click_event) : un clic part quand le bouton est « both pressed and released while the pointer is located inside the element ». Relâché hors de la fenêtre, un clic est abandonné.
  - Rust, `std::path::absolute` (https://doc.rust-lang.org/std/path/fn.absolute.html) : « Makes the path absolute without accessing the filesystem ». Le dossier d'un projet se garde absolu sans lire le disque dans une commande.
  - Rust, `std::fs::rename` (https://doc.rust-lang.org/std/fs/fn.rename.html) : « Renames a file or directory to a new name, replacing the original file if to already exists ». Un fichier des préférences s'écrit à côté, puis il remplace l'ancien d'un coup.
  - W3C, *ARIA Authoring Practices*, motif de grille (https://www.w3.org/WAI/ARIA/apg/patterns/grid/) : « Escape: restores grid navigation. If content was being edited, it may also undo edits. » Échap défait la saisie ; la valeur montrée est alors celle qui est gardée.

**Ce que l'amendement touche** : §2 (EX-5, EX-32 : leurs lignes au pas 2 se lisent par ce qu'il livre), §9 (le tableau des commandes gagne celles du point 3, sous les noms du point 9 ; « Les gestes encore sans commande » est remplacé par le point 1 ; `editor.shortcut.set` prend le nom du point 4 ; les codes `editor.bad_size`, `editor.unknown_name`, `editor.full` et `editor.not_read`), §13.1 (la ligne de la direction du vol : seuls les deux refus restent, au point 5 codé), §9 « Réglages » (la table reçoit `editor.chart.column_most`, `editor.recent_projects_most`, `editor.collections_most`, `editor.scroll_unknown_most`), §9 (les arguments `opened` d'`editor.project.open` et `in_place` d'`editor.settings.open`), §14.2 (la ligne du pas 2 : `Kept`, `Writ` dans `session.rs` et `command.rs`, déjà possédés ; les fichiers du point 9 ; le pas 4b neuf `editeur-auto-essai-hors-livre` ; au pas 5, les copies des choix dans `Inputs` ; au pas 8, le redémarrage de l'hôte pendant la marche). Le statut et le bloc « Validation » ne changent pas.

### Amendement 17 — la liste des composants suit L2b d'`editeur-reglages.md` (2026-12-12)

**Validé par l'agent qui conduit le 2026-12-12 (DEC-233), après deux tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot.** Écrit par l'implémenteur de L2b
(branche `lot/composants-reglages`) ; numéro vérifié libre sur toutes les branches et tous les arbres (le 14
est sur `lot/doublons-28-petits`, le 15 sur `lot/composants-calibreur`, le 16 sur `develop`). Aucune promesse n'est retirée (DEC-264).

1. **§3.5, la liste** : `AlertLine` devient **`ActionLine`** (avec `ActionWords`), la seule « ligne qui agit » :
   ses mots dans leur encre, pliés ou coupés, l'état de son bouton et son événement ; l'alerte d'un raccourci
   déjà pris et la note d'une ligne de réglage passent toutes deux par elle (`editeur-reglages.md` amendement 3,
   point 5). **`Tag`** s'ajoute aux pièces dessinées seulement : une étiquette lue, jamais jouée, qui partage
   avec `Chip` l'écriture de son fond, de sa marge et de son style (même amendement, point 4). `SettingLine` se
   pose une fois (`lay`), se place (`at`) et se dessine (`draw`), avec `SettingWords` (point 3).
2. Le tableau de `widgets.rs`, qui fait foi (§3.5), porte déjà ces lignes depuis L2b.
3. **§14.2, les lignes de L2b et de L3** (rang 5), leurs fichiers comme `editeur-reglages.md` §14 les donne depuis
   son amendement 3 : L2b `composants-reglages` possède, en plus de `crates/t3dd_controls/src/widgets/{number.rs,
   slider.rs, setting.rs, marks.rs}` et de leur ligne de `widgets.rs`, hors de sa ligne : `widgets/{property.rs,
   chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs`
   et `app.rs` de `t3dd_editor` ; il est fusionné avant `lot/doublons-28-petits`. L3 `reglages-provenance` garde
   `settings_origin.rs` (neuf), `config.rs`, `labels.rs` : le cadenas existe déjà (`Icon::Padlock`), aucune icône ne
   lui revient.

### Amendement 18 — une aide de ligne dit ce que fait le réglage ; le défaut, les bornes et l’unité viennent de sa déclaration (2026-12-13)

**Validé par la session des doublons le 2026-12-13, pendant l’absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, deux passages de conformité ; à confirmer par le mainteneur à son retour.** Écrit par l’implémenteur de `lot/doublons-32-aides-de-ligne` (parti de `develop` à `15eb8a4f6`), pour la chasse aux doublons (relevé de la relecture du lot 28). Numéro vérifié libre sur `develop`, sur toutes les branches `lot/*` et dans tous les arbres de travail (le plus haut est le 17). Aucune promesse retirée (DEC-264), aucun réglage nouveau, aucune commande, aucun `unsafe`.

**Le défaut.** Les aides des lignes (`labels.rs`, quinze langues) écrivaient à la main le défaut, l’unité ou la plage d’un réglage : une valeur déclarée ailleurs recopiée (règle 4, REG-2 : une déclaration, une fois), et fausse dans une dizaine de cas — `RowRestitutionHelp` (« 10 m/s² par défaut », la ligne déclare 1), `RowPenetrationHelp` (0,02 contre 0,005), `RowCompilerThreadsHelp` (« omettre » : la ligne est un nombre de 1 à 64, défaut 8), `RowRamBudgetHelp` (« minimum 64 Mo » contre 256 Mio), `RowTriangleBudgetHelp` et `RowSimulationRangeHelp` (« laissé vide » / `null` : la ligne est un nombre), `RowTemporalAaHelp` et `RowSimplificationHelp` (des niveaux ou des choix décrits pour un interrupteur), `RowPixelErrorHelp` (0 hors de la plage 0,1 à 8), `RowAutosaveHelp` (trente secondes écrites, aucune déclaration).

**Point 1 — la règle.** Une aide dit ce que fait le réglage, jamais son défaut, ses bornes ni son unité. Elle peut dire ce que fait une valeur particulière (« 0 l’enlève », « à 1, il flotte sur place », une formule, la température d’un blanc) : c’est un comportement, non une valeur recopiée.

**Point 2 — où la ligne prend ce que l’aide ne dit plus, à un seul endroit.**
- **L’unité** : une ligne du moteur l’avait déjà par son schéma (`unit_words`, amendement 3 d’`editeur-reglages.md`). Comment une unité se dit est écrit à un seul endroit, `labels::unit_said` (fonction constante, privée) : un symbole, le même dans toutes les langues, ou un mot traduit de la table ; `words_of_unit` le met dans la langue, et `unit_words` (le texte d’un schéma) l’appelle. Les unités qu’un champ d’exemple tient sont l’énumération `labels::SymbolUnit` (mètre, kilomètre, seconde, degré, mètre par seconde, mètre par seconde carrée, degré par seconde, kilogramme, newton, kelvin, lux, pixel, pour cent) : la seule écriture de leur symbole (`SymbolUnit::symbol`), par laquelle `unit_said` dit aussi ces unités. Une ligne d’exemple déclare son unité avec elle (`sample_data::Kind::Number { unit }`, de type `SampleUnit` : une unité de la liste fermée des schémas, dite par `words_of_unit`, ou les mébioctets d’une réserve, que la liste n’a pas, par le mot `UnitMebibyte`), mise dans la langue une fois, à l’ouverture de la fenêtre. Un champ d’exemple d’un formulaire (le personnage ; le ciel : le soleil, l’atmosphère, le brouillard, les nuages ; le monde ; l’échelle de la résolution ; la taille d’une génération) la déclare par `measured(NumberSpec, SymbolUnit)` dans `sample_data.rs` : le symbole est tenu par le champ, si bien que `panels::form_fields` ne relit rien, ni à chaque image ni à chaque mouvement du pointeur ; `measured` prend un `NumberSpec`, non un `FormKind`, pour qu’aucun appel ne perde l’unité sans le dire, et un `SymbolUnit`, non une `Unit` des schémas : une unité dite par un mot traduit (octets, images…), faute de mots valables dans toutes les langues, n’est pas un `SymbolUnit`, si bien qu’un champ mesuré en elle ne compile pas, où que l’appel soit écrit — aucun arrêt du programme (`panic!`) n’en tient lieu. Le champ de nombre l’écrit après sa valeur (`NumberSpec::unit`, composant existant, DEC-265). Un curseur d’exemple seul reste sans unité (décision de l’amendement 5 d’`editeur-reglages.md`) : son aide garde l’unité en mots (la vitesse de vol, le décalage au sol) ; de même le champ de texte de la sensibilité du regard (« en radians »), dont le nom ne la redit plus (« Sensibilité », non plus « Sensibilité (rad/px) »). Deux aides disent encore une unité parce qu’elle est ce que fait le réglage : la densité des nuages, une part de lumière « par mètre » (une unité que la liste des schémas n’a pas, que le nom « Densité (/m) » écrit seul faute d’un champ qui la tienne), et la dilution du brouillard, une formule (« tous les 1 ÷ cette valeur mètres »). L’unité se dit à un seul endroit, le champ : le nom d’une ligne dont le champ écrit l’unité ne la redit pas, ni son aide.
- **Le défaut** : une ligne du moteur le dit déjà par la bulle de son bouton de fin de ligne (« Revient : Défaut (100) », `would_return`). Une ligne d’exemple dont la valeur n’est pas le défaut a maintenant la même bulle, composée depuis sa déclaration (`sample_data::ROWS`, `config::write_default_words`) : « Remettre la valeur par défaut » / « Revient : Défaut (0,005) », par la phrase traduite à emplacements `TipComesBack` et le mot neuf `TipBackToDefault` (quinze langues). La bulle est composée quand le pointeur arrive sur le bouton, dans la place qu’elle a déjà : aucune chaîne intermédiaire. Une valeur y est dite comme une personne la lit, à un seul endroit pour les deux sortes de lignes : un nombre par `settings_origin::write_readable_number` (sa forme la plus courte, le signe décimal de la région ; `readable`, qui lit un nombre écrit par l’hôte, l’appelle après son analyse), un interrupteur par les mots neufs `ValueOn` / `ValueOff` (quinze langues, `settings_origin::switch_words`), les mêmes que l’éditeur emploie déjà pour un état activé ou désactivé (l’aide des modules, celle du mode expert des HLOD) — « Activé » / « Désactivé », « On » / « Off », « Eingeschaltet » / « Ausgeschaltet », « Activado » / « Desactivado », « Aktif » / « Nonaktif », « Attivato » / « Disattivato », « Ativado » / « Desativado », « مفعّل » / « معطّل »… —, une valeur vide ou absente par le mot neuf `ValueEmpty` (« Vide », quinze langues ; non plus le nom d’un modèle de projet, `TemplateEmpty`), un choix par ses mots, un texte sans les guillemets de l’hôte (« Défaut (fast) », non plus « Défaut ("fast") »), une liste vide par `ValueEmpty`, une liste par ses éléments, séparés par le signe de liste de la région (`labels::list_sign` : « ; » là où la virgule sépare les décimales, si bien que « 0,01; 0,1 » ne se lit jamais comme quatre nombres ; « , » ailleurs — non un réglage, mais une règle d’écriture tirée du signe décimal : celle des régions qui écrivent la virgule décimale, où le point-virgule sépare les éléments, comme le font les tableurs), une liste dans une liste entre crochets (« [1, 2], [3] », non « 1, 2, 3 ») ; une ligne du moteur passe par `settings_origin::said_value`, qui sert aussi la bulle de provenance et la note d’une valeur en attente ; une valeur du moteur montrée en lecture seule — une ligne d’une sorte que la fenêtre ne règle pas, que l’hôte donne toujours telle qu’il l’écrit (JSON) — se dit de même (`config::show_engine`), par `settings_origin::write_said_value`, qui écrit directement à la suite des mots de la ligne, sans chaîne intermédiaire, et que `said_value` emploie aussi : un interrupteur par `switch_words`, un nombre décimal par `write_readable_number`, une valeur vide par `ValueEmpty` (non plus « — »), un choix par son nom, sans guillemets, un objet par ses membres, « nom : valeur » (la phrase traduite à emplacements `NameAndValue`, l’ancienne `OriginCandidate`, qu’emploie aussi la bulle de provenance : « {} : {} », « {}: {} », « {}：{} »), séparés par le signe de liste de la région, un objet ou une liste à l’intérieur entre accolades ou crochets (« far : 0,5; near : {a : 1}; steps : [1; 2] », non plus le JSON de l’hôte), un objet vide par `ValueEmpty` (`write_said_members`, `write_said_inside`, sans chaîne intermédiaire). `write_said_value` lit la valeur de l’hôte une fois et la dit à un seul endroit (`write_said`) : un nombre comme `readable` l’écrit, qui garde tous les chiffres d’un entier, toute autre valeur par ses mots ; un entier dans une liste est lu par la bibliothèque JSON, exact jusqu’à `u64`, qu’aucun réglage ne dépasse. La bulle d’une ligne d’exemple n’efface le titre partagé qu’une fois son défaut écrit : une ligne sans défaut à dire laisse la bulle montrée telle qu’elle était. Une couleur s’écrit `#rrggbb` par la seule `panels::write_colour`, qu’emploient la bulle, les mots d’une commande (`config::value_words`) et ceux d’un champ de formulaire (`panels::form_words`). **Message visible qui change** : une ligne du moteur ou d’exemple disait « Revient : Défaut (false) », « Défaut () » ; elle dit « Revient : Défaut (Désactivé) », « Défaut (Vide) » ; la provenance et la note d’attente disent de même un interrupteur en mots. Remise à son défaut — par son bouton, une commande, Annuler —, une ligne d’exemple retire sa bulle aussitôt, comme une ligne du moteur, sans attendre le mouvement suivant du pointeur (`compose_open_tip`). Une ligne d’exemple qui écrit un réglage de l’éditeur (`MIRRORED`) n’en a pas : sa valeur est celle du réglage. Un formulaire d’exemple non encore appliqué (le personnage, le HLOD, le ciel) montre sa valeur grisée, qui est son défaut.
- **Les bornes** : le champ les tient (il refuse au-delà) ; aucune aide ne les écrit.

**Point 3 — les aides et les noms corrigés**, dans les quinze langues. **Le nom d’une ligne dont le champ écrit l’unité** (par `measured`, par un intervalle, ou par `Kind::Number { unit }`) ne la redit plus entre parenthèses : les vingt-huit lignes du personnage (« Marche », non plus « Marche (m/s) »), `RowPenetration` (« (m) ») et `RowRamBudget` (« (MB) » dans douze langues, faux : le champ écrit « MiB ») ; de même les lignes d’exemple dont l’unité n’était dite que par leur nom, que leur champ écrit maintenant : `SkySunHeight` et `SkySunHeading` (« (°) », que l’aide `SkySunPlaceHelp` redisait), `SkySunLeast`, `SkyDiskSize`, `SkyHazeStart`, `SkyAltitude`, `SkyThickness`, `SkyPatternSize`, `SkyBaseHeight`, `SkyFogStart`, `SkySunIntensity`, `SkyTemperature`, `FieldGravity`, `FieldFallLimit`, `QualityScale`, `GenWidth`, `GenHeight` ; en indonésien, « Terbang » (vole) devient « Bisa terbang », comme « Bisa berenang », pour ne pas se confondre avec la vitesse de vol, « Terbang » elle aussi une fois son unité retirée. Les unités entre parenthèses d’un nom dont le champ ne peut pas écrire l’unité restent (« Densité (/m) », « Vitesse (m/pas) » du panneau des propriétés). **Les aides** : défaut, unité ou bornes retirés de `RowPhysicsStepHelp`, `RowRestitutionHelp`, `RowPenetrationHelp`, `RowPixelErrorHelp`, `RowGeometryPoolHelp`, `RowTexturePoolHelp`, `RowRamBudgetHelp`, `RowCompilerThreadsHelp`, `RowTriangleBudgetHelp`, `RowSimulationRangeHelp`, `Sound*VolumeHelp`, `Sound*CountHelp`, quarante-six `Setup*Help` (dont `SetupControlsHelp`, qui dit « sans carte » au lieu de « par défaut »), `Hlod{Grouped,Near,Medium,Far}Help`, `SkySunLeastHelp`, `SkyFalloffHelp` ; le sens faux corrigé (`RowTemporalAaHelp` et `RowSimplificationHelp` décrivent un interrupteur ; `RowCompilerThreadsHelp`, `RowTriangleBudgetHelp`, `RowSimulationRangeHelp` ne parlent plus d’un champ vide ; `RowAutosaveHelp` dit « à intervalles réguliers ») ; une aide qui décrit l’état d’un interrupteur le dit par les mots de `ValueOn` / `ValueOff` (« Activé, … » / « Désactivé, … », non plus « Allumé » / « Éteint » ; en italien, portugais, indonésien, russe et arabe de même) : `RowTemporalAaHelp`, `RowSimplificationHelp`, `SkyNaturalTintHelp`, `SkyCastsShadowsHelp`, `SkySolidBelowHelp`, `SeqCarryOverHelp` ; les valeurs d’un niveau de rendu recopiées retirées (`QualityViewDistanceHelp`, `QualityFoliageHelp`, `QualityScaleHelp`) ; `PlaceSphereHelp` ne recopie plus son découpage ; `RowBoostHelp` sans exemple chiffré ; `SkyStormHelp` ne donne plus ses bornes (« (0) », « (1) ») ; sa première phrase ne laisse plus douter de ce qui monte : « The higher it is set, … » / « Plus il est haut, … », dans les quinze langues ; un nombre que l’anglais écrit en lettres (« zero ») s’écrit dans chaque langue dans sa forme naturelle, en chiffres là où elle l’est (coréen « 0보다 », « 0으로 ») ; un nombre en lettres qui ne dit pas ce que fait une valeur est reformulé, dans les quinze langues : `PlaceCubeHelp` (« A box of equal square faces », non plus « Six equal faces »), `RowFlySpeedHelp` (« takes ages », non plus « ten seconds »), `RowSurfaceOffsetHelp` (« faces that share a plane », non plus « two faces »), `PlaceShapeCapsuleHelp` (« a half-sphere at each end »), `PlaceConstraintHelp` (« Holds a body to another, or to the world ») ; en italien, l’état d’un interrupteur se dit « Attivato » / « Disattivato », comme `ValueOn` / `ValueOff` (`SkyNaturalTintHelp`, `HlodForeverHelp`, `SkySolidBelowHelp` : « Se attivato, … » ; `HlodExpertHelp`, `SeqCarryOverHelp`) ; « power of two », « 2の累乗 » et « 2의 거듭제곱 », la puissance de deux telle que ces langues l’écrivent, sont des termes du métier. `SetupEyeHeightHelp` ne nomme plus d’objet par un nom venu d’ailleurs : « le point où le joueur apparaît », « une caméra placée dessous », comme le dit `PlaceStartHelp`. Les aides qui redisaient l’unité en mots ne la disent plus : `HlodObjectHelp` (« en mètres » : l’intervalle écrit « m »), `SkySunPlaceHelp` (« en degrés »), `SkyNaturalTintHelp` (« d’après sa température », non plus « une température en kelvins » : le champ de la température écrit « K »). `RowTemporalAaHelp` dit la même chose dans les quinze langues : l’anglais perd le préfixe « Temporal antialiasing (TAA): », qu’il était seul à porter, et le français dit « d’un sous-pixel », comme les autres. `SetupStartSequenceHelp` et `SeqCarryOverHelp` ne nomment plus de chose par un nom venu d’ailleurs : « la séquence » (non plus « Level Sequence » ni « séquence de niveau »), « les lecteurs de séquence » en minuscules, le mot de notre palette (`PlaceSequencePlayer`), et la phrase des « remplacements de liaisons » est retirée — ce que la séquence animait dans la scène où elle a commencé les comprend. En japonais et en chinois, un compte ou un multiple s’écrit dans sa forme naturelle, en chiffres : « 1つ » (`ToolGroupHelp`, qui dit aussi « まとめます » au lieu d’un « ファイルします » calqué), « 1フレーム » (`QualityDynamicHelp`), « 1メートルあたり » (`SkyCloudDensityHelp`), « 2倍 » (`SeqPlayRateHelp`), « 2的幂 » (`SkyCaptureSizeHelp`). `ToolGroupHelp` ne calque plus l’anglais « files » : « Mengelompokkan seleksi ke dalam satu grup » en indonésien, « Seçimi tek bir grupta toplar » en turc ; sans point final, comme dans les autres langues. `RowPixelError` ne dit plus son unité en mots, que son champ écrit (« px ») : « Erreur à l’écran (LOD) », « Screen Error (LOD) », comme son aide parle d’un seuil d’erreur à l’écran, dans les quinze langues. Les autres noms qu’une recherche large trouve dans la table (« Actor » / « Acteur », « Content Browser » / « Navigateur de contenu », « Game Mode », « Landscape », « Post Processing » ; clés `MenuFindInFiles`, `QualityImageEffects`, `ModuleTerrain`, `PanelGameSetup`, `ModeTerrain`, `FileToolShow` de `labels.rs`) sont hors de ce lot, qui n’y touche pas : leur sort revient au mainteneur.

**Point 4 — l’essai qui garde la règle.** `labels::tests::an_explanation_writes_no_default_no_bound_and_no_unit_by_hand` lit toutes les aides de la table (les mots dont le nom finit par `Help`, lus dans la source, sans liste à tenir) : l’anglais n’a aucun nombre, en chiffres ou en lettres, sauf une liste fermée, `VALUE_MEANINGS` (vingt-cinq aides dont les nombres disent ce que fait une valeur, dont `RowSurfaceOffsetHelp`, « Zero rests it on contact », et `SkyStormHelp`, « Once above zero, the Storm and lightning section appears », chacune inscrite avec sa raison) ; aucune langue ne parle de défaut, dans ses propres mots (`DEFAULT_WORDS`, une liste par langue tenue dans l’essai : le radical du mot, qui en lit toutes les formes — « default », « predeterminad », « predefinit », « predefinid », « 既定 », « 默认 », « varsayılan », « mặc định »… —, et seulement les tournures qui disent un défaut là où le mot seul a aussi un autre sens — « par défaut » et « défaut : », car « défaut » seul est aussi « faille » ; « nilai bawaan », car « bawaan » seul est aussi « intégré » ; « por padrão », car « padrão » seul est aussi « motif » ; « القيمة الافتراضية », « افتراضيًا », « بشكل افتراضي », car l’adjectif arabe « افتراضي » seul est aussi « virtuel », comme dans la texture virtuelle de `RowTexturePoolHelp`) ; aucune langue n’écrit un nombre que l’anglais n’écrit pas, chaque nombre lu entier — une suite de chiffres, ses groupes séparés par une espace fine ou insécable (« 10 000 »), son signe moins (« - », « − » ou « – », jamais un tiret entre deux chiffres), ses décimales après un point ou une virgule —, un nombre que l’anglais écrit en lettres admis en chiffres dans une traduction (une table tenue dans l’essai, `NUMBER_WORDS`, de « zero » à « twelve », sans « one », que l’anglais écrit bien plus souvent pour « un » ou « celui » que pour un nombre), si bien que « 0,02 » ne passe plus pour les chiffres « 2 » et « 0 » d’ailleurs (la forme qu’avaient prise les défauts d’une seule langue, amendement 14) ; une entrée de la liste qui n’a plus de nombre la fait tomber. Les termes du métier écrits avec un nombre (« 3D », « 3B », « power of two ») sont mis à part ; un compte ou un multiple qu’une langue écrit en chiffres là où l’anglais le dit en mots est admis par une liste fermée, `COUNT_FORMS`, chaque forme avec les mots anglais qu’elle rend et seulement là où l’anglais les dit (« 1つ » pour « one », « 1フレーム » pour « a frame », « 1メートルあたり » pour « per metre », « 2倍 » pour « twice », « 2の累乗 », « 2의 거듭제곱 », « 2的幂 » pour « power of two »). Aucune langue ne nomme une unité dans ses mots (`UNIT_WORDS`, une liste par langue tenue dans l’essai : mètres, degrés, kilogrammes, newtons, Mio, radians, kelvins, kilomètres, octets… ; « en secondes » et « en pixels » seulement dans leur tournure, car une vitesse « par seconde » est ce que fait un réglage et un pixel la chose dont l’image est faite ; un mot lu entier, aucune lettre juste avant ni juste après, sauf en japonais et en chinois, qui ne séparent pas les mots), sauf une liste fermée, `UNITS_IN_WORDS`, chaque aide inscrite avec sa raison : les curseurs d’exemple (`RowFlySpeedHelp`, `RowSurfaceOffsetHelp`) et le champ de texte de la sensibilité du regard (`SetupLookSpeedHelp`), qui n’écrivent pas d’unité ; `SkyCloudDensityHelp` (une part de lumière par mètre est ce qu’est le réglage) ; `SkyFalloffHelp` (une formule) ; une entrée qui ne nomme plus d’unité la fait tomber. `panels::tests::a_field_that_writes_its_unit_has_none_in_its_name` refuse, dans toutes les langues, le nom d’un champ qui écrit son unité (un champ de formulaire mesuré, un intervalle, une ligne d’exemple d’une unité) qui finit entre parenthèses, sauf les mots qui disent de quoi parle la ligne (« (LOD) »). `config::tests::a_line_of_example_takes_its_unit_and_its_default_from_its_declaration` tient le champ qui écrit l’unité, la bulle qui dit le défaut déclaré, son retrait dès la valeur remise (`tip()` vaut `None` après le clic, le pointeur toujours sur le bouton), et les mots d’un interrupteur et d’un texte vide ; `config::tests::a_value_of_the_engine_read_only_is_said_in_words` tient la valeur du moteur montrée en lecture seule, telle que l’hôte l’écrit en JSON (un interrupteur par son mot, un décimal par le signe de la région, une liste par son séparateur, un choix par son nom, une valeur vide, une liste vide) ; `labels::tests::a_number_of_an_explanation_is_read_whole` tient la lecture d’un nombre par l’essai des aides ; `sample_data::tests::a_field_of_an_example_holds_the_symbol_of_its_unit` tient le symbole résolu dans le champ, du personnage, du soleil et du monde ; `settings_origin::tests::a_number_of_a_note_reads_as_the_window_writes_it` tient `said_value` (texte sans guillemets, valeur absente, liste, liste vide, liste de listes, objet, objet dans un objet ou dans une liste, objet vide, grand entier), `write_said_value` et `write_readable_number`. L’essai qui veut une ligne par réglage du moteur (amendement 9) ne change pas.

**Comment fait l’outil étudié (DEC-277)** : la bulle d’une propriété vient de sa description ; le défaut se lit par la flèche « revenir au défaut », dont le libellé est composé depuis l’objet par défaut (nom : valeur) ; l’unité est une métadonnée que le champ numérique affiche. Aucune valeur n’est recopiée dans un texte : on fait de même, et mieux sur un point — un essai tient la règle dans toutes les langues.

**L’état de l’art (DEC-313)**, vérifié le 2026-12-13 : un message traduit porte ses valeurs par des emplacements, jamais par des morceaux recollés ni des valeurs écrites (ICU MessageFormat, <https://unicode-org.github.io/icu/userguide/format_parse/messages/> ; Fluent, variables et « placeables », <https://projectfluent.org/fluent/guide/variables.html>) ; un schéma tient la description et le défaut dans deux annotations distinctes (JSON Schema, `description` et `default`, <https://json-schema.org/understanding-json-schema/reference/annotations>) ; une bulle peut donner la valeur par défaut, à part du texte qui explique, entre parenthèses (Microsoft, « Tooltips and infotips » : « make tooltips more helpful by providing keyboard shortcuts and default values. Put this additional information in parentheses », <https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-tooltips-and-infotips>, relu le 2026-12-13) — c’est la bulle du bouton de fin de ligne, « Revient : Défaut (0,005) » ; l’éditeur de réglages de VS Code met de même la remise au défaut sur une commande au bord du réglage, qui n’apparaît que pour un réglage modifié (<https://code.visualstudio.com/docs/configure/settings>, « Reset settings », « Modified settings », relu le 2026-12-13) : un bouton qui ne remet rien n’a rien à dire, d’où le retrait de la bulle dès la valeur remise. La valeur y est dite comme la fenêtre l’écrit (un interrupteur en mots, jamais `false`), non comme une commande la porte.

**Lots et fichiers** : `crates/t3dd_editor/src/{labels.rs, sample_data.rs, config.rs, panels.rs, settings_origin.rs}`.

### Amendement 19 — ce que le pas 1b a fixé : les arguments prêtés, l'enveloppe rendue, les fichiers du chemin d'un appel (2026-12-13)

**Validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète et deux lectures de conformité.** Écrit par l'implémenteur du pas 1b (branche
`lot/editeur-geste-sans-allocation`, partie de `develop` à `b10dba68e`) ; numéro vérifié libre sur toutes les
branches du dépôt, de nouveau à la conformité du 2026-12-13 : le 18 est sur `lot/doublons-32-aides-de-ligne`,
le 20 sur `develop` (et `lot/core-reglages-projet-lies`), aucune branche ne tient le 19 ; à la reprise de
`develop`, le 19 se range avant le 20.
Amendement de précision : il dit comment le pas 1b tient ce que sa ligne (§14.2), le §6 et la ligne C-2 du §12
promettent, là où le design ne le disait pas. **Aucune promesse n'est retirée** (DEC-264) ; aucun réglage neuf,
aucune dépendance neuve, aucun `unsafe`. Il raccorde ce que `commandes.md` amendement 85, point 13, a livré sans
appelant : `CallRequest::lent`, `CallSource::give_back`, `CallSource::reserve_envelopes` et la réserve
`command.local.envelope_reserve` (défaut 8).

1. **La boîte gardée est celle de la source, pas celle de la fenêtre.** Un appel prêté (`CallRequest::lent`)
   voit ses arguments copiés par la porte dans la boîte que garde l'enveloppe réemployée (`t3dd_command`,
   `gate.rs`, `copied_args`, appelé par `finish_check`) : des arguments faits sur la pile de l'appelant
   suffisent donc à n'allouer rien. Une action donne le nom de sa commande et ses arguments, faits sur la pile,
   à un visiteur (`Action::with_args(paused, |name, args| …)`, qui remplace `Action::request`) ; aucune place
   n'est gardée côté fenêtre pour les arguments de l'interface, tous des nombres pour un geste continu (une page
   ou un raccourci, qui portent un texte, ne sont pas des gestes continus et le font). `Action::request` (une
   boîte neuve) et `Host::call` (un appel par une boîte) sont **retirés** (décision de l'agent qui conduit) :
   après la reprise de `develop`, où `lot/doublons-31-aides-essai-2` est fusionné, les appels d'essai de
   l'éditeur (une cinquantaine de sites, dans `command.rs`, `app.rs`, `config.rs`, `panels.rs` et `shell.rs`)
   passent par `Host::play` (une action) et `Host::lend` (des arguments que l'essai tient), ou par
   `Action::with_args` pour le seul nom de la commande ; aucun chemin d'appel ne reste aux essais seuls.
   L'hôte (`session::Host`) prête : `Host::play` (une action),
   `Host::lend` (des arguments que l'appelant tient, `App::send`), `Host::give_back`. À l'ouverture, la source
   appelle `reserve_envelopes` : la réserve et l'anneau du journal des arguments sont faits avant tout appel.
2. **L'enveloppe rendue sur chaque chemin de la fenêtre** : la réponse lue à la frontière (`read_answer`), un
   refus immédiat (`note_sent`), dans `app.rs` ; le chemin d'un appel est écrit une fois, en fonctions libres
   (`send_action`, `note_sent`, `read_answer`) que la boucle et l'essai appellent.
3. **La fenêtre Réglages** (L1 d'`editeur-reglages.md` fusionné) : la valeur d'une ligne n'est plus écrite en
   JSON à l'envoi. La file des appels (`outbox`) porte soit du JSON, soit le pas d'une ligne (`Carried`) ; le
   pas est écrit à l'envoi dans des arguments gardés (`KeptSteps` : `SetArgs` pour la séance et le fichier du
   joueur, `ProjectSetArgs` pour les fichiers du projet et de tous les projets, `NamesArgs` pour un retrait),
   par une seule écriture des mots de la valeur (`write_words`, qui remplace `write_args` : un nombre tel qu'il
   s'écrit, un choix par le nom de sa variante et un texte, tous deux en JSON, en place, par
   `t3dd_settings::file::json_string`, le seul écrivain d'un texte en JSON des réglages), puis prêté
   (`EngineHostLink::lend`). Les réponses lues (`take_answers`, sorti de `serve`), une réponse prête tout de
   suite et une réponse `pending` sont rendues (`EngineHostLink::give_back`) ; la source du lien fait sa
   réserve à l'ouverture. Les lectures de la séance avant un enregistrement, lues après les événements, sont
   tenues par le lien (`EngineHostLink::hold`, `take_held`, `put_held`) dans un tableau gardé d'un regard à
   l'autre, vidé, jamais refait ; le lien vit hors de la séance, que des fils partagent, et leurs appels
   restent dans les appels en vol de la fenêtre jusqu'à leur lecture. Un pas dont la ligne a quitté le schéma
   entre sa demande et son envoi n'est pas envoyé (ses arguments s'écrivent depuis sa ligne ; sa réponse était
   déjà lâchée, `Asked::Dropped`). Rien de ce que voit la personne ne change : envoyé, ce pas aurait été refusé
   par l'hôte, qui refuse un nom qu'il ne connaît pas (`t3dd_settings`, `commands/project.rs`, la ligne inconnue
   refusée à la lecture de sa clé et à celle des noms d'un retrait), et sa réponse serait tombée sur
   `Asked::Dropped`.
4. **Les fichiers hors de la ligne du lot**, chacun pour ce chemin seul : `session.rs` (le `Host`, point 1),
   `engine_settings.rs` (point 3 : la ligne d'envoi de la fenêtre Réglages n'est pas dans `engine_host.rs`
   seul, elle part de `EngineSettings::send` et `flush`), et deux fichiers d'essais neufs,
   `app/gesture_tests.rs` et `engine_settings/drag_tests.rs`, déclarés d'une ligne chacun ; dans les modules d'essais
   existants, seuls les appels passés à `Host::play` et `Host::lend` (point 1), et ceux de `panels.rs` et
   `shell.rs` pour la même raison. Dans `engine_host.rs`, la note des appels que
   les essais rejouent est écrite une fois (`note_call`), pour le JSON et pour les arguments prêtés (relus en
   JSON, dans les essais seuls) ; un essai qui compte les allocations l'arrête après ses premiers appels
   (`note_no_lent_call`). **Surface ajoutée à `t3dd_settings`** : `json_string` (`file/text.rs`, jusque-là
   `pub(crate)`) devient public et se lit `t3dd_settings::file::json_string` ; son jumeau est `reglages.md`
   amendement 53 (brouillon), qui l'écrit au §4.
5. **Les essais** (chacun vu rouge en remettant `drop` à la place de la remise) :
   - `a_camera_drag_allocates_nothing_per_image` : 1 200 images (une valeur d'essai : dix secondes d'un écran
     à 120 images par seconde), les cinq gestes de la caméra l'un après l'autre, **le journal des événements
     ouvert** (ligne C-2 du §12 : ni par le registre ni par le journal). À chaque image, trois mouvements du
     pointeur fondus en un (`GestureMoves`), le pas de la caméra fait de lui par la même fonction que la
     fenêtre (`camera_step`, sortie de `play_gesture_moves` : `Gesture::action` puis `within_travel`), joué
     comme la fenêtre le joue (`Action::now`), envoyé (`send_action`), la frontière jouée, la réponse lue
     (`read_answer`) ; le journal relu à la fin porte les appels. Aucune allocation après la première image de
     chaque geste. **Restent hors de l'essai**, parce qu'ils demandent une fenêtre (`Running`, que l'essai ne
     fait pas) : la validation d'un texte tapé avant un appel qui demande le monde (`leave_typed_edits`), qu'un
     pas de la caméra ne demande jamais (`asks_world`), et les appels tenus jusqu'à leur réponse
     (`note_waiting`, `answered`), qui ne tiennent qu'un champ écrit ou un défilement, jamais la caméra.
   - `a_settings_drag_allocates_nothing_per_value` : deux cents valeurs envoyées tout droit à la séance par
     `EngineSettings::set`, une en vol par ligne, chacune envoyée et sa réponse lue : aucune allocation après
     les quatre premières, et aucune relecture tenue. Le curseur de la fenêtre Réglages, lui, n'envoie qu'au
     lâcher et à Appliquer (`config.rs`), par le même chemin. **Seul le fil de la fenêtre est compté** : le
     compteur d'allocations des essais (`allocation-counter`) compte le fil qui mesure, et ne voit pas un
     autre fil. Il y voit la porte, la copie JSON des arguments dans le journal de la séance (faite par la
     porte, sur le fil qui appelle) et la lecture de la réponse. Le fil de l'hôte (la frontière qui applique
     `setting.set`, son gestionnaire, l'événement `setting.changed`) n'est compté par aucun essai de
     l'éditeur ; l'appel du registre seul, frontière et journal compris, l'est par
     `a_local_call_allocates_nothing_once_warm` (`t3dd_command`, `src/tests/local.rs`, la frontière jouée sur le
     fil qui mesure), et l'écriture en place dans l'anneau du journal par
     `the_ring_turns_and_every_kept_entry_reads_back` (même fichier).
6. **Ce qui alloue encore, dit** : la lecture des événements des sujets que suit la fenêtre Réglages, à un
   réveil, en une page à elle (`EventsRead`, `editeur-reglages.md` amendement 6, point 10) ; elle n'est pas
   sur le chemin d'un envoi, que promet `editeur-reglages.md` §6, et l'essai la laisse hors du compte. Un geste
   qui n'est pas continu et dont les arguments portent un texte neuf (un nom tapé, un dossier, une recherche)
   garde l'allocation de ce texte chez l'appelant ; la boîte des arguments et l'enveloppe, elles, ne sont plus
   faites.
7. **La technique, vérifiée (DEC-313, le 2026-12-13)** : les textes de la fenêtre Réglages (`KeptSteps`, le
   nom et la valeur d'une ligne) gardent leur place, comme une collection de travail gardée dans une structure
   et vidée sans perdre sa capacité (*The Rust Performance Book*, « Heap Allocations », « Reusing
   Collections », https://nnethercote.github.io/perf-book/heap-allocations.html) ; une réserve d'objets
   réemployés plutôt que faits et rendus (*Game Programming Patterns*, « Object Pool »,
   https://gameprogrammingpatterns.com/object-pool.html). Une arène par image (`bumpalo`, l'allocation par
   phase, https://docs.rs/bumpalo) a été écartée : l'enveloppe traverse la file de la piste et revient une
   image plus tard au moins, hors de la phase d'une image, et sa forme (`Box<Envelope>`) est celle du registre.
8. **Ce que l'amendement touche**, sans retirer de promesse :
   - `editeur-reglages.md` §6, « les arguments s'écrivent dans un tampon gardé par la ligne » : un seul jeu
     d'arguments gardé pour toute la fenêtre (`KeptSteps`), réécrit à chaque envoi ; une ligne n'a qu'un appel
     en vol, et les envois se font l'un après l'autre sur le fil de la fenêtre.
   - Ce design, §6, « de même pour un curseur de la fenêtre Réglages » : l'essai couvre l'envoi direct d'une
     valeur à la séance (`EngineSettings::set`), le chemin de tout envoi de la fenêtre ; le curseur lui-même
     n'envoie qu'au lâcher et à Appliquer.
   - Le statut et le bloc « Validation » ne changent pas.

