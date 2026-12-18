# interface-de-jeu — 3.7 Les entrées, le focus, la navigation (partie 3/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

**La capture du pointeur par l'application, et la caméra lue au plus tard** (C-7 de `presentation.md`
et sa promesse « caméra relue juste avant l'envoi de l'image », §3.11). Quand une vue de l'application
(`input_owner = game`) tient le pointeur, capturé ou verrouillé (une caméra à la souris), le passage pose
le **mot du pointeur** de la fenêtre (un `AtomicU64` par fenêtre dans `InputStateBoard` : la vue qui
tient la capture, le bit « posée », le bit « zone calme », une génération ; qui l'écrit et comment :
§3.22). Tant qu'il est posé, chaque producteur du mouvement relatif et de la molette, et l'injection,
avance lui-même, à l'arrivée, les **sommes capturées** de l'application (addition atomique), sans
question de cible, et marque l'enregistrement « déjà sommé ». **Un enregistrement marqué va toujours à
l'application, quelle que soit la main** : il est déjà dans ses sommes ; le passage ne l'ajoute pas une
seconde fois et ne le donne jamais à l'interface (M5 ; essai `marked_motion_never_reaches_ui`, faute :
le router d'après la main du moment, qui le donnerait deux fois). Un clic, une touche, un bouton
passent toujours par le passage, dans l'ordre. **La capture n'est donnée que par l'interface** : le
passage la pose (le clic qui la donne dans une vue qui la demande ; une demande de main « capture
donnée » que l'étape publie pour une commande l'application qui prend la souris), par un échange
comparé contre la génération qu'il a lue à sa borne : si un autre écrivain l'a baissée depuis, la pose
échoue, et la capture ne revient que par une décision publiée (essai
`capture_lowered_by_producer_never_reposed_blindly`). **Elle se retire à l'instant où ce qui la retire
arrive, comme chez l'app de référence**, où la réponse d'un élément (libérer la capture) est appliquée avant
l'évènement suivant (spec §17.1) (M3) :

- **(i) par une entrée de l'interface** (un raccourci de l'éditeur pendant une partie lancée : arrêter
  la partie, rendre la souris, ouvrir une fenêtre par-dessus) : l'interface publie avec sa main la
  **table des accords qui suspendent la capture** (`CaptureBreakChords`, sous le numéro de la main),
  qui **ne peut jamais être pleine** (t6 de la troisième lecture) : un champ de bits par combinaison
  des quatre modificateurs logiques (Ctrl ou ⌘, Maj, Alt, la touche du système : 16 combinaisons) et
  par code (`BUTTON_CODES`, 512), pour le clavier et pour les boutons de manette, soit 2 × 16 × 512 bits
  (2 Kio par racine), réservé à l'ouverture de la racine ; chaque accord d'une touche et de modificateurs y a son bit, le
  producteur en lit un seul mot, et l'étape ne réécrit que les mots qui changent. Cela suppose que le
  producteur des touches connaisse les modificateurs tenus à l'arrivée d'une touche `[à vérifier au lot
  entrees-L4]`. **Le repli** (q5 de la quatrième lecture) : un accord qui n'a pas de bit (deux boutons de
  manette tenus ensemble) suspend la capture du côté sûr sur chacun de ses deux boutons, l'autre tenu ou non ;
  si les modificateurs ne sont pas connus, une touche suspend pour toutes ses combinaisons (W seul
  suspend, à chaque appui, quand Ctrl+W rend la souris). La caméra peut alors s'arrêter pour rien, au
  pire environ une image et demie, puis rattrape ; c'est le seul cas où un accord hors de la table arrête
  la caméra, compté
  (`route.capture_break_fallback`, `ui.stats`). Essai `pad_chord_suspends_on_the_safe_side` (un
  raccourci à deux boutons de manette qui rend la souris : le mouvement écrit après le second bouton
  n'entre pas dans les sommes capturées ; faute : ignorer l'accord qui n'a pas de bit). **N'y entrent que les raccourcis dont la commande peut retirer la capture** (S4) :
  ceux qui sont actifs pendant la capture (`global`, ou d'une portée qui prend des touches pendant la
  capture), font attendre le passage, et ne portent pas la marque **`keeps_capture`**. Cette marque,
  posée sur la liaison comme `hand_neutral` (« Les raccourcis », plus bas), dit que la commande peut
  changer la main, mais jamais celle de la vue qui tient la capture : elle n'ouvre rien qui prenne le
  focus, ne déplace pas le focus hors de la vue, ne bloque pas sa racine, ne rend pas le pointeur
  (montrer ou cacher un panneau sans y mettre le focus, lancer un enregistrement). Un raccourci marqué
  fait attendre le passage comme tout raccourci non neutre, **mais la caméra continue**, comme chez
  l'app de référence, où un raccourci est traité dans l'ordre des messages sans toucher la capture ; l'étape le
  traite à sa place. La marque est **contrôlée à l'enregistrement** (chargement de la table,
  `ui.shortcut.set`) : refusée avec `hand_neutral` (sans objet : un raccourci neutre ne fait jamais
  attendre), et refusée sur une commande de la **liste des commandes qui touchent la capture**, que le
  module `ui` tient : ses propres commandes qui ouvrent, ferment, déplacent le focus ou donnent et
  retirent le pointeur, et celles qu'un autre module y inscrit avec ses raccourcis par défaut (l'arrêt
  d'une partie lancée, par `editeur.md`) ; refus nommé (`ui.shortcut_capture_mark_refused`). À l'usage,
  une liaison marquée dont la commande retire pourtant la capture est une faute de déclaration, comptée
  et nommée au journal (`route.declared_keeps_capture_released`) : l'étape baisse alors le mot à sa
  décision, (ii), et le mouvement d'entre-temps a tourné la caméra. Le producteur des touches (et celui
  des boutons de manette, et l'injection) lit la table à l'arrivée d'une touche quand le mot est posé ;
  si l'accord y est, **il écrit d'abord l'enregistrement de la touche, puis baisse lui-même le mot**
  (une seule opération atomique entière : un échange comparé qui efface le bit « posée » et avance la
  génération). Il ne décide rien d'autre : la touche va au passage comme toute touche. Le mouvement et la
  molette qui la suivent sur le même fil ne sont plus sommés pour la vue : ils attendent le passage, qui
  les route dans l'ordre, après la touche, à la main que l'étape décide. **Si l'étape garde la capture**
  (un raccourci non marqué dont la commande, cette fois, ne la retire pas : une commande qui n'ouvre sa
  fenêtre que sous condition, une liaison de la personne qu'elle n'a pas marquée), sa publication la
  repose, et ce mouvement, routé alors à l'application, rattrape la caméra : rien n'est perdu, mais la
  caméra est arrêtée entre-temps, de s + w à T + s + w (prix, plus bas) : **là, nous faisons moins bien
  que l'app de référence**, dont la caméra ne s'arrête pas ; la marque réduit ce cas aux raccourcis qui auraient pu
  retirer la capture. La table tenant chaque accord d'une touche et de modificateurs, aucune caméra ne s'arrête pour un accord
  qui n'y est pas, hors du repli dit plus haut (le brouillon d'avant, à liste bornée, suspendait du côté sûr quand elle débordait :
  ce cas n'existe plus). Essais `break_chord_stops_camera_at_once` (pendant une partie
  lancée, la souris tourne la caméra à 8 000 Hz ; le raccourci qui arrête la partie : aucun mouvement de
  même fil écrit après lui n'entre dans les sommes capturées ; faute : baisser le mot au passage qui route
  la touche, comme le faisait le brouillon), `keeps_capture_shortcut_never_stops_camera` (un raccourci
  marqué qui montre un panneau : aucune baisse du mot ; faute : le mettre dans la table),
  `keeps_capture_refused_on_capture_command` (faute : accepter `keeps_capture` sur une commande de la
  liste qui touche la capture), `break_table_holds_every_chord` (Ctrl+P suspend, P seul et Maj+P ne
  suspendent pas, et deux cents accords qui suspendent sont tous tenus ; faute : ranger l'accord sous sa touche
  seule).
- **(ii) par l'étape** (une commande l'application qui rend la souris, une minuterie, une couche
  modale ou une fenêtre qui s'ouvre par-dessus) : l'étape baisse le mot **à l'instant où elle le
  décide**, par la même opération, puis le publie en demande de main. Le mouvement sommé avant cet
  instant est celui que l'app de référence donne encore au jeu : chez lui, une demande du jeu est appliquée après la
  simulation, et les entrées de la même image suivent l'ancien mode (GUI-F18) ; une minuterie de
  l'interface part dans le travail de l'image, après les messages de son début. Ici aussi, ni plus tôt
  ni plus tard. Essai `stage_lowers_capture_at_decision`.
- **(iii) la molette** suit la même règle que le mouvement : sommée sous le mot posé, plus après sa
  baisse. Essai `captured_wheel_follows_capture_word`.
- **La perte d'activation** de la fenêtre : le passage la connaît (un enregistrement du fil principal)
  et baisse le mot en la routant ; le système ne livre plus de mouvement à une fenêtre inactive.

**Ce qui reste de la capture, à sa vraie taille** (S3 de la seconde lecture DEC-279). Pour le clavier et
la souris réels, **rien**, sous une règle : sur chaque plateforme de bureau, les touches, les boutons,
le mouvement relatif et la molette d'une souris et d'un clavier viennent du même fil (`t3dd-input-raw`
sous Windows au chemin natif ; le fil principal, par GameController et winit, sous macOS ; winit sous
Linux : `presentation.md` §3.9, « Un genre d'entrée, un seul producteur ») ; le mouvement qui suit la
touche sur ce fil est traité après qu'elle a baissé le mot : l'ordre du système est tenu, comme chez
L'app de référence sous Windows, qui lit une seule file du système. **La règle, demandée au lot `entrees-L4` de
`presentation.md` et acceptée par lui** (n2, t4 ; `presentation.md` 14.16, « La file commune du
clavier et de la souris ») : sous macOS, les gestionnaires du clavier et de la souris de GameController
sont posés sur la même file, celle du fil principal `[à vérifier à ce lot ; sinon le reste ci-dessous
vaut aussi pour le clavier réel, à sa taille, compté de même]`. Reste **un cas**, qui ne touche aucun
appui (EX-14 tient) ; c'est le reste (1) de la liste unique de la fin du §3.7 (« Ce qui reste, et rien
d'autre », t11) :

1. **Un accord venu d'un autre fil que la souris** : un bouton de manette, ou une injection
   (`input.event.simulate`, `ui.input.simulate`), qui suspend la capture pendant que la souris réelle
   bouge sur son fil. Le mouvement écrit sur le fil de la souris entre l'appui et l'instant où le fil de
   l'accord l'écrit, puis baisse le mot, est encore sommé pour la vue : **la caméra tourne encore pendant
   le délai de lecture du fil de l'accord**. Sa taille : pour une manette lue à son arrivée (GameInput
   sous Windows, GameController sous Apple), le délai de réveil de son fil, non mesuré ; **en repli sous
   Windows** (GameInput absent), l'intervalle entre deux lectures : jusqu'à 8 ms par gilrs, qui interroge
   toutes les 8 ms, et jusqu'à un pas (8,3 ms à 120 pas par seconde) par XInput, lu juste avant chaque
   frontière de pas et chaque départ d'image (`presentation.md` §3.9, ligne « Manettes par gilrs » et
   schéma des fils), soit **environ 8 ms, et jusqu'à une image (environ 17 ms à 60 images par seconde)
   quand la simulation est en pause**, XInput n'étant plus lu qu'au départ de chaque image (T5 de la
   troisième lecture) ; sous Linux, le délai de gilrs `[à vérifier au lot entrees-L3]` ; **pour un
   programme** (l'injection), le temps de son appel, de l'acceptation à l'écriture de l'accord, non
   mesuré, **plus l'heure passée qu'il donne lui-même** par `at_ns` (un rejeu), au plus
   `input.inject.time_window_ms` (10 s par défaut). Le passage, qui voit dans l'ordre de la fusion un
   mouvement marqué après un accord qui suspend, le compte (`route.capture_after_break`, `ui.stats` ;
   essai `capture_after_break_counted`) ; le délai de lecture d'une manette sans heure à elle (gilrs,
   XInput, datés à leur lecture) ne se voit pas dans cet ordre et n'est pas compté, il est dit ici.
   **Face à l'app de référence : pas moins bien pour la manette** : il lit les manettes à part de la file des
   messages, une fois par image, avant la simulation (spec `presentation-et-latence.md` §4.1, étape 3),
   et sa caméra tourne donc encore jusqu'à une image après l'appui (simulation en pause, par XInput :
   comme lui, pas mieux) ; **pour l'injection, il n'a rien
   d'équivalent** (aucune injection par le chemin des appareils) : il n'y a rien à comparer.
**Ce qui n'est pas un reste, mais un coût moins bon que l'app de référence** (rien n'y est mal dirigé ni perdu) :
derrière **un raccourci non marqué `keeps_capture` dont la commande ne retire finalement pas la
capture** (ci-dessus, (i)), la caméra s'arrête de s + w à T + s + w, puis rattrape tout ; compté avec la
durée de l'arrêt (`route.capture_suspended_then_kept`, `ui.stats`).

**La « seconde chose à trancher » du brouillon disparaît** : le cas qu'elle nommait (le raccourci de
l'éditeur pendant une partie lancée, la caméra qui tourne encore jusqu'à un pas) est fermé par (i), et
C-7 n'y perd rien, puisque le mouvement capturé reste sommé à l'arrivée jusqu'à la touche.

**Que devient C-7.** **La caméra capturée** garde son âge et la relecture d'avant l'envoi : C-7 **reste
tenue par construction, à vérifier par le banc** (§12), sauf derrière un raccourci non marqué
`keeps_capture` dont la commande ne retire finalement pas la capture, où la caméra s'arrête jusqu'à la
publication de l'étape puis rattrape (le coût ci-dessus, moins bien que l'app de référence ; prix ci-dessous). Et
pendant une partie à la souris capturée sans
touche, aucun lot de routage ne part (« Ce qui ne réveille rien ») : le pas et l'image n'attendent rien.

**La caméra au curseur libre garde aussi sa relecture, quand rien ne peut la mal diriger** (M4). Le
mouvement d'un curseur libre au-dessus d'une vue de l'application va à l'application par le passage
(le pointeur peut quitter la vue, passer sur un bouton du HUD) ; la position d'un pointeur est un état,
et la relecture d'avant l'envoi la reprend pourtant, sans rien router, quand elle peut prouver qu'un
passage lancé à cet instant donnerait tout ce mouvement à l'application : (1) le dernier passage a
laissé le pointeur dans la **zone libre** d'une vue `game` (un rectangle d'au plus
`ui.route.free_zone_cells` cellules autour du pointeur, sans élément qui prend le pointeur, sans
capture ni prise), publiée dans le mot de zone de la fenêtre avec sa génération ; (2) le producteur
des positions de la fenêtre teste chaque position contre la zone publiée et tient son **relevé de
zone** (la génération qu'il teste, et le nombre de positions sorties) ; (3) le passage a publié à sa
borne, sous numéro de séquence, son **relevé** : le relevé de zone qu'il a lu, le compte des arrivées
qui ne sont ni un mouvement ni une position, la main et la géométrie qu'il a lues, qu'il ne s'est pas
arrêté, et la part des sommes d'origine qu'il a consommée. La relecture lit ces relevés et ajoute aux
sommes de l'application ce que les sommes d'origine ont reçu depuis la borne du passage **seulement
si** aucune position n'est sortie de la zone depuis, aucune touche ni aucun clic n'est arrivé, la main
et la géométrie n'ont pas changé, et le producteur teste bien la zone que le passage a notée ; sinon,
elle garde les sommes du passage (le cas d'avant, sans gain). Ce qu'elle ajoute est ce qu'un passage
lancé à cet instant donnerait à l'application sur les mêmes enregistrements visibles, **à un décalage
près** (n1) : le mouvement relatif vient d'un fil (les entrées brutes sous Windows, GameController sous
Apple) et la position d'un autre (winit) ; quand le pointeur sort de la zone à cet instant, la position
qui le dit peut n'être pas encore écrite, et la relecture peut montrer pour une image un mouvement que
le passage donnera ensuite au HUD : **la caméra fausse au plus une image, de ce seul mouvement**, que
l'image suivante, faite sur les sommes du passage, reprend ; aucune entrée n'en est mal routée (la
relecture n'écrit rien). La lecture du début de l'image suit la même règle. Coût : au producteur des
positions, une lecture sous numéro et une écriture par position, seulement quand une zone est publiée ;
au passage, au plus `ui.route.free_zone_cells` lectures de cellules quand le pointeur libre est sur une
vue `game` ; à la relecture, quelques lectures. **C-7 reste donc tenue par construction aussi au curseur
libre** quand le pointeur reste sur une partie libre de la vue, qu'aucune touche ni aucun clic n'arrive
et que l'interface de la fenêtre ne bouge pas (la scène du banc de C-7, demande 32) ; une touche ou un
passage sur le HUD désarme la relecture jusqu'au passage suivant (au plus un pas), et la caméra revient
alors au cas de la lecture du début de l'image, juste après le passage. **Quand l'interface bouge à
chaque image** (S5 : une barre qui glisse, une mise en page animée), la géométrie change à chaque image,
et la relecture est désarmée à chaque image : la caméra au curseur libre revient à la lecture du début
de l'image, qui reste celle d'avant ce design et au moins aussi fraîche que l'app de référence (sa caméra est mise à
jour à la fin du travail du monde) ; ce cas est publié sans seuil par le banc (§12). Essais
`free_cursor_camera_rereads_what_a_pass_would_route` (souris libre sur la vue, aucune autre entrée : la
relecture voit le dernier mouvement ; faute : ne pas relire), `free_cursor_excursion_over_hud_never_reaches_camera`
(le pointeur passe sur un bouton du HUD et revient entre deux passages : la relecture n'ajoute rien, le
passage ne donne à l'application que le mouvement au-dessus de la vue ; faute : ajouter les sommes
d'origine sans le relevé de zone), `free_cursor_reread_disarmed_by_a_key`. Essais de la capture déjà
écrits : `captured_motion_reaches_camera_before_routing`, `captured_motion_summed_once`,
`capture_given_and_taken_only_by_interface`, `app_key_and_click_keep_system_order`. **Une souris
injectée par commande** (`input.event.simulate`, la série A du protocole de C-7) suit le même chemin
qu'une souris réelle : sous capture, l'injection avance elle-même les sommes capturées (§3.22) ; au
curseur libre, elle avance les sommes d'origine que lit le relevé : les séries A et B mesurent le même
chemin (PIL-13).

**Ce que coûte la voie choisie, et ce qui reste de retard face à la voie écartée** (DEC-279 ; mesure :
`bench/latence`, scénarios « touche de l'application » avec et sans le module `ui`, et « touche après
un clic d'interface », §12 ; rien n'est mesuré à ce jour) :

Les mots : T est la période d'une image (16,7 ms à 60 images par seconde), P celle d'un pas
(8,3 ms à 120 pas par seconde), **s** le temps que met l'étape d'une image à publier sa main, compté du
lancement de l'image (du lancement au départ de l'étape quand rien ne peut changer la main, jusqu'à la
fin de sa sous-étape 3 sinon ; borné par le budget de l'étape ; non mesuré), **g** le temps qu'elle met à
publier sa géométrie, compté de même (jusqu'à la fin de sa sous-étape 7, la mise en page comprise ;
g ≥ s ; borné par le budget de l'étape ; non mesuré), **w** un saut de lot (le
réveil du conducteur, de l'ordre de 50 µs au p99 sur la machine de mesure, mesuré pour le seul réveil :
43 à 53 µs, `frame.md` §3.5 ; puis un worker, et le passage, non mesurés).

- **par entrée** : une lecture de cellule ou de la table de la main, et la copie de l'enregistrement
  (64 octets) dans l'anneau routé ou dans la boîte d'arrivée ; aucune allocation (anneaux et tables
  réservés à l'installation du module et à l'ouverture de la racine) ; aucun verrou ; **rien ne bloque
  une image** : le passage ne lit de l'étape que ce qu'elle a publié, et ne l'attend jamais ;
- **par lot** : rien quand aucune entrée qui compte n'est arrivée (le conducteur lit un compte
  atomique) ; sinon, un saut de lot w avant le lot de pas et avant le lot d'image ; **l'image part donc
  plus tard de w** chaque fois qu'une entrée qui compte est arrivée depuis le passage d'avant, et d'un
  passage de plus si un passage de pas est déjà en vol quand elle est due ; jamais pendant une partie à
  la souris capturée sans touche, ni pour un mouvement dans une zone calme ;
- **le retard d'une entrée de l'application, face à la voie écartée** : (i) w, à chaque pas et à
  chaque image où une entrée qui compte arrive (le scénario « touche de l'application », avec et sans
  interface, en donne le chiffre) ; (ii) **derrière une entrée de l'interface qui fait attendre** :
  au mieux s + w (l'entrée arrive avant la borne d'une image, le passage qui précède cette image la
  route, l'étape la lit et publie) ; **au pire T + s + w** (elle arrive juste après la borne de lecture
  du dernier passage d'avant la borne, ou est routée après une main publiée au départ de l'étape : elle
  attend la main de cette image, puis est lue par l'étape de l'image suivante, qui publie la main qui
  en résulte), soit, si l'étape publie sa main avant la moitié de l'image (s ≤ T/2), **environ une
  image et demie au pire** (≤ 25 ms à 60 images par seconde) ; au pire, s + w de plus que l'app de référence, qui
  lit les deux au début de l'image suivante et applique la réponse du bouton avant la touche (au plus T
  chez lui) : **moins bien que lui de s + w dans ce pire cas** (au mieux, s + w ici contre une attente jusqu'au début de l'image suivante chez lui ; rien n'est mesuré) ; l'entrée de l'application, routée,
  attend ensuite le pas suivant, comme sans interface ; (iii) **arrivée autour du début d'une image**
  (après la borne de lecture du dernier passage d'avant la borne, et avant la publication de la main) :
  elle attend au plus s + w, plus la durée de ce passage, et ne perd un pas que si une frontière tombe
  dans cet intervalle (au plus P de plus) ; quand rien ne peut changer la main, la main est publiée au
  départ de l'étape et l'intervalle se réduit au début du lot d'image ; (iv) dans un
  lot de rattrapage de plusieurs pas, une entrée arrivée pendant le lot attend le lot suivant ; (v) à la
  relecture d'avant l'envoi (`presentation.md` §3.11), une touche et un bouton sont ceux du passage du
  début de l'image : la relecture ne leur apporte plus rien, soit jusqu'à la durée de la préparation de
  l'image ; le mouvement capturé garde la relecture, et le curseur libre aussi tant que le pointeur
  reste dans la zone libre de la vue, qu'aucune touche n'arrive et que l'interface ne bouge pas ; (vi) au
  repos, un passage au plus par `ui.route.rest_min_interval_us` ; (vii) **un clic qui attend la mise en
  page** (S5) : un clic, une molette, une flèche ou une navigation à la manette, dans une fenêtre dont
  l'interface bouge à cette image, routé après la publication de la main et avant celle de la géométrie,
  attend **jusqu'à g + w au lieu de s + w**, et ce qui le suit attend derrière lui, dans l'ordre ; un
  clic pour l'application ne perd un pas que si une frontière tombe dans cet intervalle (au plus P de
  plus) ; un clic pour l'interface n'y perd rien de visible (l'étape suivante le lit de toute façon) ;
  l'app de référence lit ce clic au début de l'image suivante, sur la grille peinte à cette image : la même grille
  qu'ici, où il part au plus g + w après la borne, donc plus tôt : **pas moins bien que lui** (q1 de la
  quatrième lecture ; t7 le disait à tort) ;
  **quand l'interface bouge à chaque image** (une animation de mise en page), cela vaut pour chaque clic
  arrivé entre la borne et la fin de la mise en page, soit à peu près une part g/T des clics, et la
  relecture du curseur libre est désarmée à chaque image ; un pointeur capturé par une vue de
  l'application ou pris par l'interface n'attend jamais la géométrie ; (viii) **une fenêtre réduite ou
  sans sortie** : une entrée qui fait attendre y est servie par un lot d'étape sans image, au plus un par
  `ui.route.rest_min_interval_us`. C'est l'**exception à EX-11** (« l'âge d'une entrée ne dépend
  pas de son genre ») que le mainteneur a acceptée (DEC-279), écrite à la ligne `EX-11` de
  `presentation.md` ; l'essai `input_age_same_for_every_kind` garde sa borne sans module `ui`, et
  l'essai `input_age_with_router` (lot `entrees-porte`) borne l'âge avec lui, à la formule ci-dessus.
  Elle remet, pour une touche de l'application, une part du défaut GUI-F17 de l'app de référence (une entrée lue une
  fois par image), que la spec demande d'éviter (§17.1) : derrière une entrée de l'interface qui fait
  attendre, et à la relecture d'avant l'envoi ;
- **la caméra capturée derrière un raccourci non marqué `keeps_capture` dont la commande ne retire
  finalement pas la capture** (l'éditeur pendant une partie lancée) : arrêtée de s + w à T + s + w,
  puis elle rattrape tout le mouvement d'un coup, rien n'est perdu ; **moins bien que l'app de référence**, dont la
  caméra ne s'arrête pas (S4) ; un raccourci marqué, ou neutre, ne l'arrête jamais ;
- **une commande `ui.*`** prend effet à l'étape d'interface suivante : au plus une période de l'écran
  plus le temps jusqu'à la sous-étape 1 (environ 17 ms à 60 Hz), au lieu d'un pas plus 500 µs (demande
  31 à `commandes.md`) ;
- **au repos** : aucun lot tant que la souris bouge dans une zone calme ; un lot quand elle change
  d'élément sensible, au plus un par période de l'écran ; un lot quand un anneau de producteur est à
  moitié plein d'entrées qui ne comptent pas (à 1 000 Hz et `input.ring_span_ms` à sa valeur, une
  fois toutes les quelques secondes).

