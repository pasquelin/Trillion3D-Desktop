# editeur — amendement 15
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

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

