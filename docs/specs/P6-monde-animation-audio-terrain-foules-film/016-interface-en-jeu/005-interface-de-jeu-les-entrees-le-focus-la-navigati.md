# interface-de-jeu — 3.7 Les entrées, le focus, la navigation (partie 1/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### 3.7 Les entrées, le focus, la navigation

**Le routage des entrées par l'interface, dans un passage court avant chaque pas et chaque image**
(DEC-279 ; demande 1 à `presentation.md`, demande 30 à `frame.md`, §13.5). Le mainteneur a tranché le
2026-11-30, « comme l'app de référence », contre la recommandation de ce design : **chaque entrée (touche, bouton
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
| le texte voyage en morceaux dans la charge des enregistrements (`presentation.md` amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md), point 5) | un morceau de texte suit son enregistrement là où le passage l'envoie ; aucun anneau de texte de plus |
| un appui donne un front, jamais deux ; aucune touche ne reste enfoncée (EX-3, EX-14) | **un relâché suit son appui** : le passage tient lui seul, sans partage, les **boutons tenus de l'interface** et les **boutons tenus de l'application**, et envoie le relâché d'une touche, d'un bouton ou d'un doigt là où est allé son appui, jamais d'après la main du moment ; une touche appuyée pendant que l'interface la prenait reste à l'interface jusqu'à son relâché : l'application ne la voit jamais, même si un menu se ferme entre-temps (aucune touche qui « fuit » vers l'application quand on valide un dialogue par Entrée). **Une répétition du système suit aussi son appui** (m5) : une touche tenue pour l'application dont le focus passe entre-temps à un champ continue de se répéter pour l'application, jamais dans le champ, qui n'a pas vu l'appui ; la spec ne dit pas ce que fait l'app de référence de ce cas (§17.1 : « le jeu voit appui puis répétition »), DEC-277 ne tranche donc rien, et la règle est celle du relâché ; essai `key_repeat_follows_its_press` (faute : router la répétition d'après la main du moment) |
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

