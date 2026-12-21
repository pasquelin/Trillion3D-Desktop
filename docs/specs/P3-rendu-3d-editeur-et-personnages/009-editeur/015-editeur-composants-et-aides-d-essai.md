# Éditeur : composants et aides d'essai

## Ce que le lot E1 fixe dans `t3dd_controls`

**Point 1 — le §4, ce que l'API publique est devenue.** L'esquisse du §4 reste juste dans sa forme ; trois points d'entrée ont gagné ce que l'éditeur et le jeu doivent lire du système, car les composants ne nomment aucun système (§3.2, « Sur toutes les plateformes »).

- `Look::chart(values: &LookValues, system: &SystemLook, scale: f64) -> Look` (et non plus `chart(values, scale)`). `SystemLook { buttons: bool, title_bar: f64 }` dit ce que l'hôte a lu du système : si le système met les boutons d'une fenêtre dans sa tête (`buttons`), et la hauteur de la barre de titre qu'il dessine sur une fenêtre autre que la principale (`title_bar`, en points). Son défaut est un système qui ne dessine ni l'un ni l'autre : la tête d'une fenêtre dessine alors ses propres boutons, à sa fin. L'hôte le garde et le repasse à chaque fois qu'il refait le `Look` (une densité, un réglage changé) ; il ne le perd jamais.
- `Text::load(path: Option<&Path>, values: &TextValues) -> Text` (la police donnée par `--font`, puis `editor.font.path`, puis la police du système demandée à Fontique) et `Text::apply(&mut self, values: &TextValues) -> bool`, que l'hôte appelle quand un réglage `controls.text.*` change ; elle dit si quelque chose a changé, et ce qui a été mis en page avec le texte doit l'être de nouveau. Elle ne vide que ce que le réglage touche : le poids d'un texte léger et les bornes des icônes ne touchent ni ligne ni glyphe.
- `SystemClipboard { put: fn(&str), text: fn(usize, bool) -> Option<String> }` et `use_system_clipboard(SystemClipboard) -> bool` : l'hôte donne le presse-papiers du système une fois, à l'ouverture (la lecture est bornée par `kept_units`) ; une seconde remise est refusée. Sans elle, chaque champ copie dans un presse-papiers propre à son fil : le copier-coller avec les autres applications est coupé.

**Point 2 — le §9, les réglages du texte.** À la table « Réglages », ligne `controls.text.mono_family` : elle prend effet **aussitôt** (par `Text::apply`), non au rechargement. Trois familles de réglages que la table ne nommait pas, déclarés dans le domaine `controls.text` avec leur défaut, leurs bornes et leur origine :

Réglages ajoutés à la table « Réglages » du §9 (`011-editeur-surface-de-commande.md`) : `controls.text.han_fallbacks`, `controls.text.mono_fallbacks`, `controls.text.cache_*` (`cache_layouts`, `cache_direct`, `cache_hinters`, `cache_glyphs`, `cache_coverage_bytes`, `cache_growth`, `cache_regrets_share`, `cache_icons`, `cache_icon_bytes`).

Les valeurs exactes sont celles de `crates/t3dd_controls/src/settings.rs`, qui est la source ; ce tableau en dit la portée et la prise d'effet. **Les bornes des caches (m6)** sont des bornes de mémoire : elles dépendent de l'écran et de la machine, non d'une préférence de la personne. Leur portée est donc « poste », et non « utilisateur » comme le code les a déclarées ; leur page, dans la fenêtre des réglages, n'est pas « Apparence » parmi les couleurs mais une section à part, « Mémoire du texte » (ou, à défaut d'une page « avancé » du web, la dernière section d'Apparence, nommée), et la page du web (`editeur-reglages.md` §3.6) la montre ainsi. La déclaration (`scope`, `category`) se corrige au lot E1b, dans `crates/t3dd_controls/src/settings.rs`, accordé à lui pour cette seule retouche. Deux limites dites, que le code a laissées : les deux listes de repli n'ont ni nombre maximal d'entrées ni longueur de nom (m7 : une borne se déclare dès que `SettingList` le permet) ; et `controls.text.han_fallbacks` n'est pris que par la clé du script : une mise en page qui passerait une langue ne l'emploierait pas (aucune n'en passe aujourd'hui ; le lot E2 le voit avant d'en passer une).

**Point 3 — le §14.1, la ligne E1b : ce qu'elle doit en plus.** La ligne E1b dit « ses lignes `use`, les arguments `&dyn`, les `LookValues` par défaut ». Elle y ajoute, parce que le lot E1 a changé ce que les composants font avec leurs valeurs par défaut, et que « aucune retouche ne change ce que l'on voit à l'écran » (§14.1) tient d'abord à ceci. Chaque point a son essai, côté éditeur :

1. **Le `SystemLook`.** À l'ouverture, l'éditeur lit du système si les boutons d'une fenêtre sont dans sa tête et la hauteur de sa barre de titre ; il les met dans un `SystemLook`, le passe à chaque `Look::chart` (à chaque densité, à chaque réglage changé) et ne le perd jamais quand le `Look` est refait (E2 le refait quand `controls.look.*` change). Essai : sous macOS, avec le défaut lu du système, la tête d'une fenêtre secondaire ne dessine aucun bouton ; sans quoi ils sont dessinés deux fois.
2. **Le presse-papiers.** L'éditeur donne le presse-papiers du système par `use_system_clipboard`, une fois à l'ouverture, la lecture bornée par `kept_units`. Elle reprend la lecture du presse-papiers de macOS que l'aperçu faisait lui-même. Essai : un texte copié dans un champ se colle dans une autre application, et l'inverse.
3. **Le texte.** L'éditeur charge le texte par `Text::load(chemin, valeurs)` et appelle `Text::apply` quand un réglage `controls.text.*` change, puis remet en page. Essai : changer `controls.text.size_body` change la taille de la ligne sans relancer. E2 le dit pour `controls.look.*` ; il le dit aussi pour `controls.text.*`.
4. **Les essais repartis vers l'éditeur**, à réécrire là-bas : les teintes `TINT_PLAYER` (l'encre de l'accent `0x6193f3`) et `TINT_LIGHT` (l'avertissement), avec les constantes `TAB`, `ACCENT_INK`, `TINT_LIGHT` et `TINT_PLAYER` gardées dans le thème de l'éditeur ; le mot « Catégorie » (l'essai `the_list_at_the_end_of_the_bar_keeps_one_category_by_a_surface_of_its_own` compare à un texte écrit en dur : l'égalité avec `labels::Label::PlaceCategory` en français est à vérifier côté éditeur) ; et la fenêtre des licences, qui nomme l'ensemble des icônes (`the_window_of_the_licences_names_the_set_of_the_icons`, avec `sample_data::LICENCES`).
5. **La densité serrée** garde les valeurs 388 et 268 (`FIELD_FOLD_ROW`, `FIELD_YIELD_ROW`), gardées dans le texte de leurs constantes, pour `editor.look.density` (E2).

La ligne E1b du §14.1 renvoie à ce point ; son critère de fin gagne les cinq essais ci-dessus.

**Ce que cette précision touche** : §4 (esquisse de `Look`, `Text`, `SystemLook`, `SystemClipboard`), §9 (la ligne `controls.text.mono_family`, les réglages `han_fallbacks`, `mono_fallbacks` et `cache_*`), §14.1 (la ligne E1b). Rien d'autre ne change ; le statut et le bloc « Validation » ne changent pas. À valider par DEC-233.

## Les aides d'essai de `t3dd_controls`, et les réglages du moteur dans l'éditeur

**Point 1 — l'option `test-support` de `t3dd_controls`.** Les aides d'essai des composants (les comptes de mise en page et de mise en forme du texte, `Shelves::part_rect`, `WALKS`, `TreeRow::name_rect`, `Canvas::clip_of` et `pixels_mut`, `Toolbar::due`, `widgets::test_kit`) sont ouvertes aux essais des autres crates par une option de crate, `test-support`, sans dépendance, sous `cfg(any(test, all(feature = "test-support", debug_assertions)))` (accordé le 2026-12-06 au code de la branche et à la règle de `docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates » ; la première écriture disait `cfg(any(test, feature = "test-support"))`, contraire à la phrase qui suit). **Où elles vivent** (m-6 de la troisième lecture) : à côté du type qu'elles fabriquent, règlent ou comptent, la forme que la règle admet, chacune sous les deux barrières : dans `crates/t3dd_controls/src/canvas.rs` (`Canvas::clip_of`, `pixels_mut`), `src/text.rs` (les comptes de mise en forme du texte), `src/widgets.rs` (les comptes de mise en page, `TreeRow::name_rect`, et la réexportation de `WALKS`), `src/widgets/category.rs` (`Shelves::part_rect`, le compteur `WALKS` et son incrément dans le code de la liste, l'incrément lui-même sous les deux barrières), `src/widgets/toolbar.rs` (`Toolbar::due`), et le module `src/widgets/test_kit.rs`, tout entier sous elles ; aucun de ces comptes n'existe dans un build livré. Seuls les `[dev-dependencies]` d'une crate qui les emploie la demandent : un build livré n'en bâtit rien. Ainsi les essais de l'éditeur prouvent « rien n'est remis en page » par le compte de mises en page, et non par la seule absence d'allocation, que des caches chauds ne distinguent pas ; et l'éditeur ne recopie aucune aide d'essai des composants (DEC-265). Même règle que l'option `hold-on-gpu` de la frontière Metal (`gpu.md` amendement [`030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte.md) ligne 6) : deux barrières, chacune suffisante — hors des essais de la crate elle-même, tout ce qu'elle ouvre n'existe que sous `all(feature = "test-support", debug_assertions)`, et seule une dépendance d'essai la demande.

**Point 2 — l'éditeur inscrit tous les réglages du moteur.** La fenêtre des réglages lit un registre que l'éditeur fait à l'ouverture comme le moteur le fait (§9) : il y inscrit **tous** les jeux de réglages que déclarent les crates du moteur, d'une seule liste (`engine_settings::inscribed`), chaque jeu pour le module que son domaine nomme. Un jeu laissé dehors l'est par une liste nommée, chacun avec sa raison (`LEFT_OUT` ; aujourd'hui `controls.look_values`, qui attend le lot E2). L'essai `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` (garde des sources de l'éditeur) échoue en nommant tout jeu déclaré par une crate du moteur que l'éditeur n'inscrit pas, et toute entrée périmée de la liste des jeux laissés dehors. Un lot du moteur qui ajoute un jeu de réglages le voit donc dans l'éditeur, ou fait tomber cet essai. **Précision (2026-12-21, contrôle par changement).** La garde tient en deux moitiés, sans rien perdre. L'éditeur épingle dans `crates/t3dd_editor/tests/fixtures/engine-sets.txt` chaque jeu que son hôte porte et chaque jeu laissé dehors ; son essai `the_sets_pinned_are_those_the_host_carries_and_leaves_out` compare ce fichier à `linked_sets` et à `LEFT_OUT`, et refuse un jeu laissé dehors pour rien. L'outillage lit les sources de chaque crate du moteur (`engine_sets` d'`xtask`) : il échoue en nommant tout jeu déclaré ni porté ni laissé dehors dans ce fichier, et toute entrée laissée dehors que nulle crate ne déclare. Cette moitié tourne à chaque changement d'une crate (étape `tooling-tests`) sans compiler l'éditeur ; celle de l'éditeur tourne dès que l'éditeur ou une crate dont il dépend change, seul cas où ce qu'il porte change.

**Point 3 — le presse-papiers d'essai.** L'essai du copier-coller avec une autre application emploie toujours le même presse-papiers nommé, vidé à la fin par un gardien, sous un verrou de fichier du dossier temporaire pour que deux essais lancés en même temps s'attendent : le libérer demande un appel que la liaison employée (`objc2-app-kit` 0.3.2) n'expose pas sans `unsafe`, ce qu'un essai ne justifie pas (DEC-083) ; un seul presse-papiers reste donc inscrit, vide, et le fichier de verrou reste vide dans le dossier temporaire. La passe en fenêtre (copier-coller réel avec une autre application) se fait à la fin du lot, par l'agent qui conduit.

**Point 4 — ce que le code a fixé en plus.** (a) **Dépendances neuves de l'éditeur** : pour inscrire leurs réglages (point 2), `t3dd_module`, `t3dd_gpu`, `t3dd_input`, `t3dd_link` et `t3dd_mcp` (celle-ci sans ses options par défaut, donc sans serveur) : l'éditeur n'en appelle que les déclarations (`ModuleDefinition::declare`), jamais `prepare` : aucun appareil, aucun fil ; et l'option `NSRange` d'`objc2-foundation`, pour la lecture bornée du presse-papiers. Elles remplacent la phrase « aucune dépendance neuve » pour ce lot. (b) **Les modules d'inscription** suivent ce que fait le moteur (le module qui déclare le jeu), non le seul préfixe du domaine. (c) **La ligne « Taille du texte »** écrit `controls.text.scale` dans le registre ; ses bornes et son pas viennent du réglage. (d) **`--icons` et `--icon-bytes`** sont bornés à la lecture de la ligne de commande par la plage déclarée de `controls.text.cache_icons` et `cache_icon_bytes` : une valeur hors plage est refusée avec un message qui la nomme (`--icon-bytes 4096` l'est). (e) **La barre de titre** : quand la sonde du système échoue, sa hauteur retombe sur celle de macOS (28 points, barre standard d'une fenêtre à titre sans barre d'outils), et les boutons restent où la plateforme les met. (f) **La fenêtre des réglages** range chaque domaine sur sa page, les bornes des caches du texte dans la section « Mémoire du texte », et grise avec sa raison une ligne qui n'a pas d'effet dans l'éditeur.

## La toile lue par pixels et le compte des pixels d'une couleur dans les essais, écrits une fois

- `Canvas::pixels(&self) -> &[Pixel]`, publique : les pixels de la toile, rangée par rangée ; la lecture qu'écrivaient à la main `Glyph::picture` (`widgets/marks.rs`), les essais du texte, de la fonte et de la vue de l'éditeur (`bytes()` coupé en morceaux de quatre). Rien ne change de son coût : la même tranche, sans copie.
- `widgets::test_kit::count_of(canvas, color)`, dans les aides d'essai de la décision intégrée 3 : le nombre des pixels d'une couleur ; écrit une fois au lieu de `lit` (essais de `font.rs`) et de `count` (essais de `space.rs` de l'éditeur).
- Le court texte sur la pile des composants (`widgets::Small`, `SMALL_BYTES` octets) devient un alias du texte sur la pile du socle (`t3dd_base::StackText<SMALL_BYTES>`, `core.md` amendement [`038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu.md) point 6), qui garde le début qui tient, coupé entre deux caractères ; `t3dd_controls` gagne donc `t3dd_base` parmi ses dépendances publiques (`public-deps` de son `Cargo.toml`), puisque le type paraît dans son API. Rien d'autre ne change : la même place sur la pile, le même texte coupé.

## Le rectangle des composants, un centrage, l'air de l'en-tête

**Point 1 — l'API publique de `t3dd_controls` qui change.**
- **Ajouté à `widgets::Rect`** (entiers, `#[inline]`, `const` quand le langage le permet, sans allocation) : `contains_exact` (un point en double, celui de la fenêtre), `centre` (le centre exact, en double), `fits` (dans une toile), `within`, `overlaps`, `inset`, `inset_x`, `inset_y`, `split_top`, `split_bottom`, `span_x` (une colonne à une abscisse, bornée au rectangle), `halves_apart` (ses deux moitiés côte à côte, séparées d'un écart, jamais sous zéro : les deux captures d'un raccourci de l'éditeur et les deux bouts d'une étendue d'un formulaire), `middle_px` (le centre arrondi à la grille), `centred_x`, `centred_y`, `centred`, `square_at_start`, `bounding`, `pixels` et `numbers` (le coin, la largeur et la hauteur, comme la toile les prend).
- **Ajouté à `numbers`** : `centred_in(start, length, size)`, la seule écriture d'un centrage sur la grille des pixels (la moitié de la place restante, tronquée), autour d'un point avec une longueur nulle. `centred_x`, `centred_y`, `Text::centred`, l'alignement au milieu d'une surface et tous les centrages des composants et de l'éditeur passent par elle ou par les méthodes du rectangle.
- **Retiré** : la fonction libre `middle_of` (ses appelants prennent `Rect::centre`) ; `HALVES_F32` et `HALVES_F64` (une division par deux devient un produit par la demie du socle, `HALF` ou `HALF_WIDE`, au même bit près) ; `HALVES_USIZE` (la recherche par moitiés prend `usize::midpoint`) ; `AXIS_ENDS` (un axe a deux bouts comme tout segment : `SPAN_ENDS`). `HALVES_U16` passe interne. `split_left` et `split_right`, ajoutées plus tôt dans le lot, sont remplacées par `span_x`.
- **Changé** : `right` et `bottom` sont saturés au bout des nombres (le rectangle de l'éditeur l'était) ; `HALF` et `HALF_WIDE` ne sont plus écrits par la crate : ce sont ceux de `t3dd_math` (`core.md` amendement [`059-le-rectangle-du-plan-dans-la-crate-des-maths`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/059-le-rectangle-du-plan-dans-la-crate-des-maths.md)), réexportés pour la crate seule ; `TWICE_F32`, `TWICE_USIZE` et `HALVES_U16` s'écrivent sur `TWICE` ou `HALVES` (une valeur, un endroit) ; `draw_unsaved_mark` prend la gauche de la marque et son milieu au lieu de son centre, la place d'une marque (réglage changé, document non enregistré) étant écrite une fois (`name.rs`, `draw_mark`).
- **Les tests d'un point et le centre** s'écrivent sur le rectangle du plan de `t3dd_math` (une conversion de quatre entiers en double, en ligne, sans allocation) : `contains_exact` sur `t3dd_math::Rect::contains`, `centre` sur `t3dd_math::Rect::centre`.

**Point 2 — le second `Rect` de `ui.rs`, fermé.** Le rectangle propre de l'éditeur (`ui::Rect`, champs `width` et `height`) devient un alias de celui des composants ; ses méthodes à lui (`cut_to`, `overlaps`, `bounding`, `pixels`, `fits`, `within`, `numbers`) sont celles des composants, et `control()` n'a plus lieu d'être. Le doublon restant de `ui.rs` (le §13, ligne « un doublon ») attend le pas 5.

**Point 3 — la promesse du §4 (l'esquisse de `t3dd_controls`) (« devient le rectangle de `t3dd_math` au pas 5 »), tenue au pas 5.** `t3dd_math::Rect` est le rectangle du plan, en double ; celui des composants compte des pixels entiers, que le dessin, les zones de clic et les rectangles changés demandent exacts. Ce lot n'en fait pas un seul type : le rectangle des composants **s'écrit déjà sur** celui du plan pour ce qu'ils ont en commun (le test d'un point, le centre). La promesse reste pour le pas 5 : le rectangle des pixels y entre dans `t3dd_math`, à côté de celui du plan, avec la conversion entre les deux, par un amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; elle n'est pas retirée.

**Point 4 — l'en-tête : une bande, autant d'air dessus que dessous** (la promesse du §3.4, « l'en-tête (une ligne, autant d'air dessous que dessus, écart voulu 3) »). La bande de l'en-tête et la tête de la fenêtre principale ont une seule source, `theme::header_band` (la barre du titre de la charte, `title_bar`, au pixel). `theme::header_line` donne l'air au-dessus de la ligne du contenu, la moitié tronquée de la place que laisse un contrôle, et la hauteur de la ligne, la bande moins deux fois cet air : **le pixel impair va à la ligne**, l'air dessous restant égal à l'air dessus.
- **Ce qui change à l'écran.** Aux échelles entières (1 et 2) et à 1,5 et 2,5, rien : la place autour de la ligne est paire. À 1,25 et à 1,75 (bande de 50 et 70 pixels, contrôle de 35 et 49), la ligne du contenu de l'en-tête (le bouton des réglages, le choix du projet, la scène, la lecture) et la rangée des trois boutons du système sont d'un pixel plus hautes (36 et 50), et l'air sous la ligne redevient égal à l'air dessus (7 et 10). L'air au-dessus et la bande ne changent pas. Au tour 3, la bande de ces échelles avait gagné le pixel qu'elle perdait, et ce qui est dessous (panneaux, rails, document) était descendu d'un pixel.
- **Les marques.** À une échelle où leur diamètre est impair (1,5 : 9 pixels), la marque d'un réglage changé et celle de la scène non enregistrée de l'en-tête bougent d'un demi-pixel. Les autres centrages passés par `centred_in` donnent les mêmes valeurs, sauf ceux de la fenêtre « À propos » (la marque, le bouton, les lignes) qui centraient en deux temps (le milieu, puis la moitié de la taille) et peuvent venir d'un pixel à gauche quand la largeur et la place n'ont pas la même parité.
- **Les essais.** `the_header_keeps_as_much_air_under_its_line_as_over_it_and_the_rails_start_at_its_end` (`shell.rs`) vérifie l'air égal à 1, 1,25, 1,5, 1,75, 2 et 2,5 ; il est rouge à 1,25 si le pixel impair va sous la ligne. `the_band_of_the_header_is_as_high_as_the_head_of_the_window` (`editor.rs`) garde la bande égale à la tête. Le manuel (`docs/help/en/editor/editor.md`) le dit.
- **Face à la charte.** Aucun texte n'impose la hauteur de la ligne de l'en-tête. La charte donne le contrôle et le bouton d'en-tête à 28 points (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md`) ; ses valeurs sont des défauts en points, et l'arrondi aux échelles fractionnaires est le nôtre. À 1,25 et 1,75, la bande moins un contrôle laisse une place impaire : l'écart voulu 3 (la marge sous le contenu égale à la marge au-dessus, le contenu ni plus haut ni plus bas, la hauteur de l'en-tête jugée bonne) et un contrôle exact au pixel ne peuvent pas tenir ensemble, et c'est le contrôle qui prend le pixel (36 pixels, soit 28,8 points, au lieu de 35).

## L'état d'un contrôle qu'on presse, écrit une fois ; des traductions fausses

**Point 1 — un seul état pressable dans `t3dd_controls` (DEC-265).** `Toggle`, `Checkbox` et `ButtonState` écrivaient chacun le même état (le pointeur, `disabled`, `new`, `event`, `cursor`), et `AssetField` refaisait « un clic, Entrée ou Espace » à la main. `ButtonState` est cet état, pour tout contrôle qu'on presse, et un clic ou une touche passe par une seule lecture, `ButtonState::played` (interne à la crate), avec les touches de chacun : Entrée ou Espace pour un bouton et pour ouvrir la liste d'un champ de fichier (`PRESSING_KEYS`, que `MenuButton` lit aussi pour s'ouvrir), Espace pour un interrupteur et une case (`TURNING_KEYS`).
- **`Toggle` et `Checkbox`** sont écrits une fois, par une macro locale de `tick.rs` (`turning_control!`) : la même structure, le même `new`, `event`, `cursor`, et une méthode publique neuve, `set_disabled(bool)`. Leur état reste privé : le champ public `disabled` des deux est retiré (`toggle.set_disabled(true)` le remplace), et rien ne peut jouer l'interrupteur avec les touches d'un bouton. **Une seule façon de griser** : le champ public `disabled` de `ButtonState` devient privé lui aussi ; `ButtonState::set_disabled(bool)` grise, `ButtonState::disabled()` le lit, et tous les appelants des composants et de l'éditeur passent par eux. Le reste de leur API (`at_end`, `at_start`, `draw`) ne change pas. Une macro plutôt qu'un type commun dont les deux seraient des alias : leur dessin et leur place diffèrent, et deux alias d'un même type ne pourraient pas porter deux `draw`.
- **`AssetField`** tient son champ comme un `ButtonState` (`opener`), jamais grisé lui-même : le champ grisé tout entier ne prend aucun événement, comme avant.
- **Un contrôle grisé ne prend aucun appui** : un bouton, un interrupteur ou une case grisés ne se montrent plus enfoncés sous un appui, les griser lâche l'appui qu'ils tenaient (`ButtonState::set_disabled(true)` appelle `Pointer::let_go`, une méthode neuve, interne à la crate), et un relâchement après qu'ils sont redevenus jouables ne joue rien ; le pointeur au-dessus est suivi comme avant (la bulle d'aide dit pourquoi ils sont grisés). C'était la règle de l'interrupteur et de la case ; c'est maintenant celle du bouton aussi.
- **Restés à part, parce que leur règle est autre** : `Slider` (un glissé, pas un clic), `Select` et `MenuButton` (ils s'ouvrent à l'appui, pas au relâchement, comme une liste du système), `ColorField` (son carré de couleur n'a pas de touche : elles vont à sa valeur ; son `disabled` grise le champ entier), `SectionHead` (sa ligne n'est jamais grisée et n'a pas de touche), et les `disabled` de `MenuItem`, `Tool`, `ToolList` et `BarTool` (`widgets/browser_bar.rs`), qui sont des données que l'appelant donne à chaque dessin, pas un état gardé : il n'y a aucun appui à lâcher, et la ligne grisée de « ⋯ » se lit par le `disabled` de son `MenuItem`. Tous lisent le clic par le même `Pointer`. Restent aussi à part, avec leur champ public `disabled`, les **champs de saisie**, qui ne sont pas des contrôles qu'on presse et ne tiennent aucun `ButtonState` : `TextField` (`widgets/field.rs`), `NumberField` (`widgets/number.rs`) et `AssetField` (`widgets/asset.rs`, le champ entier ; son bouton d'ouverture, lui, est un `ButtonState`). Griser un champ ne lâche pas un appui : il défait ce qui est en cours à son événement suivant, et le dit à l'appelant — la saisie de `TextField` est abandonnée (`Intent::Reverted`), `NumberField` rend la valeur d'avant la saisie (`Intent::Cancelled`) et oublie son glissé, `AssetField` ferme sa liste ouverte (`AssetIntent::Closed`). Les faire passer par `ButtonState::set_disabled` leur donnerait une règle qui n'est pas la leur (lâcher un appui qu'ils ne tiennent pas) et ferait perdre à l'appelant ce retour ; une seule règle commune aux champs serait un autre chantier, celui de `Select`, `Slider` et `ColorField` avec eux.

**Point 2 — des traductions fausses dans la table des mots (`labels.rs`).** Écrites d'après le texte de l'éditeur web, et non d'après l'anglais, des traductions disaient autre chose que lui. Ce qui change à l'écran :
- `SkyCloudSkyLight`, en chinois : « 环境光遮蔽 » (occlusion ambiante) devient « 天空光 » (lumière du ciel), le mot de la section de la lumière du ciel.
- `GenFamilyTexture`, en chinois : « 材质 » (matière, le mot de `DocumentMaterial`) devient « 纹理 » (texture).
- Les valeurs par défaut, unités et bornes écrites dans une langue alors que l'anglais ne les dit pas sont retirées : un défaut écrit dans un texte ment dès qu'il change (règle 4), et chaque langue dit ce que dit l'anglais. En chinois, `SkyCoverageHelp`, `SkyCloudDensityHelp`, `SkyPatternSizeHelp` et `SkyCloudSkyLightHelp` ; en espagnol, `SkyMaxOpacityHelp`, `SkyFogStartHelp` et `SkyBaseHeightHelp` ; en turc, `SkyInFogHelp` ; en portugais, `SkySunLeastHelp`, `SkySunHaloHelp` et `SkyThicknessHelp`.
- Les aides du ciel en turc, traduites d'un autre texte que l'anglais (le soleil y était réglé en tangage, lacet et roulis ; des couleurs « linéaires », des unités, des bornes et des défauts que l'anglais ne dit pas), sont traduites à nouveau d'après l'anglais : `SkyHazeStartHelp`, `SkyGainHelp`, `SkyAirGainHelp`, `SkySunLeastHelp`, `SkySunHaloHelp`, `SkyGroundColourHelp`, `SkySunPlaceHelp`, `SkySunIntensityHelp`, `SkyNaturalTintHelp`, `SkyTemperatureHelp`, `SkySunColourHelp`, `SkyDiskSizeHelp`, `SkyCastsShadowsHelp`, `SkyDiskTintHelp`, `SkyShadowsInAirHelp`, `SkyLightIntensityHelp`, `SkyLightColourHelp`, `SkyColourBelowHelp`, `SkyBelowShareHelp`, `SkyLiveCaptureHelp`, `SkyCaptureSizeHelp`, `SkyFogDensityHelp`, `SkyFogColourHelp`, `SkyFalloffHelp`, `SkyBaseHeightHelp`, `SkyMaxOpacityHelp`, `SkyFogStartHelp`, `SkyAltitudeHelp`, `SkyThicknessHelp`.
- `RowGeometryPoolHelp`, en anglais : seul il disait que la couverture racine se tient « à côté de la réserve, jamais dedans », quand les quatorze autres langues et la référence du web (`trillion3d-geometrie-et-lod.md` §5.4, `trillion3d-niveaux-de-rendu.md` : les pages racines dans la région racine de la réserve) disent autre chose ; l'anglais dit maintenant ce que disent les autres langues. Dans les quinze langues, sa taille se dit en Mio (la valeur que la fenêtre montre et règle, `sample_data.rs` : 512 sur 0 à 4 096) et non plus en octets, et le défaut écrit dans le texte est retiré (règle 4).
- `RowTexturePoolHelp`, de même : la fenêtre règle la réserve des textures virtuelles en Mio (`sample_data.rs` : 256 sur 0 à 4 096), quand le texte la disait en octets dans les quinze langues et y écrivait un défaut de 512 Mio (536 870 912 octets) qui n'est pas celui de la fenêtre ; l'anglais, seul, ne disait que la taille, le défaut et le partage entre les deux atlas. Dans les quinze langues, la taille se dit en Mio, aucun défaut n'est écrit (règle 4), et l'anglais dit ce que disent les autres langues (le partage égal entre l'atlas de couleur et l'atlas de données, et ce que coûte une réserve plus grande).
- `SkyHazeStartHelp`, en chinois : la phrase prend son point final, qui manquait.

**Point 3 — lots et fichiers** : `crates/t3dd_controls/src/widgets/{button.rs, pointer.rs, tick.rs, tests.rs, surface_tests.rs, asset.rs, menu_button.rs, browser_bar.rs, capture.rs, chip.rs, model.rs, panel_head.rs, property.rs, toolbar.rs, tree.rs}`, `crates/t3dd_editor/src/{config.rs, labels.rs, editor_windows.rs, panels.rs}`.

## Les trois composants du calibreur : les volets d'un onglet, le volet d'une image reçue, la courbe d'un compte

**1. Ce que le lot livre, et d'où il vient.** Les trois composants que `011-affichage-a-l-ecran-et-latence`, A1.12
(« Composants ») demande à `t3dd_controls` avant le temps 0 du calibreur, et que le §3.12 et la ligne
`composants-calibreur` de la file unique (§14.2, rang 3) donnent à ce lot : la division d'un onglet en
un à quatre volets (A1.2 C), le volet qui montre une image reçue (A1.2 D et H), la courbe d'un compte sur
la durée (A1.2 H). Chacun suit le contrat du §3.5 (l'état dans le composant, fait une fois ; `event` rend
une intention ; `draw` dessine au rectangle ; le style vient de `Look`), n'a qu'une écriture (DEC-265) et
réemploie ce qui existe : la poignée de partage (`Sash`) pour les gouttières, l'état vide (`EmptyState`)
pour un volet sans image, le rectangle et ses centrages (décision intégrée 13), la courbe de transfert sRGB du
socle (`t3dd_math::color`). Recherche faite avant d'écrire (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.14) : aucun composant de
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

**Ces réglages ne contredisent pas `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (« le calibreur n'écrit aucun réglage neuf », décision intégrée 1).**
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
gouttière) ; un changement de style ou de mots est à l'hôte, qui repeint alors tout (décision intégrée 11,
point 2). **Aucun n'alloue en se redessinant**, ni la courbe en lisant une valeur, ni le volet en
recevant une image des mêmes côtés : prouvé par des essais.

**4. Les réglages** (au §9, à la suite de `controls.look.*`) :

Réglages ajoutés à la table « Réglages » du §9 (`011-editeur-surface-de-commande.md`) : `controls.look.pane_least`, `controls.look.pane_split`, `controls.look.curve_values`, `controls.look.curve_line`, `controls.look.image_pixels_kept`.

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
  l'hôte (`editor.image.panel`, décision intégrée 11, point 9) couvrent le dessin d'un volet.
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
(`t3dd_editor/src/panes.rs`). Le lot attendait, pour sa fusion, l'accord du mainteneur sur `011-affichage-a-l-ecran-et-latence` (dit par la conformité, porté par l'agent qui conduit) : il est donné, questionnaire du
2026-12-12 (DEC-315).

**Repris à la reprise du lot (2026-12-12).** `develop` fusionné dans la branche (les décision intégrée 16 et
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

**8. Ce que cette précision touche.** Le §3.5 gagne trois composants à sa liste (`PaneSplit`, `ImagePane`,
`CountCurve`) ; le §9 gagne les cinq lignes du point 4 ; la ligne `composants-calibreur` du §14.2 garde
son contenu et sa place, ses fichiers lus selon le point 2. Le statut et le bloc « Validation » ne
changent pas.

## La liste des composants suit le lot L2b d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`

1. **§3.5, la liste** : `AlertLine` devient **`ActionLine`** (avec `ActionWords`), la seule « ligne qui agit » :
   ses mots dans leur encre, pliés ou coupés, l'état de son bouton et son événement ; l'alerte d'un raccourci
   déjà pris et la note d'une ligne de réglage passent toutes deux par elle (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` décision intégrée 3,
   point 5). **`Tag`** s'ajoute aux pièces dessinées seulement : une étiquette lue, jamais jouée, qui partage
   avec `Chip` l'écriture de son fond, de sa marge et de son style (même décision, point 4). `SettingLine` se
   pose une fois (`lay`), se place (`at`) et se dessine (`draw`), avec `SettingWords` (point 3).
2. Le tableau de `widgets.rs`, qui fait foi (§3.5), porte déjà ces lignes depuis L2b.
3. **§14.2, les lignes de L2b et de L3** (rang 5), leurs fichiers comme `editeur-reglages.md` §14 les donne depuis
   son décision intégrée 3 : L2b `composants-reglages` possède, en plus de `crates/t3dd_controls/src/widgets/{number.rs,
   slider.rs, setting.rs, marks.rs}` et de leur ligne de `widgets.rs`, hors de sa ligne : `widgets/{property.rs,
   chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs`
   et `app.rs` de `t3dd_editor` ; il est fusionné avant `lot/doublons-28-petits`. L3 `reglages-provenance` garde
   `settings_origin.rs` (neuf), `config.rs`, `labels.rs` : le cadenas existe déjà (`Icon::Padlock`), aucune icône ne
   lui revient.

## Les tables des panneaux, des zones, des fenêtres et des langues, écrites une fois

`WaitMethod` et toute table `ALL` de la même forme s'écrivent de la même façon (« zéro doublon »). Aucun nombre écrit dans un mot, un octet, un événement ou un fichier ne change ; aucun réglage, code d'erreur, commande, `unsafe` ni dépendance neufs.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_base::define_choice_table!`** (`core.md` amendement [`076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md) point 10), gardée dans la crate (`pub(crate)`), écrit `ALL` et `rank` de `PanelId`, `WindowKind`, `PanelZone` (`crates/t3dd_editor/src/session.rs`), `Edge` (`ui.rs`), `Bar` (`view_tools.rs`), `EntityKind` (`swarm.rs`), `Language` (`labels.rs`), `LogLevel` et `LogTopic` (`command.rs`), et `from_rank` de ceux dont le rang est relu (tous sauf `Bar`, `LogLevel`, `LogTopic`). Retirés : leurs `ALL` écrits à la main, `index` (le rang, que 110 appels lisent désormais par `rank` ; les liens de la documentation vers `PanelId::index`, dans `session.rs` et `layout.rs`, pointent vers `PanelId::rank`), les trois `of(index: u32)` (une seule aide, `session::by_place(from_rank, index)`, convertit un numéro de commande), `Edge::rank` et `Bar::index` écrits à la main, et le bloc vide `impl WindowKind {}`. **Le rang écrit et relu par la même table** (relecture du 2026-12-13, tour 2) : la composante d'une entité (`EntityKind::component`) s'écrit par `rank`, relue par `from_rank` (`EntityKind::of`), chaque rang tenant dans son octet par la borne de la table (`core.md` amendement [`076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md) point 14 ; l'assertion propre de `swarm.rs`, posée au tour 3, devenue un doublon, est retirée par la relecture de conformité du 2026-12-13) ; les parties du calque (`Part::rank`, `Part::of_rank`, `app.rs`) et le sous-menu « Déplacer » d'un panneau (`panel_menu.rs`) lisent une zone par `PanelZone::rank` et `PanelZone::from_rank` au lieu d'une recherche dans `PanelZone::ALL` ; le bit d'un niveau et d'un sujet du journal de sortie est leur `rank` (`LogLine::shown`), au lieu de `as usize`. `PANEL_COUNT`, `WINDOW_KINDS`, `ZONE_COUNT` et `LANGUAGE_COUNT` valent la longueur de `ALL`. **Relecture de conformité du 2026-12-13, les tables restantes de cette forme**, dans leur crate : `Way` (`navigation.rs` : `WAY_COUNT` vaut `Way::ALL.len()` au lieu du numéro de la dernière variante plus un, les touches d'une direction s'indexent par `way.rank()`), `Level` (`settings_target.rs` : la table `LEVELS` écrite à la main devient `Level::ALL`, la recherche de son rang par `position` devient `rank`, et son bit dans `Admits` vaut `1 << self.rank()`, une assertion à la compilation vérifiant que chaque niveau est un bit de l'octet) et, dans `t3dd_controls`, `Style` (`text.rs` : `STYLE_COUNT`, écrit à la main 17, vaut `Style::ALL.len()`, et la place d'un style dans la table de ses looks est son `rank` ; un style ajouté sans sa ligne arrête de nouveau la compilation) prennent la macro. Gardé : `Action` (`command.rs`, `kind_rank`), dont une variante porte un champ (`core.md` amendement [`076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md) point 13) | §4 |
| 2 | **Les langues** : la table `LANGUAGES` (une langue et son code par ligne) devient `Language::ALL` et `Language::code`, un `match` ; le script de construction (`crates/t3dd_editor/build.rs`) lit la liste des langues dans les bras de `code`, dans le même ordre : la liste déclarée à macOS ne change pas. **La construction échoue** (relecture du 2026-12-13, tour 2) si le nombre des codes lus diffère du nombre des langues de la table `define_choice_table!(pub(crate) Language { … })`, qu'elle compte aussi, par leurs seuls noms (ni ligne vide ni commentaire, relecture du 2026-12-13, tour 3) : un bras de forme inattendue n'arrête plus la lecture en silence | §4 |
| 3 | **Ce qui change de visible** : rien | — |
| 4 | **Essais** : `every_panel_zone_and_window_is_at_its_place_in_its_list` (`session.rs`), la boucle de `the_folds_of_the_opening_are_those_of_their_panels` qui vérifiait chaque panneau à son rang (`panels.rs`) et celle du journal de sortie qui vérifiait le bit de chaque niveau et de chaque sujet (`command.rs`) sont retirés, la compilation vérifiant ces tables. `a_language_is_read_from_its_code_and_numbers_take_its_decimal_sign` (`labels.rs`) vérifie en plus que chaque langue est relue de son code (`from_code(l.code()) == Some(l)`) | §12 |

## Deux composants pour le calibreur : la tête d'un volet choisi, et les segments

| # | Ce qui est fixé | Où |
|:--:|-----------------|----|
| 1 | **`PanelHead` étendu, pas doublé** : son titre devient un `PanelTitle` (ses mots ; `chosen`, le panneau choisi parmi ceux de sa sorte, ses mots alors sur l'accent ; `note`, un `PanelNote` : des mots en `muted` après le titre, mesurés une fois à sa création, `PanelNote::NONE` pour aucune ; le calibreur garde la sienne avec les segments, mesurée de nouveau seulement quand la langue ou l'apparence change) ; `PanelTitle::plain` garde le contrat d'avant pour les panneaux (`ui.rs`). Le titre se coupe à la place de ses outils ; avec une note, il lui laisse ce qu'elle demande, jamais moins de sa part de la place, `controls.look.panel_title_least_share` (la moitié par défaut) : dans une tête étroite les deux se coupent, aucun ne disparaît (la note « ne suit pas encore les réglages » restait invisible dans deux volets côte à côte d'une fenêtre de 1 440 points). La pose des boutons d'une tête (chaque outil noté comme la pièce qu'il joue, la fermeture, celui sous le pointeur) est écrite une fois dans `Paint::head_buttons`, que la tête d'un panneau et celle d'un volet emploient. Le volet du calibreur prend la hauteur et le fond d'une tête de panneau (`panel_head`, `panel`) : relancer (une image d'essai seulement), les réglages qu'elle juge, le filet, fermer | `widgets/panel_head.rs`, `ui.rs`, `calibrator.rs` |
| 2 | **`Segmented` (avec `Segment`), neuf** : aucun composant de choix exclusif en rangée n'existait (`TabStrip` dessine des onglets de documents, `Toolbar` des outils à glyphe, `RadioList` une colonne de ronds ; l'ancien interrupteur de segments de l'aperçu, que plus rien ne dessinait, est parti le 2026-12-01). Il suit le sélecteur de vues de l'éditeur web (`ViewSwitch`), **sans écart** : une auge au fond du panneau, bordée, aux coins moyens, l'espace `segment_inset` autour des segments et entre deux ; les segments jointifs, de la hauteur d'un contrôle, aux petits coins, leurs mots d'une ligne (`segment_style` : 12 points sans graisse, le `text-xs` du web) avec la marge d'un bouton, chacun mesuré une fois à sa création (`Segment::new`) ; le choisi sur l'accent (mots `accent_content`), les autres clairs et `muted`, en couleur du texte sous le pointeur ; **chaque segment a sa bulle**, ce que montrer cette disposition donne, jamais ses mots redits (le `hint` du web ; `Segmented::tip`, cinq phrases dans les quinze langues). **Tous les segments se jouent**, comme ceux du web : une disposition qui ne loge pas les volets ouverts est refusée par sa commande (`editor.calibrator.layout.set`, code `editor.too_few_panes`), dont le message va au journal et à la barre d'état comme tout refus ; aucun état grisé (le conducteur l'a retiré, DEC-090 : pas d'écart au web sans le mot du mainteneur). Il se joue au clavier par le seul moteur d'un choix (`choice.rs`, `Choice::event_walking`, sans seconde écriture du pointeur) : un clic choisit, les flèches Gauche et Droite font le tour de la rangée (du dernier au premier, et retour), Début et Fin vont à ses bouts ; son hôte note la rangée comme une seule pièce (`Hit::CalibratorLayouts`, qui prend le focus à la pression, puis les touches, et le pointeur qui la survole) | `widgets/segmented.rs`, `widgets/choice.rs`, `calibrator.rs`, `app.rs` |
| 3 | **Les deux réglages neufs** : `controls.look.segment_inset` (2 points, le `p-0.5 gap-0.5` du `ViewSwitch` du web) et `controls.look.panel_title_least_share` (0,5 : la part de la place qu'un titre suivi d'une note garde au moins, pour que les deux se voient dans une tête étroite ; une proportion de l'apparence, réglable comme `label_share`), déclarés comme les autres mesures de l'apparence (`theme`, `LookValues`, `Look`), montrés par la fenêtre des réglages avec eux | `theme.rs`, `settings.rs`, `widgets.rs` ; et, pour le calibreur, l'ensemble neuf `editor.calibrator.*` (point 7) |
| 4 | **`--open calibrator.<vues>`** : ouvre chaque vue (séparées par des virgules ; une mire par son nom, une image d'essai par `test-image@<backend>`) par la commande que joue sa ligne d'`Outils › Débogage`, tous les noms lus d'abord (`calibrator::subjects_named`) : un nom faux refuse la liste entière, aucune vue ouverte ; avec `--snapshot`, la prise d'image du calibreur, comme les autres valeurs de `--open` le font de leur contrôle | `app.rs`, `args.rs` |
| 5 | **Essais**, chacun disant la faute qu'il voit : `a_run_of_segments_lays_them_touching_inside_its_trough`, `the_chosen_segment_is_on_the_accent_and_the_one_under_the_pointer_is_lit_with_its_bubble`, `drawing_a_run_allocates_nothing`, `a_run_is_played_by_a_click_and_walked_by_the_keys_as_the_web_switch`, `a_row_walked_by_the_keys_goes_round` ; `the_head_of_the_panel_chosen_has_its_title_in_the_accent_and_its_note_after_it`, `drawing_the_head_of_a_panel_allocates_nothing` ; dans l'éditeur, `every_layout_plays_and_its_command_refuses_and_each_pane_notes_the_buttons_of_its_head` ; `drawing_the_panes_allocates_nothing` (décision intégrée 23) couvre le calibreur entier | `widgets/segmented.rs`, `widgets/choice.rs`, `widgets/tests.rs`, `calibrator/tests.rs` |
| 6 | **Corrigé au second tour de la relecture** (décision intégrée 23 précisé) : une vue ramenée d'une fenêtre dans un volet a un lancement à elle (`launches` monte, comme pour `program.launch`) : le fil du lancement d'avant ne prend jamais son dossier ; une image n'est prise que pour une vue qui joue et pour le lancement qu'elle attend (`View::takes`) ; le plan de `view.move` refuse comme l'appel un retour dans un volet quand les quatre sont pris ; la fin de ce qu'a dit un programme se lit après les blancs de la fin du fichier ; le nombre des volets d'un refus vient de `MOST_PANES`. Essais : `a_fifth_test_scene_opens_in_a_window_of_its_own` (étendu), `the_words_a_program_said_are_read_past_the_blanks_at_its_end`, `a_list_of_views_with_a_wrong_name_is_refused_whole` | `calibrator.rs`, `app.rs`, `command.rs`, `child.rs` |
| 7 | **Repris après la conformité** (les décisions du conducteur, DEC-090) : les segments sans état grisé (point 2) ; une bulle par segment ; **deux réglages déclarés** pour ce qui était écrit en dur, dans un ensemble neuf `editor.calibrator.*` (catégorie « debug ») : `list_column_share` (0,25 : la part de la largeur de la liste des mires de chaque colonne sauf le nom ; suivi par sa version, comme les autres réglages suivis, appliqué aussitôt, `CalibratorShown::follow_settings`) et `said_bytes` (600 : ce qu'un échec cite au plus de la fin de ce qu'a dit le programme, lu à chaque lancement) ; **les raisons d'un échec dans la langue de la fenêtre** (`child::Failure` : ce qui a échoué, une phrase dans les quinze langues, et ce que le système ou le programme a dit, tel quel ; `editor.calibrator.status` les dit en anglais) ; `the_editor_never_waits_on_a_child` : cinq lancements et cinq arrêts d'un programme qui tourne (l'arrêt mesuré une fois le programme parti), la médiane des lancements et celle des arrêts tenues sous une période d'image de l'éditeur (un à-coup d'une machine chargée ne la fait pas échouer ; un éditeur qui attendrait son programme, 30 s, échoue chaque fois). Le réglage `list_column_share` est suivi par sa version et appliqué aussitôt (`CalibratorShown::follow_settings`) ; ce que dit une raison d'échec est séparé de ce dont elle parle par le signe de la langue (`Label::SaidAfter`, l'espace avant « : » en français). Essais : `a_test_image_that_failed_says_why_in_its_pane` (en français), `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` (étendu), `a_change_of_the_settings_of_the_calibrator_applies_at_once`, `a_program_that_said_nothing_is_quoted_by_its_status_alone`, `the_line_of_the_views_waiting_and_the_bubble_of_a_segment_allocate_nothing` (la ligne des vues en attente, bouton actif et grisé, et la bulle d'un segment : aucune allocation) | `calibrator.rs`, `child.rs`, `settings.rs`, `engine_settings.rs`, `labels.rs`, `app.rs`, `panels.rs`, `sample_data.rs`, `command.rs` |

**Les fichiers de `t3dd_controls`.** Ce lot touche, par exception, des fichiers de la crate des composants (`widgets.rs`, `widgets/{panel_head.rs, segmented.rs (neuf), choice.rs, property.rs, tests.rs}`, `theme.rs`, `settings.rs`) : la consigne du conducteur du 2026-12-14 les lui donne, pour que le calibreur ne dessine rien à la main (DEC-265) sans attendre un lot de l'agent des composants.

*La référence, lue le 2026-12-14 :* l'éditeur web, `src/components/ViewSwitch/ViewSwitch.tsx` (l'auge `bg-panel border rounded-md p-0.5 gap-0.5`, les segments `h-control rounded-sm px-3 text-xs`, le choisi `bg-accent text-accent-content`, les autres `text-muted hover:text-text`) ; ses jetons, `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` (rayons 4 et 6).

*Les sources du parcours au clavier, lues le 2026-12-14 (DEC-313) :*
- WAI-ARIA Authoring Practices Guide, *Tabs Pattern* (https://www.w3.org/WAI/ARIA/apg/patterns/tabs/), « Keyboard Interaction » : dans une liste d'onglets horizontale, Flèche gauche va à l'onglet précédent, et du premier au dernier ; Flèche droite au suivant, et du dernier au premier ; Début et Fin (facultatifs) au premier et au dernier. C'est le motif que le `ViewSwitch` du web suit (`role="tablist"`).
- WAI-ARIA Authoring Practices Guide, *Radio Group Pattern* (https://www.w3.org/WAI/ARIA/apg/patterns/radio/) : les flèches passent au bouton suivant ou précédent et le cochent, du dernier au premier et retour. Un segment choisi par une flèche est donc choisi aussitôt, comme ici.
- Apple, *Human Interface Guidelines*, « Segmented controls » (https://developer.apple.com/design/human-interface-guidelines/segmented-controls) : un choix unique parmi des options proches qui touchent une vue ; pas plus de cinq à sept segments dans une interface large (les dispositions en ont cinq) ; des segments de largeur égale y sont l'usage : ici, comme au web, chacun prend la largeur de ses mots, pour que les cinq tiennent dans une barre étroite.

## Le nom de module de `t3dd_controls`

| # | Changement | Section |
|---|------------|---------|
| 1 | **`t3dd_controls::MODULE_NAME`** (public, `controls`), comme les autres crates de module : le nom sous lequel ses essais gèlent ses ensembles de réglages (`module_tests.rs`, `settings_tests.rs`) et que l'éditeur met en vigueur. La liste des modules que l'éditeur met en vigueur (`engine_settings.rs`, `APPLIED_MODULES`) prend aussi `SETTING_MODULE`, `TASK_MODULE`, `EDITOR_MODULE` et `t3dd_engine::settings::FACADE_MODULE`, rendu public pour elle (repris après le deuxième tour de la relecture) ; reste écrit `system_ui`, dont la crate de l'éditeur (`config.rs`, modifié par `lot/calibreur-apercu`) sera reprise dans un lot à part. Le répertoire généré d'`examples/p1-simulation` (`engine_modules.rs`, `@generated` par `project.module.generate`) écrit `controls` depuis le manifeste de la crate, sa déclaration : le jeu ne dépend pas de `t3dd_controls`, et le fichier ne se modifie pas à la main | §14 |
| 2 | **Ce qui change de visible** : rien. **Coût** : aucun | — |
