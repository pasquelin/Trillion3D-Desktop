# interface-de-jeu — 3.7 Les entrées, le focus, la navigation (partie 2/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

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
  si l'appui long a eu lieu ; mieux que l'app de référence, où une entrée arrivée avant la minuterie de l'image suit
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
  passage suivant les applique **avant** de router quoi que ce soit. **La règle de l'app de référence, et la borne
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
  passage plus un saut de lot w, de l'ordre de 50 µs) va à la main que l'étape décide, là où l'app de référence, qui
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
  par un passage fini avant sa borne y est livrée, comme chez l'app de référence, où la touche arrivée avant la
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
  chez l'app de référence, la grille d'un clic est celle de la dernière image peinte. Un pointeur **capturé** par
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
  (`ui.input_unclaimed`, dans `ui.stats`), jamais donnée deux fois ni à une surface fermée ; l'app de référence la
  perd sans trace. Essais `key_nobody_takes_is_counted_never_twice`, `stats_report_unclaimed_entries`.

