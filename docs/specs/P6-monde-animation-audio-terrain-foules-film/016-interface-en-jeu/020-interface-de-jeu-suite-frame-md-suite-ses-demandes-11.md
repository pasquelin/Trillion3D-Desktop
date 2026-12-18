# interface-de-jeu — 13.5 Ce que ce design demande aux autres designs … 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30) (partie 2/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

**`frame.md`**, suite (ses demandes 11 et suivantes sont plus haut), sur la voie tranchée par DEC-279 :

30. **Le lot de routage des entrées**, texte à reprendre tel quel : « **Le lot de routage.** Quand
   un module installe un routeur d'entrées (`InputRouter` de `t3dd_input`, réalisé par le module `ui`,
   `interface-de-jeu.md` §3.7), le conducteur gagne un lot de plus : un seul nœud exclusif, dont
   l'**entrée possédée** est l'état du routeur (rendu par le port de fin comme toute entrée possédée,
   §3.6), en bande `Urgent`, avec le drapeau « prévenir à la fin » (§3.5) quand un lot attend sa fin.
   **Quand il part** : (a) avant un lot de pas de la piste des entrées ou un lot d'image, **seulement si
   une entrée qui compte est arrivée** depuis le départ du passage d'avant (un compte atomique que les
   producteurs avancent, lu sans verrou ; le mouvement déjà sommé sous capture et le mouvement dans une
   zone calme ne comptent pas, `interface-de-jeu.md` §3.7) ; sinon le pas et l'image partent sans lui,
   comme sans routeur ; (b) au repos, sans pas ni image dus, à une arrivée qui compte, au plus un par
   `ui.route.rest_min_interval_us` (défaut : la période de l'écran) ; il ne demande une image que si
   l'interface reçoit ce qui change ce qu'elle montre, ou une entrée qui fait attendre ; (c)
   **aussitôt**, sans attendre d'arrivée ni l'intervalle du repos, quand l'étape d'interface publie sa
   main ou sa géométrie et que le passage d'avant a posé « reste à router » (`RouteBounds::pending` de
   `t3dd_input`) : l'étape réveille alors le conducteur (`WakeHandle`), une fois par publication ; (d)
   **le lot d'étape sans image** : quand « reste à router » est posé et que l'étage de sortie qui porte
   l'étape d'interface **ne peut** lancer aucun lot d'image (sa fenêtre réduite ou cachée, §3.7 et
   EX-7 ; non pas seulement « aucune image due », l'état ordinaire du repos), ou qu'il n'y a pas d'étage
   de sortie (un hôte sans fenêtre), le conducteur lance un lot qui ne porte que le nœud de l'étape
   d'interface, ses sous-étapes 1 à 7, sans peinture, sans préparation du rendu ni présentation, au
   plus un par `ui.route.rest_min_interval_us` (`interface-de-jeu.md` §3.7, « Quand l'étape ne tourne
   pas ») ; ce n'est pas un lot d'image : rien n'est demandé à la carte graphique ni à la sortie, et la
   promesse de minimisation (EX-7 : aucun lot d'image, aucune attente de la carte) reste vraie ; ce qu'il
   salit se peint à la première image qui part ; sans entrée qui attend, il ne part jamais. **L'état de
   l'étape d'interface est une seule entrée possédée**, que porte le lot d'image ou le lot d'étape sans
   image et que rend le port de fin : le conducteur ne lance un lot d'étape sans image, et ne pose la
   borne, qu'en la tenant, donc **jamais tant qu'un lot qui porte l'étape est en vol**, et relit
   « reste à router » quand elle lui revient ; deux étapes ne tournent jamais à la fois.
   **Il n'y en a jamais deux à la fois** (deux lots de routage) : l'état du routeur est une seule entrée
   possédée ; un lot de routage voulu pendant qu'un autre tourne part à la fin de celui-ci : **toujours,
   s'il a été voulu par une publication (c)** (le réveil est retenu, sans condition d'arrivée) ; pour
   (a) et (b), seulement si une entrée qui compte est arrivée depuis son départ ; le conducteur ne
   relance jamais sur le seul « reste à router ». **La borne de l'image** : avant de
   lancer un lot d'image ou un lot d'étape sans image, le conducteur attend qu'aucun lot de routage ne
   soit en vol et tient l'état de l'étape, pose le numéro de ce lancement (une suite à elle, qui compte
   les lancements de l'étape) dans `RouteBounds::image_started` (une écriture atomique ; il en est le
   seul écrivain), puis lance le lot, sans lancer de lot de routage entre les deux (un lot voulu entre
   les deux part après le lancement) ; tant que l'étape n'a pas publié sa main, un passage ne route
   rien ; si le lot ne part pas (sortie retirée), il ramène la borne au numéro de la dernière main
   publiée ; deux lancements de l'étape ne se recouvrant jamais, la borne suivante suit toujours la
   publication de la main précédente, même avec deux images en vol (§3.6). **Le réveil** : le réveil
   que fait déjà le producteur à une arrivée (`presentation.md` §3.9) ne se fait, avec un routeur, qu'à
   la première entrée qui compte depuis le dernier passage (seul le producteur qui fait passer le compte
   de zéro à un réveille) ou quand un anneau de producteur dépasse `input.routed_wake_fill_permille` de
   sa taille : au plus un réveil par passage. Le nœud 1 du pas (la frontière, §3.7) lit l'anneau routé
   que ce lot remplit (`presentation.md`, demande 1 de `interface-de-jeu.md`), au lieu des anneaux des
   producteurs. **Ce que cela change à « aucun étage n'attend l'autre »** (§3.6) : le pas et l'image
   n'attendent toujours ni l'un l'autre ni l'étape d'interface ; chacun attend, quand une entrée qui
   compte est arrivée, **un passage court**, et l'image attend en plus la fin d'un passage déjà en vol ;
   et le conducteur gagne une sorte de lot, le lot d'étape sans image, (d) ; ce changement d'une
   promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). **Coût** : rien quand aucune entrée qui compte n'arrive (pendant une partie à la souris
   capturée sans touche, aucun lot) ; sinon un saut de lot (le conducteur, prévenu à la fin, puis un
   worker ; le seul réveil du conducteur : 43 à 53 µs au p99 sur la machine de mesure, §3.5) et le
   passage ; aucune allocation ; le lot de routage n'attend jamais l'étape d'interface : il ne lit d'elle
   que ce qu'elle a publié. **Sans routeur installé**, ce lot n'existe pas, aucune borne n'est posée, et
   rien ne change (ni borne, ni lot de routage, ni lot d'étape sans image, y compris dès que le module
   qui l'a installé s'arrête). Essais `routing_lot_runs_only_on_counted_arrivals`,
   `routing_lot_precedes_step_and_image`, `routing_lots_never_overlap`, `image_bound_set_before_image_lot`,
   `no_routing_lot_between_bound_and_launch` (faute : lancer entre la borne et le lancement un lot voulu
   par une arrivée), `image_bound_restored_when_image_not_launched`,
   `publication_relaunches_held_pass`, `publication_during_routing_lot_relaunches_at_its_end` (faute :
   appliquer au réveil retenu la condition d'arrivée), `stage_only_lot_when_output_launches_no_image`
   (faute : attendre une image qu'une fenêtre réduite ne lance pas), `stage_only_lot_never_without_pending`
   (faute : lancer le lot d'étape sans image sur la seule fenêtre réduite, sans « reste à router »),
   `stage_only_lot_never_overlaps_image_lot` (faute : le lancer sans tenir l'état de l'étape, pendant le
   lot d'image),
   `no_router_no_routing_lot` (un lot de `frame.md` qu'il nomme, qui part **après la fusion
   d'`entrees-porte`** de `presentation.md`, dont il appelle le passage). » **La variante écrite dans le
   brouillon** (le passage en premier nœud du graphe du pas et de celui de l'image, l'état passant de
   l'un à l'autre par possession) **est retirée** : elle est pire (§11) ; le seul repli, si le saut de lot
   coûte trop (le scénario « touche de l'application » de `bench/latence` le dira), est un départ chaîné
   du lot de pas ou d'image à la fin du lot de routage, sans repasser par le conducteur, si
   l'ordonnanceur l'offre.

**`commandes.md`** (`VALIDÉ`) :

31. **Les commandes `ui.*` sont jouées par l'étape d'interface** (M4 de la lecture finale), texte à
   reprendre tel quel : « Une commande du domaine `ui` est acceptée par le registre (droits, classe,
   confirmation, relevé) puis **remise à l'étape d'interface**, par la file de son monde d'interface,
   qui la joue à sa sous-étape 1, dans l'ordre d'arrivée ; aucune ne s'applique à une frontière de piste
   ni au lot de service, sauf `ui.root.open` et `ui.root.close`, jouées au point de service hors de
   l'image (elles créent une racine, ou la marquent « à fermer »), dont l'effet sur le focus et sur
   l'état « bloquée » d'une racine est posé par l'étape suivante et publié avec elle ; une racine marquée
   n'est fermée par l'étape suivante qu'après la lecture de sa boîte, et ses tables sont rendues au point
   de service qui suit (`interface-de-jeu.md` §3.7). **Sa
   phase déclarée est `ui_stage`**, un lieu d'application qui s'ajoute à `immediate`, `frame_boundary`
   et `background` (§5) : la commande est appliquée par l'étape d'interface de la prochaine image.
   **Toute commande `ui.*` demande une image de sa racine** (de toutes les racines, pour une commande
   qui n'en nomme aucune) : au repos, l'étape ne tourne qu'à une image demandée, et sans cela la
   commande attendrait. **Son aller-retour** n'est plus celui d'une commande `frame_boundary` (au plus
   un pas de la piste plus 500 µs au p99, 8,8 ms au défaut de 120 pas par seconde) : il va jusqu'à la
   prochaine étape d'interface, au plus une période de l'écran plus le temps jusqu'à la sous-étape 1
   (environ 17 ms à 60 Hz) ; `ui.root.open` et `ui.root.close` gardent celui du point de service ; ce
   changement d'une promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). Essais `ui_command_plays_at_ui_stage_substep_1`, `ui_command_requests_an_image`,
   `ui_command_round_trip_within_one_screen_period`, `root_open_changes_hand_at_next_stage`. »

**`presentation.md`**, suite :

32. **Le protocole de C-7 avec l'interface installée** (M4 de la conformité DEC-279), texte à reprendre
   tel quel au §12, pas 2 du protocole de `bench/latence` : « Quand l'exemple installe le module `ui`
   (`interface-de-jeu.md`), la scène se joue deux fois, chacune au seuil de C-7 : **la caméra tenant
   la capture du pointeur** (sa vue `input_owner = game`, souris capturée), et **au curseur libre**, le
   pointeur sur une partie de la vue sans élément de l'interface, aucune autre entrée pendant la
   série, **l'interface de la fenêtre immobile** (aucune mise en page qui change pendant la série) ;
   publiés à côté, sans seuil : le curseur libre avec une touche tenue (la relecture d'avant l'envoi
   désarmée jusqu'au passage suivant), le curseur libre avec une interface qui bouge à chaque image (une
   barre animée : la relecture désarmée à chaque image) et la caméra capturée derrière un raccourci qui
   peut retirer la capture et finalement la garde (arrêtée jusqu'à la publication de l'étape, puis
   rattrapée), avec les comptes `route.free_rereads`, `route.free_rereads_disarmed` et
   `route.capture_suspended_then_kept`. Sans le module `ui`, le protocole est
   inchangé. La série A injecte par `input.event.simulate`, qui suit le chemin de la souris réelle sous
   capture comme au curseur libre (`interface-de-jeu.md` §3.7). » Ce n'est pas un retrait : le
   protocole gagne deux cas, et le seuil de C-7 vaut pour la caméra capturée et pour le curseur libre ;
   `presentation.md` 14.18 le dit.

