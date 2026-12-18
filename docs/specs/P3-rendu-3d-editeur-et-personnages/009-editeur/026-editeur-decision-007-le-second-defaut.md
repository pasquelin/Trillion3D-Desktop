# editeur — amendement 7
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 7 — la première image ne prépare plus le texte (2026-12-07)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `lot/E2-image-lente` (branche du même nom, partie de `develop` à `5c4dd5a6b`), le 2026-12-07, d'après l'écart ouvert (b) de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : l'image la plus lente de l'auto-essai à 31 à 39 ms pour un temps d'image moyen de 8,4 ms |
| **Nature** | validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète du lot `lot/E2-image-lente` (les dernières retouches lues par lui, DEC-243) et l'auto-essai en fenêtre (327 étapes ; pire image du fil principal 16,43 ms au lieu de 37,41 ms, moyenne 7,99 ms, 125,1 images par seconde) ; amendement de vitesse (DEC-080) : un fil de plus, à l'ouverture seulement (§5) ; aucun réglage neuf, aucune valeur neuve ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe`, aucune dépendance neuve ; deux crates touchées, `t3dd_editor` et `t3dd_controls`, ce design étant celui de l'une et de l'autre (les composants, §3.5 ; amendement 2) : une fonction publique neuve dans chacun de `Canvas` et `Ground` (point « Le second défaut ») |

**La cause, mesurée.** L'image la plus lente de l'auto-essai est **sa première image**. Le compte « worst » de l'auto-essai prend le plus long temps de travail d'une image sur le fil principal, la première comprise. Les deux premiers essais du lot (journal `--events-log`, et une mesure provisoire du temps de chaque partie de l'image, retirée depuis) donnent, sur `develop` : première image **34,5 ms** et **34,7 ms**, toutes les autres images des premiers pas sous 16 ms. Elle se décompose ainsi (machine chargée, charge de 20 à 65) :

- `Text::prepare`, appelée par `place` à la première image : **15,1 à 15,8 ms**. Le texte est fait pour la densité de la fenêtre. Pour chaque style, il met en ligne un échantillon et trace les signes de l'interface (`reset`). Cela n'arrive qu'une fois par densité, mais toujours dans une image.
- La peinture de la couche, à froid : 16 ms, contre 10 ms la seconde fois à l'identique. L'écart vient des lignes des mots, mises en forme une première fois, et des pages de la couche prises au système une à une.
- La première copie de la couche dans l'image : 4 à 7 ms, contre 1 ms ensuite, car les pages de l'image composée sont prises une à une. Viennent aussi la première vue (4 à 8 ms) et la présentation.

Ni pipeline à compiler ni atlas de la carte : l'interface est composée par le processeur, et ses glyphes vivent dans un cache du processeur. Le changement de taille, l'ouverture de la fenêtre des réglages et le réveil de l'écran ne sont pas en cause dans les mesures faites : voir « Ce qui reste ».

**L'étude (DEC-277 : le comportement de l'app de référence et l'état de l'art, avant de choisir).**

- *l'app de référence* (source lu, comportement seulement) charge ses polices à la demande. Dans l'éditeur, ce chargement est toujours synchrone : le chargement en tâche de fond n'est permis qu'hors de l'éditeur. Il est alors éteint par défaut, et un texte s'y mesure faux tant que sa police manque, puis l'interface est refaite. Les glyphes sont tracés à la demande pendant la peinture, sur le fil du jeu, dans des atlas vidés au-delà d'un nombre de pages : une saccade connue. La première image de son éditeur paie donc polices et glyphes sur son fil principal.
- *Le lancement d'une application* : Apple conseille de sortir du fil principal tout travail du lancement qui n'est pas l'affichage (« Optimizing App Launch », WWDC 2019, https://developer.apple.com/videos/play/wwdc2019/423/). Android précharge les polices et les ressources avant le départ d'une application, dans son processus père (Zygote). Chromium préchauffe les polices sous Windows sur un fil à part.
- *La mémoire touchée d'avance* : Linux prend les pages d'une projection au moment de la créer avec `MAP_POPULATE` (`mmap(2)`, https://man7.org/linux/man-pages/man2/mmap.2.html). Le même principe vaut pour un tampon écrit une fois hors du chemin chaud : la première image ne prend plus sa mémoire page à page.
- *Le travail fait avant la première image* : Flutter préparait ses shaders avant la première image (« warm-up »). Impeller les compile tous à la construction, pour qu'aucune image n'en paie (https://docs.flutter.dev/perf/impeller).

(Les adresses sont celles des pages de référence connues ; elles n'ont pas été rouvertes pendant le lot, l'implémenteur n'ayant pas d'accès au web.)

**Le choix, qui fait mieux que l'app de référence.** Ce dont la première image a besoin est fait **sur un fil à soi, pendant l'ouverture**, et prêt avant la première image (`crates/t3dd_editor/src/opening.rs`) :

1. Dès l'entrée dans l'ouverture (`App::start`), le fil `opening` lit les polices (`Text::load`). Il ne lui faut que les réglages du texte, déjà ouverts.
2. Une fois la fenêtre faite, sa densité (`scale_factor × zoom`, le calcul même de `place`) et sa taille sont envoyées au fil par un canal. Le fil prépare alors le texte à cette densité (`Text::prepare`) et fait les deux images de la fenêtre : la couche et l'image composée, chacune à la capacité du plus grand écran, mises à la taille de la fenêtre et écrites une fois.
3. Pendant ce temps, le fil principal ouvre l'appareil, la surface, le registre et la session, puis prend le tout (`join`) avant la première image. `place` trouve le texte prêt : `prepare` n'y coûte rien.
4. Si le fil ne peut pas partir, le même travail se fait sur le fil principal, comme avant. S'il s'arrête sans résultat, qu'il ait échoué ou qu'il ait fini sans rien faire, le fil principal refait tout (polices comprises) et l'écrit sur la sortie d'erreur et au journal : l'ouverture est plus lente, jamais refusée (`Told` garde pour cela les polices et les faits de la fenêtre ; `take` dit où le travail s'est fait, `MadeOn`). Une ouverture qui échoue avant la fenêtre laisse le fil finir seul : le canal fermé, il rend « rien ». Une ouverture qui échoue après la fenêtre rejoint le fil en le lâchant (`Drop` de `Told`) : aucun fil ne reste à tourner.

Les deux bénéfices sur l'app de référence : rien de tout cela ne tombe dans une image, et chaque texte se mesure juste dès la première image, sans police qui manque ni interface refaite. Aucun verrou, et rien sur le chemin d'une image : le fil ne vit que pendant l'ouverture. Le journal (`--events-log`) écrit une ligne `opening:`, qui donne l'endroit où le travail s'est fait (le fil à soi, le fil principal faute de fil, le fil principal après un fil échoué ou fini sans rien faire), le temps de lecture des polices, le temps de préparation du reste et l'attente du fil principal.

**La mesure, avant et après** (MacBook Pro M2 Max, macOS, Metal ; machine chargée par d'autres compilations, charge de 17 à 41 ; chiffres d'alerte, pas de référence ; `t3dd-editor --seconds 1 --events-log …`, lancés tour à tour, avant puis après ; « avant » est `5c4dd5a6b`, « après » la tête du lot) :

| | Avant | Après |
|---|---|---|
| Temps de travail de la première image (14 lancements chacun) | 44,5 à 52,8 ms (médiane ≈ 48,5 ms) | 25,7 à 35,2 ms (médiane ≈ 30 ms) |
| Ouverture jusqu'à la première image présentée (6 lancements chacun) | 216 à 335 ms (médiane ≈ 228 ms) | 172 à 230 ms (médiane ≈ 180 ms) |
| Attente du fil principal pour le texte | — | 0 à 6 ms (polices lues en 43 à 65 ms, le reste fait en 22 à 31 ms, pendant l'ouverture) |

L'auto-essai final (`--self-test`, tête du lot) **passe** : 327 étapes. Sa première image prend **15,6 ms**, contre 34,5 ms sur `develop` au premier essai du lot. Son « worst » en est **inexploitable** (6 626 ms) : la fenêtre était couverte presque tout du long (10 484 images composées, 486 présentées), la charge de la machine allait de 40 à 65, et des images de pur calcul y prennent des secondes, ce qui veut dire que le fil n'était pas servi. Le même effet a bloqué les deux premiers essais : au premier, une application en plein écran ; au second, la fenêtre sans images. **À remesurer** sur une machine calme, fenêtre devant.

**Ce qui reste** (constaté, non corrigé ici) :

- Le reste de la première image : la mise en forme des mots, à froid (environ 5 ms), et la première vue (bandes et profondeur prises une à une). La vue provisoire part au pas 10. Les mots suivront la couche repeinte par morceaux au pas 1.
- Une image après un agrandissement à 2880×1800 : 11 à 16 ms aux deux premiers essais, 41 à 75 ms au troisième, sous charge. La couche y est repeinte entière, ce que le pas 1 (§14.2) corrige déjà. Le remplissage des pixels neufs de la couche, écrits deux fois, est corrigé par ce lot, à la demande du conducteur : voir « Le second défaut ».

**Le second défaut : la couche agrandie, écrite deux fois** (décision du conducteur, DEC-080 : un défaut de vitesse se corrige). Quand la fenêtre grandit, `paint_layer` appelait `Canvas::resize`, qui écrit à zéro chaque pixel gagné, puis `Ground::window`, qui pose aussitôt le fond de la fenêtre sur toute la couche : en plein écran (4112×2658), environ 44 Mo écrits deux fois.

- *La correction* (`t3dd_controls`, sans `unsafe`). La réserve de pixels d'un `Canvas` ne rétrécit plus : elle garde tout ce qu'elle a écrit, et l'image en est le début, `width × height` pixels (`bytes`, `paste`, `lay_over` et `pixels_mut` n'en lisent que ce début). `Canvas::resize` garde sa promesse : les pixels gagnés sont remis à zéro. La fonction neuve `Canvas::resize_filled(width, height, color)` met la taille et pose `color` sur tous les pixels en une seule écriture, sans remise à zéro préalable. Seule la réserve jamais écrite est prise au système, comme avant. Le composant neuf `Ground::window_sized(canvas, look, (width, height))` pose le fond de la fenêtre ainsi, et `paint_layer` l'emploie à la place de `resize` suivi de `Ground::window`. Le fond est posé dans le même appel que la taille : aucun pixel de l'ancienne image ne peut rester visible, ce que le code garantit par sa forme, sans contrat à tenir.
- *Ce qui n'est pas changé, mesure à l'appui.* J'ai essayé la même chose pour l'image composée (`copy_rows_around` : remettre à zéro seulement le trou de la vue et les rangées non copiées, puis copier le reste). C'était **plus lent** : 2,25 à 2,89 ms contre 1,50 à 1,68 ms. Sur cette machine, la remise à zéro d'un bloc entier met d'abord les lignes de la mémoire en cache sans les lire ; la copie qui suit écrit alors dans le cache, alors que sans elle chaque ligne doit être lue avant d'être écrite. La copie garde donc `resize`.
- *Mesure* (essai provisoire, retiré depuis : `t3dd_controls`, en release, médiane de 41 agrandissements de 320×200 à 4112×2658, trois passages, machine chargée, charge de 30 à 70, chiffres d'alerte) : couche agrandie et fond posé, **1,08 à 1,14 ms avant, 0,73 à 0,76 ms après** (environ −0,35 ms par agrandissement plein écran, soit −33 %) ; image composée inchangée (1,41 à 1,63 ms).
- *Essais* (`canvas::tests`) : `a_larger_size_filled_shows_no_pixel_of_before` vérifie qu'une image de 8×8 remplie de rouge, réduite à 2×2 puis agrandie par `resize_filled`, ne montre que la couleur posée, sans reprendre de mémoire, et de même au-delà de la réserve déjà écrite. `a_larger_size_gains_cleared_pixels` vérifie que `resize` garde sa promesse : seuls les pixels gardés gardent leur couleur, les gagnés sont à zéro.

**Essais.** `opening::tests` :

- `the_opening_is_ready_for_the_density_and_the_size_of_the_window` : le texte est prêt à la densité donnée et les deux images sont à la taille de la fenêtre, sur le fil comme sans lui.
- `the_text_made_on_its_thread_measures_as_the_one_made_here` : mêmes hauteurs de ligne et mêmes largeurs, sur le fil ou sur le fil principal.
- `an_opening_left_before_its_window_ends_its_thread` : le canal fermé, le fil rend « rien » et finit.
- `a_thread_that_stops_without_the_opening_leaves_it_made_here` : un fil qui échoue, et un fil qui finit sans rien faire, laissent tout fait sur le fil principal, à la bonne densité et à la bonne taille, et `take` le dit.
- `an_opening_let_go_after_its_window_joins_its_thread` : une ouverture lâchée après la fenêtre attend la fin de son fil avant de rendre la main.

**Ce que l'amendement touche.** Le §5 gagne une ligne : « **Un fil prépare l'ouverture** (`opening`, `opening.rs`). Il lit les polices, prépare le texte à la densité de la fenêtre et fait la couche et l'image composée à sa taille, pendant que la fenêtre, l'appareil, la surface et la session s'ouvrent. Il est joint avant la première image et ne vit que pendant l'ouverture. Ce fil dédié, court, reste un fil : l'ordonnanceur n'existe pas encore à ce moment. » Le §3.8 se lit désormais : « le texte de la fenêtre principale est fait pour sa densité pendant l'ouverture, hors du fil principal ; une fenêtre détachée sur un écran d'une autre densité a son propre cache de texte, fait à la première image et oublié quand plus rien n'y dessine ». Le §3.5 gagne : « le fond d'une fenêtre repeinte entière se pose avec sa taille (`Ground::window_sized`, sur `Canvas::resize_filled`), chaque pixel écrit une fois ; la réserve d'un `Canvas` garde ce qu'elle a écrit quand l'image rétrécit ». Le §9 ne change pas, faute de réglage neuf. L'écart (b) de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` (l'image la plus lente de l'auto-essai) se ferme pour sa cause trouvée, la première image. Il reste ouvert pour la remesure au calme.

