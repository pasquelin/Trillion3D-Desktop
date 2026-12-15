# interface-de-jeu — 3.7 Les entrées, le focus, la navigation
Index : [interface-de-jeu.md](../interface-de-jeu.md)

### 3.7 Les entrées, le focus, la navigation

**Le routage des entrées par l'interface, dans un passage court avant chaque pas et chaque image**
(DEC-279 ; demande 1 à `presentation.md`, demande 30 à `frame.md`, §13.5). Le mainteneur a tranché le
2026-11-30, « comme Unreal », contre la recommandation de ce design : **chaque entrée (touche, bouton
de manette, clic, molette, mouvement, toucher, texte) est livrée une par une, dans l'ordre où le
système l'a donnée, à ce qui a la main à cet instant, et c'est l'interface qui le dit.** Les
producteurs (le fil principal de winit, le fil des entrées brutes, les gestionnaires de
GameController, le fil des manettes, l'injection) écrivent leurs enregistrements dans leurs anneaux
comme `presentation.md` le décrit, **sans rien décider**. Un **passage de routage** les lit tous, dans
l'ordre de la fusion de la frontière (heure, producteur, numéro d'ordre), et donne chaque
enregistrement à l'interface ou à l'application d'après **la main du moment**, qu'il tient seul et met
à jour entrée après entrée. Il tourne dans **le lot de routage** (un lot est une exécution du travail
sur les fils de calcul du moteur ; celui-ci n'a qu'une tâche), que le conducteur lance avant le lot de
pas de la piste des entrées et avant le lot d'image, seulement quand une entrée **qui compte** est
arrivée depuis le passage d'avant (« Ce qui ne réveille rien », plus bas), et aussitôt après une
publication de l'étape quand le passage d'avant s'est arrêté (« Qui relance le passage ») (demande 30 à
`frame.md`). L'application reçoit donc ses entrées au pas qui suit, comme sans interface, au prix d'un
passage ; ce qui reste de retard est dit plus bas (« Ce que coûte la voie choisie »). Le contrat est
déclaré par `t3dd_input` (le trait `InputRouter`, couche 2) et réalisé par le module `ui`, qui
l'installe (§3.21 : aucune dépendance vers le haut). **Le mot « porte » ne nomme plus rien de vivant
dans ce design** : il désignait la voie écartée, où chaque producteur décidait seul à l'écriture ; elle
laissait une entrée perdue ou donnée à l'application quand la main changeait sans qu'il le prévoie, et
elle sort de ce design (§11) ; ce qui en restait dans le texte dit désormais « le passage ». Ce que le passage garde de `presentation.md` (`VALIDÉ`) : **EX-14 est tenue
sans exception** ; EX-11 reçoit une exception, acceptée par le mainteneur (DEC-279), dite à sa vraie
taille plus bas :

| Ce que `presentation.md` garantit | Comment cela reste vrai avec le passage de routage |
|-----------------------------------|----------------------------------------|
| un anneau, un écrivain : son producteur (§3.9, `SpscRing`) | inchangé : chaque producteur écrit son anneau comme aujourd'hui ; quand un routeur est installé, le passage de routage en est le **seul lecteur**, à la place de la frontière ; il écrit deux anneaux : l'**anneau routé** de l'application (un `SpscRing` de `input.routed_ring_records`, un écrivain, le passage ; un lecteur, la frontière ; plein, il n'arrête jamais le passage : « Ce qui ne bloque jamais l'interface », plus bas) et, par le routeur de l'interface qu'il appelle sur son worker, la **boîte d'arrivée** de l'interface (un `SpscRing` de `ui.route.inbox_records` entrées, un écrivain, le routeur ; un lecteur, la sous-étape 1 de l'étape) ; l'étape n'écrit jamais dans un anneau de l'application |
| l'ordre des enregistrements, et la fusion de la frontière (heure, producteur, numéro d'ordre) | le passage fusionne par cette même règle ; l'anneau routé et la boîte d'arrivée gardent cet ordre ; la frontière lit l'anneau routé, déjà dans l'ordre ; **une touche et un clic pour l'application gardent leur ordre** (Maj puis un clic arrivent Maj puis le clic, ce que la voie écartée ne garantissait pas) |
| l'injection, à plusieurs écrivains (`BoundedQueue`) | la file d'injection est lue par le passage comme un anneau de plus ; aucune seconde file ; `input.event.simulate` et `ui.input.simulate` suivent donc le chemin d'une entrée réelle (PIL-13) |
| le texte voyage en morceaux dans la charge des enregistrements (`presentation.md` amendement 8, point 5) | un morceau de texte suit son enregistrement là où le passage l'envoie ; aucun anneau de texte de plus |
| un appui donne un front, jamais deux ; aucune touche ne reste enfoncée (EX-3, EX-14) | **un relâché suit son appui** : le passage tient lui seul, sans partage, les **boutons tenus de l'interface** et les **boutons tenus de l'application**, et envoie le relâché d'une touche, d'un bouton ou d'un doigt là où est allé son appui, jamais d'après la main du moment ; une touche appuyée pendant que l'interface la prenait reste à l'interface jusqu'à son relâché : l'application ne la voit jamais, même si un menu se ferme entre-temps (aucune touche qui « fuit » vers l'application quand on valide un dialogue par Entrée). **Une répétition du système suit aussi son appui** (m5) : une touche tenue pour l'application dont le focus passe entre-temps à un champ continue de se répéter pour l'application, jamais dans le champ, qui n'a pas vu l'appui ; la spec ne dit pas ce que fait Unreal de ce cas (§17.1 : « le jeu voit appui puis répétition »), DEC-277 ne tranche donc rien, et la règle est celle du relâché ; essai `key_repeat_follows_its_press` (faute : router la répétition d'après la main du moment) |
| `InputStateBoard` : la lecture du début de l'image et la frontière lisent sans consommer les sommes et les boutons tenus | le tableau gagne, par appareil, les **sommes et les boutons tenus de l'application**, écrits par le seul passage pour ce qu'il lui donne, et les **sommes capturées**, que les producteurs du mouvement relatif et de la molette, et l'injection, avancent eux-mêmes par addition atomique pendant que l'application tient la capture du pointeur (« La capture du pointeur par l'application », plus bas ; qui écrit quoi : §3.22) ; la lecture du début de l'image, la relecture d'avant l'envoi et la resynchronisation de la frontière après débordement lisent les deux sortes de sommes et les ajoutent : chaque mouvement est compté dans l'une **ou** l'autre, jamais les deux (l'enregistrement sommé par son producteur porte la marque « déjà sommé », va toujours à l'application, et le passage ne l'ajoute pas) ; les sommes et les boutons d'origine restent l'état vrai de l'appareil, et ne servent à l'application que dans le cas prouvé du curseur libre (plus bas). Glisser un curseur d'interface n'avance donc pas les sommes de l'application, et un appui sur un bouton du HUD n'est pas un bouton tenu pour elle |
| le rejeu exact (`input_replay_is_exact`), PIL-13 | un rejeu rejoue des **commandes** : celles que la frontière émet pour le jeu, et celles que l'interface émet par les intentions de ses éléments ; les unes et les autres sont relevées et rejouées à l'identique, quel que soit le routage d'origine, et en rejeu les appareils se taisent pour l'interface comme pour le jeu ; aucun enregistrement d'avant le passage de routage n'est relevé. **Une commande rejouée part sous la session qui lance le rejeu, avec l'origine `Session`**, jamais sous l'origine relevée : une confirmation `loses_work` se redemande donc (essai `replay_runs_under_the_replaying_session`). Une suite d'entrées brutes injectée par `ui.input.simulate` passe par le passage de routage : elle est routée de même tant que l'interface affichée est la même, et son option `settle` attend la publication de l'étape avant chaque événement (essai `simulated_input_routes_like_real`) |
| sans module `ui`, rien ne change | sans `ui`, aucun routeur n'est installé : pas de lot de routage, la frontière lit les anneaux des producteurs comme aujourd'hui, aucun anneau de plus, et les sommes et boutons de l'application sont ceux de l'appareil (un test de pointeur nul par lot, pas par enregistrement) |

**Ce que lit le passage : l'instantané de choix et la table de la main**, que l'étape publie (leur
forme et leur partage sans verrou ni `unsafe` : §3.22), et **la main du moment**, qu'il tient seul.
Pour chaque fenêtre :

| Ce que le passage lit | Ce qu'il en fait |
|-----------------------|------------------|
| la cellule de la **grille de choix** sous le point (cellules de `ui.hit.cell_px`, chacune la courte liste des éléments qui prennent le pointeur : rectangle, drapeaux, numéro, le plus haut dessiné d'abord) | le premier rectangle qui contient le point est l'**élément sous le pointeur** ; un appui, un relâché, une molette, un toucher sur un élément qui prend le pointeur → interface ; aucun élément, ou une vue dont le propriétaire est l'application (ci-dessous) → application ; une cellule pleine (§3.22) → le passage **attend** (plus bas) : il s'arrête avant cet enregistrement (`HoldBefore`), le laisse dans son anneau et pose dans la boîte d'arrivée une **question de choix** (la fenêtre, le point, le numéro de l'arrêt), qui demande une image ; l'étape y répond à sa sous-étape 1 en cherchant l'élément exact en ce point dans son arbre, et publie la réponse avec la main, en demande de main « choix exact » (§3.22 : une place de la file lui est toujours gardée) ; le passage que cette publication relance route l'enregistrement sur la réponse ; rien après lui n'est routé avant ; une seule question est en vol, puisque le passage est arrêté (compté, `ui.hit_cell_full`) |
| l'élément sous le pointeur au dernier mouvement (gardé par le passage) | un mouvement qui reste sur le même élément → rien pour l'interface, **sauf** si cet élément demande les mouvements (`moves = over`, ci-dessous) ; un mouvement qui change d'élément → interface **seulement si l'un des deux est sensible au pointeur** (un style de survol, une bulle, une forme de curseur à lui, ou la demande des mouvements), et alors une demande d'image ; sinon rien, et aucune image (une rangée de liste n'a pas de survol) |
| la **prise du pointeur** (capture d'un glisser de curseur ou de nombre, session de glisser dans un jeu, couche modale d'un jeu ; dans l'éditeur, une fenêtre bloquée par une modale l'est par le système, §3.15.5) | tout le pointeur → interface, mouvements relatifs compris ; les sommes de l'application n'avancent pas |
| la **capture du pointeur par une vue de l'application** (`input_owner = game`, souris capturée ou verrouillée : une caméra à la souris) | tout le pointeur → application ; le mouvement est déjà dans ses sommes capturées (« La capture du pointeur par l'application », plus bas) |
| la **main du clavier** de chaque joueur : l'élément focalisé, et, dans la table de la main, les touches que prend sa portée (toutes, pour un champ de texte ou une couche modale ; ses raccourcis et ses touches de navigation, pour une autre portée), plus les raccourcis marqués `global` | une touche prise → interface ; une touche que la portée ne prend pas → application ; le texte suit la même règle ; **ce qu'une portée déclare prendre, elle le prend** : une touche déclarée et que le composant n'emploie pas est abandonnée et comptée (`ui.input_unclaimed`), jamais rendue plus tard |
| la portée de manette d'un joueur (un menu de jeu ouvert) | ses boutons de navigation → interface ; les autres → application |
| la position du pointeur de la fenêtre, **dans l'ordre de la fusion** | la position d'un appui est la dernière position que le passage a lue avant lui dans l'ordre des heures, même quand le bouton vient d'un autre producteur que le mouvement (sous Windows et Apple, les boutons viennent des entrées brutes ou de GameController et la position de winit, `presentation.md` §3.9) : la position de l'instant de l'appui, sans mot partagé entre fils |

Le pointeur immobile ne produit rien ; un pointeur qui traverse une zone sans effet coûte **une
lecture de cellule par enregistrement**, dans le passage, sans écriture ni image (EX-11, contre
`GUI-F6` et CL-14) ; au repos, sans pas ni image dus, les arrivées qui comptent se regroupent en un
passage au plus par `ui.route.rest_min_interval_us` (défaut : la période de l'écran de la fenêtre), qui
ne demande une image que si l'interface reçoit quelque chose qui change ce qu'elle montre.

**Ce qui ne réveille rien : les entrées qui ne comptent pas** (D16). Certaines entrées ne peuvent rien
changer tant qu'une autre n'arrive pas ; elles sont écrites dans leur anneau comme toutes, mais ne
comptent pas comme arrivées : elles ne réveillent pas le conducteur et ne font partir aucun lot de
routage ; le passage suivant, lancé pour une autre raison, les route dans l'ordre. Ce sont : (1) le
mouvement relatif et la molette **déjà sommés** sous la capture d'une vue de l'application (ils vont à
l'application quoi qu'il arrive, ci-dessous) ; (2) le mouvement et la position **dans la zone calme**
de la fenêtre : un rectangle de cellules autour du pointeur où un mouvement ne change rien, ni pour
l'interface (un seul élément, ou aucun, sans survol, sans bulle, sans forme de curseur à lui, sans
`moves = over`, sans prise) ni pour l'application (aucune vue `game` dessous), que le passage calcule à
la fin de son tour (au plus `ui.route.free_zone_cells` cellules) et publie dans le **mot de zone** de la
fenêtre (§3.22). Le producteur des positions de la fenêtre teste chaque position contre ce rectangle
(un test géométrique, rien d'autre) ; une position qui en sort compte, et réveille. Un anneau de
producteur qui dépasse `input.routed_wake_fill_permille` de sa taille compte aussi, pour qu'aucune
entrée qui attend ne le fasse déborder. Ainsi, **au repos, une souris qui bouge sur une liste sans
survol, ou à l'intérieur d'un même bouton, ne fait partir aucun lot** ; un lot part quand elle change
d'élément sensible. Et **pendant une partie à la souris capturée, sans touche, aucun lot de routage ne
part** : le pas et l'image n'attendent aucun passage. Ce que ce report demande : que la frontière tire
le déplacement d'un pas des sommes, non des enregistrements (`presentation.md` §3.10, genre `motion`,
« un déplacement relatif sommé sur le pas ») `[à vérifier au lot entrees-porte ; sinon le mouvement
déjà sommé compte comme une arrivée, et seul le cas (2) reste]`. Essais
`calm_motion_starts_no_routing_lot` (faute : compter chaque mouvement), `calm_zone_exit_wakes_once`,
`captured_look_starts_no_routing_lot`, `uncounted_records_wake_only_when_half_full`.

La cible d'un appui est
l'élément **affiché** sous le pointeur, donc celui de la dernière image présentée, ce qui est ce que
voit la personne (INV-4 de la spec, assumé). Une entrée simulée (`input.event.simulate`,
`ui.input.simulate`) passe par le même passage (PIL-13).

**Une entrée après l'autre, la main mise à jour entre deux** (DEC-279 ; spec `interface-en-jeu.md`
§17.1, EX-17). Le passage route un enregistrement, applique son effet sur la main, puis passe au
suivant : l'entrée qui suit va à la main que la précédente a laissée, deux changements de suite compris.
**La règle qui tient tout : le passage n'avance seul que sur ce qu'il sait ne pas changer la main ;
tout le reste le fait attendre la publication de l'étape.** Au doute, il attend : une attente coûte du
temps, jamais une entrée. Trois sortes d'effets :

- **Ce que le passage connaît lui-même, appliqué tout de suite.** L'étape publie, avec l'instantané de
  choix, la **table de la main** de chaque racine (au plus `ui.focus.map_slots` éléments
  focalisables) : pour chacun, sa portée et les touches qu'elle prend, ses voisins de Tab et de
  Maj+Tab, ses voisins des quatre flèches (calculés à la mise en page par la recherche spatiale,
  « La navigation », ci-dessous), la cible d'Échap s'il ouvre une surface (la portée qui l'a ouverte),
  la marque « peut changer la main » et les entrées qui l'activent (point suivant). Chaque entrée de la grille de choix dit si un clic
  sur cet élément y prend le focus, l'élément qui le reçoit (lui-même, ou son plus proche ancêtre sous
  le pointeur qui sait le recevoir, « Le focus », ci-dessous), et s'il prend le pointeur à l'appui (un
  curseur, un nombre qu'on glisse), avec le bouton qui finit cette prise. Le passage tient seul, par
  joueur, l'élément focalisé, l'historique du focus, les prises du pointeur et les boutons tenus. Tab,
  Maj+Tab, une flèche, un clic dans un champ, un clic hors d'un champ, Échap qui ferme une surface (le
  focus rendu par l'historique), le relâché qui finit une prise du pointeur, la perte d'activation de
  l'application : le passage met la main à jour avant l'entrée suivante. Essais
  `tab_then_letter_same_image_goes_to_field`, `two_tabs_then_letter_goes_to_the_second_field`,
  `click_in_field_then_letter_same_image_goes_to_field`, `tab_out_of_field_then_letter_goes_to_game`,
  `capture_end_then_click_goes_under_pointer`, `escape_closes_then_letter_goes_to_the_returning_focus`.
- **Ce qui fait attendre : l'entrée qui active** (M1). Le passage ne sait pas ce que fera un composant ;
  il sait seulement, par sa déclaration, **quelle entrée l'active**. Chaque rôle (§3.5) déclare, et la
  table de la main et la grille de choix publient par élément : **peut changer la main**
  (`changes_hand` : vrai par défaut pour tout rôle dont une intention joue une commande, ouvre, ferme,
  montre ou cache quelque chose ; faux seulement pour les rôles de la liste fermée qui ne le font
  jamais : une case, un curseur, un nombre qu'on glisse, un champ en saisie, une rangée sans intention
  d'ouverture) et **les entrées qui l'activent** (`activates_on` : l'appui, le relâché d'un bouton de
  la souris ou d'un doigt commencé sur lui, Entrée, Espace au relâché, le bouton de validation ou
  d'annulation d'une manette, le second appui d'un double clic, le clic droit qui ouvre son menu, le
  dépôt d'un glisser sur lui, l'heure d'un appui long ; un rôle qui ne dit rien est activé par l'appui
  **et** par le relâché). Le passage donne à l'interface, et **s'arrête après elle** (`HoldAfter`) :
  (a) toute entrée qui active, selon sa déclaration, un élément qui peut changer la main (un bouton à la
  souris s'active au **relâché** : c'est le relâché qui fait attendre, et l'appui passe) ; (b) un second
  appui qui **peut** faire un double clic (dans `ui.pointer.double_ms` et `ui.pointer.drag_threshold_px`
  du premier) sur un élément qui a une intention de double clic, comme la rangée du navigateur de
  contenu qui ouvre un éditeur ; le passage n'a pas à savoir si l'étape y verra un double clic, il
  suffit qu'il puisse en être un ; (c) toute touche ou combinaison liée à une commande dans la table des
  raccourcis de la portée du focus ou parmi les `global`, sauf celles que la table marque `hand_neutral`
  (une commande qui ne peut ni ouvrir, ni fermer, ni déplacer le focus : annuler, rétablir, copier ; la
  marque n'est acceptée que sur une commande de la **liste des commandes neutres** que tient le module
  `ui`, « Les raccourcis », plus bas : la personne ne peut pas la poser à tort) ;
  (d) Entrée dans un champ (sa validation peut fermer un dialogue par son bouton par défaut) et Échap
  dans un champ (qui rend d'abord la valeur d'avant, EX-29) ; (e) Échap, ou le bouton d'annulation d'une
  manette, sur une surface marquée `may_refuse_close` (une surface qui peut refuser de se fermer, m6) ;
  sur une surface qui ne refuse jamais, Échap reste appliqué tout de suite par le passage (le focus
  rendu par l'historique) ; (f) le relâché qui finit un glisser (le dépôt joue une commande), et un
  dépôt venu du système ; (g) une action d'assistance (lecteur d'écran, voix), qui active toujours ;
  (h) une demande de fermeture d'une de nos fenêtres ; (i) un appui tenu sur un élément qui déclare un
  appui long qui change la main : le passage s'arrête **avant** la première entrée dont l'heure dépasse
  celle de l'appui plus `ui.pointer.long_press_ms`, si le relâché n'est pas venu avant (l'étape décide
  si l'appui long a eu lieu ; mieux qu'Unreal, où une entrée arrivée avant la minuterie de l'image suit
  encore l'ancienne main) ; (j) une entrée vers un élément que le passage ne connaît pas (au-delà de
  `ui.focus.map_slots`) ou une cellule pleine (`HoldBefore`, plus haut). **Passent sans attendre** :
  une lettre dans un champ, Tab, une flèche, un clic qui donne le focus à un champ ou à une rangée, un
  appui sur une case ou un curseur, le mouvement, la molette, et tout ce que la portée ne prend pas.
  Ainsi une validation refusée laisse le focus au dialogue et la lettre suivante y va ; un bouton qui
  ouvre une fenêtre à son relâché donne la lettre suivante à cette fenêtre ; un raccourci qui ouvre la
  palette lui donne les lettres tapées aussitôt ; un double clic qui ouvre un éditeur lui donne la
  lettre suivante. Les entrées qui suivent restent dans les anneaux des producteurs, intactes, jusqu'à
  la publication de la main qui en résulte (ci-dessous) ; le passage relancé reprend là. **Aucune entrée
  n'est routée sur une main que l'interface n'a pas encore décidée.** **Qui déclare, et ce qui reste**
  (T3 de la troisième lecture) : les rôles sont ceux d'une liste fermée, vérifiés à l'inscription
  (`role_hand_declaration_matches_its_intents` : un rôle dont une intention joue une commande hors de
  la liste des commandes neutres et qui se dit `changes_hand = false` est refusé) ; un raccourci n'est
  neutre que si sa commande est dans la liste des commandes neutres, que seul le code d'un module
  remplit (refus nommé à l'enregistrement sinon, `ui.shortcut_neutral_mark_refused`). Une déclaration
  fausse ne peut donc venir que du **code d'un module** qui inscrit comme neutre une commande qui change
  pourtant la main : un défaut de code, que l'étape voit (la main a changé à cause d'une entrée qui n'a
  pas fait attendre) et compte (`route.declared_neutral_changed_hand`, `ui.stats`, et un message du
  journal qui nomme la commande) ; **dans ce seul cas, la touche qui suit peut aller au mauvais
  endroit**, et c'est compté. Les entrées qui ont
  attendu sont comptées avec leur attente (`route.held`, `ui.stats`). Essais
  `refused_close_then_letter_stays_in_dialog`, `button_opens_window_then_letter_goes_to_it`,
  `release_activates_then_letter_goes_to_new_window` (faute : s'arrêter sur l'appui d'un bouton qui
  s'active au relâché), `shortcut_opens_palette_then_letters_go_to_it` (faute : laisser passer un
  raccourci lié à une commande), `double_click_opens_editor_then_letter_goes_to_it`,
  `escape_on_refusing_surface_waits`, `long_press_menu_then_letter_goes_to_it`,
  `drop_then_letter_goes_to_the_opened_dialog`, `hand_neutral_shortcut_never_holds`,
  `undeclared_role_holds_on_press_and_release`, `held_entries_wait_for_the_stage_never_misrouted`,
  `focus_map_overflow_holds_never_misroutes`.
- **Ce que l'étape change d'elle-même, et la borne de l'image** (B1). Une commande `ui.*` d'une
  session, une minuterie échue, la logique d'un composant (une alimentation qui rend un élément inerte,
  une surface qui s'ouvre avec son focus de départ), le choix exact d'une cellule pleine, la réponse à
  une entrée qui a fait attendre : l'étape le publie avec la main, en **demandes de main** (une file à
  un écrivain, l'étape, et un lecteur, le passage, de `ui.route.hand_requests` places ; §3.22) ; le
  passage suivant les applique **avant** de router quoi que ce soit. **La règle d'Unreal, et la borne
  de l'image** : chez lui, les messages arrivés avant le début d'une image sont traités au début de
  cette image, un par un, avant ce que l'image fait d'elle-même (minuteries, commandes, logique), et
  ceux qui arrivent après vont à la main que cette image a laissée (spec §17.1). Ici, le début de
  l'image est la **borne de l'image** : le conducteur ne la pose qu'une fois aucun lot de routage en
  vol, et n'en lance aucun entre la pose et le lancement de l'étape ; il pose alors le numéro n de ce
  lancement dans le mot `image_started` (`RouteBounds`, §3.22 ; un écrivain, le conducteur ; le numéro
  compte les lancements de l'étape, une image ou une étape sans image, « Quand l'étape ne tourne pas »,
  plus bas), puis lance le lot ; l'étape n publie sa main avec `hand_published = n`. **Tant que
  `image_started > hand_published`, un passage ne route rien du tout** (S1 de la seconde lecture DEC-279) :
  il applique les demandes de main, ne lit aucun anneau de producteur, se compte vide
  (`route.bound_waits`), pose « reste à router », et la publication de la main le relance (« Qui relance
  le passage »). Ce que l'étape lit dans sa boîte à sa sous-étape 1 est donc exactement ce que les
  passages finis avant la borne y ont écrit, et rien n'y entre pendant qu'elle la lit ; tout ce qui
  n'était pas routé à la borne, arrivé avant elle (pendant le dernier passage, ou entre sa fin et la
  borne) ou après, attend la main de cette étape et va là où elle la met. **La limite entre « avant » et
  « après » le début de l'image** est donc l'instant où le dernier passage d'avant la borne a pris sa
  borne de lecture, non l'heure de la borne : une entrée arrivée dans ce court intervalle (la durée de ce
  passage plus un saut de lot w, de l'ordre de 50 µs) va à la main que l'étape décide, là où Unreal, qui
  vide sa file au début de l'image, la donnerait à la main d'avant ; elle n'est ni perdue, ni donnée à
  une main que l'interface n'a pas décidée : seule la limite tombe un peu plus tôt. **Rejoué** (60
  images et 120 pas par seconde ; t en ms depuis le départ du passage R qui précède l'image N) : t = 0, R
  prend sa borne de lecture ; t = 0,02, une lettre « a » arrive, destinée au champ X par la main de N−1 ;
  t = 0,05, R finit sans l'avoir vue ; t = 0,1, le conducteur pose `image_started = N` et lance l'image ;
  t = 0,3, l'étape N part, lit sa boîte (sans « a »), et une minuterie y ferme X et ouvre le dialogue D ;
  t = 1, un passage de pas part : `image_started = N > hand_published = N−1`, il ne route rien et pose
  « reste à router » ; t = 1,5, l'étape publie la main N (fin de sa sous-étape 3) et réveille le
  conducteur ; t ≈ 1,55, le passage relancé route « a » sur la main N, donc à D, et l'étape N+1 la lit.
  La règle d'avant (« rien d'arrivé après la borne ») laissait le passage de t = 1 router « a », arrivée
  avant la borne, vers X après la sous-étape 1 : lue par N+1, X fermé, « a » jetée. Le mot n'est écrit
  qu'au lancement d'une étape (rien au repos) ; un lot d'image dont l'étape n'a rien à faire publie
  `hand_published = n` dès son départ, d'une écriture ; pour un lot d'image qui ne part pas (sa sortie
  retirée), le conducteur ramène la borne à la dernière main publiée (aucune étape n'a rien changé, et
  chaque mot garde un seul écrivain) ; **le conducteur ne pose la borne qu'en tenant l'état de
  l'étape** (une seule entrée possédée, que porte le lot d'image ou le lot d'étape sans image, « Quand
  l'étape ne tourne pas », plus bas) : deux lancements de l'étape ne se recouvrent jamais, même si un
  jour deux images étaient en vol, et la borne suivante suit toujours la publication de la main
  précédente (l'étape publie sa main avant de finir) ; s'il y avait un jour
  **plusieurs étages de sortie** portant chacun une étape d'interface (un seul aujourd'hui, `frame.md`
  §3.17 point 2), chacun aurait ses bornes, et un passage ne routerait rien tant qu'une seule d'entre
  elles est ouverte (la main du clavier passe d'une fenêtre à l'autre). Ce qu'une commande fait hors de
  l'étape (`ui.root.open` et `ui.root.close`, jouées au point de service) ne touche pas la main : le
  focus et l'état « bloquée » qu'elle change sont posés par l'étape suivante et publiés avec elle
  (demande 31 à `commandes.md`). **`ui.root.close` ne retire la racine qu'après la lecture de la
  boîte** (t5 de la troisième lecture) : au point de service, elle ne fait que la marquer « à fermer » ;
  l'étape suivante lit d'abord sa boîte (sous-étape 1 : une lettre routée vers un champ de cette racine
  par un passage fini avant sa borne y est livrée, comme chez Unreal, où la touche arrivée avant la
  fermeture est traitée avant elle), puis la ferme à sa sous-étape 3 (une fermeture en attente : la
  main est publiée là, jamais au départ), et ses tables sont rendues au point de service qui suit
  (aucune libération dans l'image) ; une lettre arrivée entre la commande et la borne de cette étape va
  donc à ce que la personne voit encore, la racine affichée (INV-4), et une lettre arrivée après la
  borne attend la main qui la ferme. Essai `letter_routed_before_root_close_reaches_its_field` (faute :
  retirer la racine au point de service, ce qui compte la lettre « non prise »). Essais `pass_during_stage_waits_for_its_publication` (une minuterie
  ouvre un dialogue à l'étape de l'image N ; une lettre arrive pendant le dernier passage d'avant la
  borne, après sa borne de lecture, une autre après le lancement de l'image N ; un lot de routage de pas
  part pendant l'étape : il ne route rien, et les deux lettres vont au dialogue, dans l'ordre ;
  **faute** qui le fait tomber : laisser ce passage router quoi que ce soit avant la publication de la
  main N, ce qui route la première lettre sur la table de N−1 et l'écrit dans la boîte après la
  sous-étape 1), `letter_before_close_is_read_before_the_close` (une lettre routée par un passage fini
  avant la borne, son champ fermé par l'étape : lue avant la fermeture ; faute : la router après la
  lecture de la boîte), `no_routing_lot_between_bound_and_launch` (faute : lancer entre la borne et le
  lancement le lot de routage voulu par une arrivée, qui route sur la main d'avant),
  `bound_published_even_without_stage_work`, `command_opens_field_then_letter_goes_to_field`,
  `timer_opens_dialog_then_letter_goes_to_dialog`, `root_open_changes_hand_at_next_stage`.
- **La main publiée au plus tôt** (C). L'étape publie en deux temps, chacun sous son numéro (§3.22) :
  **la main** (focus, portées et leurs tables de touches, prises, capture, état « bloquée », voisins de
  Tab, table des accords qui suspendent la capture, demandes de main) dès que plus rien ne peut la
  changer dans l'étape : **à son départ**, si rien de ce qui peut la changer n'est en attente (aucune
  entrée qui a fait attendre dans sa boîte, aucune question de choix, aucune commande `ui.*`, aucune
  minuterie échue d'un élément qui peut changer la main, aucune ouverture ni fermeture, aucune
  alimentation en attente sur un élément de la table de la main ; l'étape le sait à son départ : elle
  lit sa boîte, ses commandes et ses minuteries, et ses alimentations sont celles des emplacements pris
  au départ de l'image, rien n'en arrive pendant l'étape, §3.4 ; une commande `ui.*` arrivée pendant
  l'étape attend l'étape suivante), sinon **à la fin de sa sous-étape 3**
  (ouvertures et fermetures), après laquelle aucune sous-étape ne change la main (essai
  `hand_final_after_substep_3`) ; **la géométrie** (cellules de la grille de choix, voisins des
  flèches) à la fin de la sous-étape 7, ou à la main si rien n'a bougé. Une touche, un texte, un bouton
  de manette se routent dès la main ; une entrée du pointeur, une flèche ou une navigation à la
  manette dans une fenêtre dont la géométrie change à cette étape attend la géométrie (`HoldBefore`) :
  chez Unreal, la grille d'un clic est celle de la dernière image peinte. Un pointeur **capturé** par
  une vue de l'application ou **pris** par une prise de l'interface n'attend jamais la géométrie : il ne
  lit aucune cellule. Ce que l'attente de la géométrie coûte est au prix, plus bas (vii). **La boîte lue
  jusqu'à la marque du départ** (S2 de la seconde lecture DEC-279) : en partant, l'étape lit une fois la
  position d'écriture de sa boîte, la **marque** m (la dernière place écrite) ; elle décide « rien ne peut changer la main » sur ce
  qui est avant m, et sa sous-étape 1 ne lit la boîte que jusqu'à m ; ce qu'un passage y écrit après
  (il route dès la main publiée) attend l'étape suivante. La main publiée porte m, sous son numéro
  (`inbox_mark`, §3.22). **Plusieurs racines sur un même étage** (t3) : la boîte est une pour toutes ;
  la marque, le choix « au départ ou après la sous-étape 3 » et les mots `inbox_mark`,
  `hand_published` et `geometry_published` valent pour l'étape entière : chaque racine écrit sa table
  sous son propre numéro, puis **un seul nœud** pose `inbox_mark` et `hand_published` une fois par
  lancement, après la main de toutes les racines (au départ, le nœud de la sous-étape 1 ; sinon, le
  nœud qui suit les sous-étapes 3 de toutes les racines), et de même `geometry_published` après la
  géométrie de toutes ; un passage ne route donc jamais sur la table d'une racine pas encore
  publiée. Essai `hand_published_after_every_root` (faute : poser `hand_published` à la main de la
  première racine). Quand la main est publiée à la fin de la sous-étape 3, aucun passage n'a rien
  écrit depuis la borne (ci-dessus) : m est tout ce qui était routé avant elle. Rejoué : l'étape N part,
  rien n'attend, elle prend m et publie la main N ; un passage route le relâché d'un bouton qui ouvre
  une fenêtre (une entrée qui fait attendre) à la place m + 1 et s'arrête ; la sous-étape 1 de N s'arrête
  à m ; la géométrie de N relance le passage, qui lit `inbox_mark = m < m + 1` : il ne reprend pas,
  se recompte (`route.relaunch_before_answer`) et garde « reste à router » ; l'entrée a demandé une
  image : l'étape N+1 lit m + 1, ouvre la fenêtre, publie la main N+1 avec une marque qui atteint m + 1, et le
  passage relancé donne la suite à la fenêtre. Sans la marque, N lisait m + 1 après avoir publié, la main
  changeait sans publication, et la géométrie relançait le passage sur la main d'avant : la lettre
  suivante allait à l'ancien focus. Essais `hand_published_at_stage_start_when_nothing_can_change_it`,
  `stage_reads_inbox_up_to_its_start_mark` (faute : lire la boîte jusqu'au bout pendant la sous-étape 1,
  après une main publiée au départ), `click_waits_for_geometry_of_its_image`,
  `captured_or_held_pointer_never_waits_for_geometry` (faute : faire attendre la géométrie à un clic
  sous capture, qui ne lit aucune cellule).
- **Qui relance le passage** (B3). Un passage qui s'arrête (après une entrée qui fait attendre, avant
  une cellule pleine, une boîte pleine, un élément inconnu, ou vide pendant une étape) pose **« reste à
  router »** (`RouteBounds::pending`, écrit par le passage seul). **L'entrée qui fait attendre demande
  toujours une image** de sa racine, même si elle ne change rien à ce que l'interface montre (sans
  cela, au repos, l'étape ne tournerait pas) ; la question de choix en demande une ; une boîte pleine
  en a déjà demandé une. À chacune de ses publications (la main, la géométrie), l'étape lit « reste à
  router » et, s'il est posé, réveille le conducteur (`WakeHandle`, une fois par publication), qui
  lance **aussitôt** un lot de routage, sans attendre de nouvelle arrivée ni l'intervalle du repos
  (demande 30) ; **si un lot de routage est alors en vol, le réveil est retenu** et lance un lot à la
  fin de celui-ci, **sans condition d'arrivée** (T1 de la troisième lecture : le passage en vol peut
  avoir lu la main d'avant et finir sans reprendre ; aucune entrée n'arrivant, rien ne le relancerait) ;
  le conducteur **ne relance jamais sur le seul « reste à router »**, qui reste posé tant que la réponse
  attendue n'est pas publiée : il ne tourne donc jamais en rond, et chaque publication fait partir au
  plus un lot (au plus deux par étape, la main et la géométrie). Rejoué (au repos, un passage Q, une
  étape N) : Q part pendant N, ne route rien, pose « reste à router », passe sa barrière et lit
  `hand_published = N−1` ; N publie sa main, passe sa barrière, lit « reste à router », réveille le
  conducteur ; Q est encore en vol : le réveil est retenu ; Q finit ; le lot retenu part, son passage lit
  la main N et route. Si Q avait vu la publication, il aurait tout routé, et le lot retenu passe à vide
  (un passage, rien de plus). Essai `publication_during_routing_lot_relaunches_at_its_end` (faute :
  appliquer au réveil retenu la condition d'arrivée). Si aucune image ne peut partir, l'étape tourne
  dans un lot d'étape sans image (« Quand l'étape ne tourne pas », plus bas). **Aucune relance perdue entre le passage et l'étape** : le passage
  pose « reste à router », puis relit la publication qu'il attend ; l'étape publie, puis lit « reste à
  router » ; chacun avec une barrière d'ordre séquentiel (`SeqCst`) entre son écriture et sa lecture, si
  bien qu'au moins l'un voit l'autre : ou le passage voit la publication et reprend sur-le-champ (il
  efface alors « reste à router »), ou l'étape voit « reste à router » et réveille le conducteur. Sans
  cela, un passage qui lit la main d'avant, puis pose « reste à router » juste après la dernière
  publication de l'étape, attendrait au repos la prochaine arrivée. Essai
  `pending_set_after_publication_is_never_missed` (faute : poser « reste à router » sans relire la
  publication, ou sans la barrière). **Un passage arrêté ne reprend que sur la publication qui répond à son arrêt** (S2) : il
  garde dans son état, sans partage, ce qu'il attend ; après une entrée qui fait attendre ou une
  question de choix écrite à la place k de la boîte, une main publiée dont `inbox_mark` atteint k (la marque est la dernière place que la sous-étape 1 lit : l'entrée a été lue par cette étape) ;
  après une boîte pleine, une marque qui atteint la dernière entrée qu'il y a écrite ; devant une entrée
  du pointeur qui attend la géométrie, la géométrie de la main publiée ; vide pendant une étape, la main
  de cette étape (`hand_published ≥ image_started`) ; après `ui.hit.read_retries` épuisé, la
  publication suivante. Relancé avant, il ne route rien, garde « reste à router » et se recompte
  (`route.relaunch_before_answer`) : au plus deux relances par étape (la main, la géométrie). L'étape
  publie la réponse même quand l'élément de l'entrée ou sa racine n'existe plus (fermée entre-temps) :
  l'entrée est alors comptée (`ui.input_unclaimed`), et le passage reprend. Essai
  `held_pass_resumes_only_on_its_answer` (faute : reprendre sur la géométrie d'une étape qui n'a pas lu
  l'entrée). Plus aucune attente sans fin : Entrée enfoncée, Entrée relâchée, « a » enfoncé et
  relâché dans la même milliseconde, puis plus rien : le passage route l'appui d'Entrée et s'arrête ;
  l'étape le traite et publie ; la publication relance le passage, qui route le relâché (à l'interface,
  où est allé l'appui) puis « a », sur la main nouvelle. **Une minuterie de l'étape qui dépend de
  l'absence d'une entrée** (la répétition à la tenue `ui.nav.repeat_*`, l'appui long, la fin d'un
  double clic, la bulle au survol) ne part, pour une heure h, que si le passage a tout routé jusqu'à h
  (`RouteBounds::routed_until ≥ h` : l'heure de sa borne quand il a tout vidé, celle de la première
  entrée laissée quand il s'est arrêté) ou si rien qui compte n'est arrivé depuis le dernier passage ;
  sinon elle attend la publication suivante. Une touche tenue ne se répète donc jamais par-dessus son
  relâché en attente, et ne valide jamais deux fois. Essais `held_pass_resumes_without_new_arrival`
  (faute : ne relancer le passage qu'à une arrivée), `held_entry_always_requests_an_image` (au repos,
  un bouton sans changement visible), `exact_hit_question_answered_by_next_publication`,
  `nav_repeat_never_fires_past_a_pending_release` (faute : compter la tenue sur l'heure de l'étape),
  `long_press_timer_waits_for_routed_until`.
- **Quand l'étape ne tourne pas** (S6). Une entrée qui fait attendre demande une image, mais l'étage de
  sortie qui porte l'étape peut n'en lancer aucune : sa fenêtre réduite ou cachée (`frame.md` EX-7 :
  aucun lot d'image ne part tant qu'elle l'est), ou aucun étage de sortie (un hôte sans fenêtre, une
  racine `offscreen` jouée par `ui.input.simulate`). **La règle** : tant que « reste à router » est posé
  et qu'aucun lot d'image **ne peut** partir pour la racine qui doit répondre (sa fenêtre réduite ou
  cachée, ou aucun étage de sortie ; t2 : pas « aucune image due », l'état ordinaire du repos entre deux
  rafraîchissements, où l'image demandée part au rafraîchissement suivant), le conducteur lance un **lot
  d'étape sans image** (demande 30, (d)) : le nœud de l'étape seul, avec sa borne et son numéro comme
  une image, ses sous-étapes 1 à 7 (la boîte, les alimentations, les ouvertures et fermetures, la main,
  la géométrie), sans peinture, sans préparation du rendu ni présentation, au plus un par
  `ui.route.rest_min_interval_us` ; il ne touche ni à la carte graphique ni à la sortie, et n'est pas un
  lot d'image : la promesse de `frame.md` pour une fenêtre réduite (aucun lot d'image, aucune attente
  de la carte) reste vraie ; ce qu'il salit (styles, mise en page, dessin) reste sale et se peint à la
  première image qui part. **Deux étapes ne tournent jamais à la fois** (T2 de la troisième lecture) :
  l'état de l'étape (son monde d'interface, sa boîte, les mots qu'elle publie) est **une seule entrée
  possédée**, que porte le lot d'image ou le lot d'étape sans image, et que rend le port de fin (comme
  l'état du routeur, demande 30) ; le conducteur ne lance un lot d'étape sans image, et ne pose une
  borne, qu'en la tenant, donc jamais tant qu'un lot qui porte l'étape est en vol, et relit « reste à
  router » quand elle lui revient ; la boîte garde ainsi un lecteur, et `hand_published` un écrivain.
  Rejoué (une fenêtre réduite pendant que l'étape N tourne dans un lot d'image ; un passage de pas
  pendant N) : le passage ne route rien et pose « reste à router » ; l'étage ne lancera plus d'image ;
  le conducteur voit la demande sans image possible, mais l'entrée de l'étape est dans le lot de N : il
  attend ; N publie sa main, ce qui relance le passage (« Qui relance le passage ») ; le lot de N finit
  et rend l'entrée ; le conducteur relit « reste à router » : effacé si le passage a tout routé (rien ne
  part), posé s'il attend une réponse (le lot d'étape sans image part, borne N+1). Il ne part que si une
  entrée attend : une fenêtre réduite sans entrée ne coûte rien. Le passage pose « reste à router »
  **avant** de demander l'image (écriture en libération ; le conducteur, réveillé par la demande, lit en
  acquisition) : le conducteur qui voit la demande sans image possible voit aussi « reste à router », et
  ne laisse jamais l'entrée sans étape. Compté (`route.stage_only_lots`, `ui.stats`). Ainsi une manette,
  un programme ou un essai qui joue une entrée vers une fenêtre réduite ou sans sortie est servi, et les
  entrées suivantes de l'application ne restent pas derrière. **La pause** : une piste en pause ou tenue
  n'arrête pas l'étape, qui tourne dans le lot d'image ou d'étape, hors des pistes (et l'anneau routé
  plein ne l'arrête pas, ci-dessous). **L'arrêt du moteur pendant une attente** : le passage n'est plus
  relancé, et ce qui reste dans les anneaux des producteurs part avec eux, comme sans interface (il n'y
  a plus de destinataire). **L'arrêt du module `ui`, quelle qu'en soit la cause** (T4 de la troisième
  lecture : retiré du projet, éteint par une commande, son installation défaite, arrêté par l'hôte
  parce qu'un module dont il dépend s'arrête, ou arrêté sans rendre lui-même ce qu'il a posé) : **le
  routeur est retiré à ce point de service**, avec son état, sans rien attendre de `ui` ; la pose du
  routeur est liée à la vie du module qui l'a faite, et l'hôte des modules, qui ferme lui-même ce qu'un
  module arrêté laisse (contrat de `t3dd_module`, `stop`), la défait `[à vérifier au lot entrees-porte :
  la forme de cette pose dans le contrat de t3dd_module]`. **Où vont alors les entrées** : la frontière
  lit l'anneau routé jusqu'au bout, puis les anneaux des producteurs, où rien n'a été pris : tout ce qui
  attendait, et tout ce qui suit, va à l'application, dans l'ordre, comme sans interface (demande 1) ;
  ce que la boîte d'arrivée tenait encore avait été donné à l'interface et part avec elle (il n'y a plus
  de destinataire, comme à l'arrêt du moteur), **compté** (`input.router_removed_dropped`, lu par
  `input.status` ; demande 1) ; un relâché dont l'appui était allé à l'interface arrive
  à l'application sans son appui (aucune touche ne reste enfoncée). **La caméra ne saute pas** : les
  lectures passent des sommes de l'application aux sommes d'origine de l'appareil, et chaque lecture
  par différence repart de la valeur des sommes d'origine à cet instant, moins ce que les sommes de
  l'application et les sommes capturées ont reçu depuis sa dernière lecture, jamais de sa dernière valeur
  des sommes de l'application (demande 1) ; essai `router_removed_camera_does_not_jump` (faute : garder
  l'ancienne valeur, la caméra tourne d'un coup de tout le mouvement donné à l'interface) ; essai
  `router_removed_counts_what_the_box_held` (faute : retirer sans compter). Sans routeur, ni borne, ni lot de routage, ni lot d'étape sans image : un
  passage arrêté n'attend plus rien. Essais `held_entry_with_hidden_window_is_answered` (fenêtre réduite,
  une entrée injectée qui fait attendre, puis une touche de l'application : la touche arrive à
  l'application après un lot d'étape sans image ; faute : attendre une image qui ne vient pas),
  `held_entry_without_output_is_answered` (hôte sans fenêtre, `ui.input.simulate` ; faute : ne lancer
  le lot d'étape sans image que pour une fenêtre réduite), `stage_only_lot_touches_no_output` (faute :
  y préparer le rendu ou demander la sortie), `stage_only_lot_never_overlaps_image_lot` (faute : lancer
  le lot d'étape sans image dès la demande, sans tenir l'entrée de l'étape),
  `router_removed_while_held_delivers_in_order` (faute : lire les anneaux des producteurs avant le bout
  de l'anneau routé), `router_removed_when_ui_fails_while_held` (`ui` arrêté par l'hôte sans son propre
  arrêt pendant qu'un passage attend : la touche suivante arrive à l'application ; faute : ne retirer le
  routeur que dans l'arrêt de `ui` lui-même).
- **Ce qui ne bloque jamais l'interface** (B2). L'interface n'attend jamais l'application. Quand
  l'anneau routé est plein (une piste des entrées en pause ou endormie ne le vide pas, une application
  lente non plus), **le passage ne s'arrête pas** : l'enregistrement pour l'application qui ne tient
  plus est versé dans ses sommes et ses boutons tenus (ce que le passage fait déjà pour tout ce qu'il
  lui donne), marqué débordé, **compté** (`input.routed_full`, lu par `input.status`), et le passage
  continue ; la frontière suivante voit le débordement et resynchronise les fronts de l'application sur
  ses boutons tenus, par la règle que `presentation.md` §3.9 applique déjà à un anneau de producteur
  plein : aucune touche ne reste enfoncée, aucun relâché n'est perdu ; ce qui peut se perdre pour
  l'application, et se compte, est un appui plus bref que le débordement, exactement ce qu'elle
  perdrait sans interface quand son anneau déborde pendant la même pause. Les anneaux des producteurs
  sont vidés à chaque passage : ils ne débordent plus à cause de l'application. **Aucun clic de
  l'éditeur n'attend derrière l'application, ni ne se perd par elle.** Les seuls arrêts du passage sont
  ceux de l'interface, chacun levé par la prochaine publication de l'étape, qu'il demande : leur durée
  est bornée (« Ce que coûte la voie choisie »), bien en deçà de ce que tient un anneau de producteur
  (`input.ring_span_ms` à la cadence la plus haute de l'appareil, `presentation.md` §9). Essai
  `paused_app_never_blocks_ui_routing` (une partie lancée dans l'éditeur mise en pause, la souris qui
  bouge sur sa vue dix secondes à 8 000 Hz, puis un clic sur « reprendre » : le clic est routé au
  passage suivant, rien n'est perdu pour l'interface, `input.routed_full` compte, aucune touche de
  l'application ne reste enfoncée ; **faute** : arrêter le passage sur l'anneau routé plein).
- **L'étape livre dans le même ordre** : la sous-étape 1, **un seul nœud pour toutes les racines**
  (la boîte d'arrivée a un lecteur, m8), lit la boîte dans l'ordre ; chaque entrée y porte l'élément qui
  la reçoit et sa sorte (une entrée, ou une question de choix), écrites par le routeur de l'interface
  lui-même (`Routed::Ui` ne dit au passage que « pris », m7) ; l'étape ne choisit plus de cible
  elle-même, sauf la réponse à une question de choix, qu'elle publie.
- **Une touche que personne ne prend** (aucun focus, dans un hôte sans application comme l'éditeur ;
  une touche qu'une portée déclare et que son composant n'emploie pas) est abandonnée et **comptée**
  (`ui.input_unclaimed`, dans `ui.stats`), jamais donnée deux fois ni à une surface fermée ; Unreal la
  perd sans trace. Essais `key_nobody_takes_is_counted_never_twice`, `stats_report_unclaimed_entries`.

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
donnée » que l'étape publie pour une commande de l'application qui prend la souris), par un échange
comparé contre la génération qu'il a lue à sa borne : si un autre écrivain l'a baissée depuis, la pose
échoue, et la capture ne revient que par une décision publiée (essai
`capture_lowered_by_producer_never_reposed_blindly`). **Elle se retire à l'instant où ce qui la retire
arrive, comme chez Unreal**, où la réponse d'un élément (libérer la capture) est appliquée avant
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
  Unreal, où un raccourci est traité dans l'ordre des messages sans toucher la capture ; l'étape le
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
  qu'Unreal**, dont la caméra ne s'arrête pas ; la marque réduit ce cas aux raccourcis qui auraient pu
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
- **(ii) par l'étape** (une commande de l'application qui rend la souris, une minuterie, une couche
  modale ou une fenêtre qui s'ouvre par-dessus) : l'étape baisse le mot **à l'instant où elle le
  décide**, par la même opération, puis le publie en demande de main. Le mouvement sommé avant cet
  instant est celui qu'Unreal donne encore au jeu : chez lui, une demande du jeu est appliquée après la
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
Unreal sous Windows, qui lit une seule file du système. **La règle, demandée au lot `entrees-L4` de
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
   **Face à Unreal : pas moins bien pour la manette** : il lit les manettes à part de la file des
   messages, une fois par image, avant la simulation (spec `presentation-et-latence.md` §4.1, étape 3),
   et sa caméra tourne donc encore jusqu'à une image après l'appui (simulation en pause, par XInput :
   comme lui, pas mieux) ; **pour l'injection, il n'a rien
   d'équivalent** (aucune injection par le chemin des appareils) : il n'y a rien à comparer.
**Ce qui n'est pas un reste, mais un coût moins bon qu'Unreal** (rien n'y est mal dirigé ni perdu) :
derrière **un raccourci non marqué `keeps_capture` dont la commande ne retire finalement pas la
capture** (ci-dessus, (i)), la caméra s'arrête de s + w à T + s + w, puis rattrape tout ; compté avec la
durée de l'arrêt (`route.capture_suspended_then_kept`, `ui.stats`).

**La « seconde chose à trancher » du brouillon disparaît** : le cas qu'elle nommait (le raccourci de
l'éditeur pendant une partie lancée, la caméra qui tourne encore jusqu'à un pas) est fermé par (i), et
C-7 n'y perd rien, puisque le mouvement capturé reste sommé à l'arrivée jusqu'à la touche.

**Que devient C-7.** **La caméra capturée** garde son âge et la relecture d'avant l'envoi : C-7 **reste
tenue par construction, à vérifier par le banc** (§12), sauf derrière un raccourci non marqué
`keeps_capture` dont la commande ne retire finalement pas la capture, où la caméra s'arrête jusqu'à la
publication de l'étape puis rattrape (le coût ci-dessus, moins bien qu'Unreal ; prix ci-dessous). Et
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
de l'image, qui reste celle d'avant ce design et au moins aussi fraîche qu'Unreal (sa caméra est mise à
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
  image et demie au pire** (≤ 25 ms à 60 images par seconde) ; au pire, s + w de plus qu'Unreal, qui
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
  Unreal lit ce clic au début de l'image suivante, sur la grille peinte à cette image : la même grille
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
  Elle remet, pour une touche de l'application, une part du défaut GUI-F17 d'Unreal (une entrée lue une
  fois par image), que la spec demande d'éviter (§17.1) : derrière une entrée de l'interface qui fait
  attendre, et à la relecture d'avant l'envoi ;
- **la caméra capturée derrière un raccourci non marqué `keeps_capture` dont la commande ne retire
  finalement pas la capture** (l'éditeur pendant une partie lancée) : arrêtée de s + w à T + s + w,
  puis elle rattrape tout le mouvement d'un coup, rien n'est perdu ; **moins bien qu'Unreal**, dont la
  caméra ne s'arrête pas (S4) ; un raccourci marqué, ou neutre, ne l'arrête jamais ;
- **une commande `ui.*`** prend effet à l'étape d'interface suivante : au plus une période de l'écran
  plus le temps jusqu'à la sous-étape 1 (environ 17 ms à 60 Hz), au lieu d'un pas plus 500 µs (demande
  31 à `commandes.md`) ;
- **au repos** : aucun lot tant que la souris bouge dans une zone calme ; un lot quand elle change
  d'élément sensible, au plus un par période de l'écran ; un lot quand un anneau de producteur est à
  moitié plein d'entrées qui ne comptent pas (à 1 000 Hz et `input.ring_span_ms` à sa valeur, une
  fois toutes les quelques secondes).

