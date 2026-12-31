# presentation — 3.9 Les entrées : appareils, enregistrements, anneaux, heure … 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14) (partie 3/3)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.10 L'échantillonnage au plus tard, et la carte d'entrées

**Deux points d'échantillonnage, deux lecteurs, aucun conflit.**

| Point | Qui le fait, sur quel fil | Ce qu'il lit | Ce qu'il en fait |
|-------|---------------------------|--------------|------------------|
| **la frontière de chaque pas** de la piste des entrées | le nœud 1 de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, sur son worker, **au tout début**, avant l'étape (a′) qui applique les actions du pas (point d'accroche demandé au §13.6) | il **consomme** les anneaux jusqu'à l'instant où il s'exécute | la carte d'entrées change chaque geste reconnu sur un élément en **commande de jeu** typée, datée de **ce** pas, estampillée (joueur de la source, source de l'appareil, numéro par source), écrite dans les actions du pas ; il publie le relevé de sa frontière (sommes, derniers numéros, heure la plus récente) |
| **le début de chaque image** | le premier nœud du lot d'image (`PresentStage`), sur un worker de frame, puis une seconde fois juste avant la soumission (§3.11) | il **lit sans consommer** les sommes, les derniers états et les boutons tenus | il bâtit `InputSinceBoundary` : les valeurs des commandes d'entrée arrivées depuis la frontière du pas que l'image montre ; la présentation tardive (`LatePresentation`, `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12) s'en sert pour la caméra et la visée |

Une entrée agit donc **une fois** sur la simulation (par la frontière, qui seule consomme) et se
**voit** dès l'image suivante (par la lecture du début de l'image), sans attendre le pas
suivant. La frontière ne lit jamais l'état « affiché » ; l'image ne change jamais la simulation,
sauf par une commande datée qu'elle envoie par le même chemin typé (la visée, `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17
point 6, que la présentation tardive du jeu émet en P7).

**Une seule piste lit les appareils.** Les anneaux n'ont qu'un consommateur : seule la piste
des entrées (`input.track`, la piste principale par défaut) appelle l'échantillonneur à sa
frontière. Une piste d'aperçu ou de l'éditeur ne reçoit pas les appareils (l'éditeur reçoit
les siens par son interface, P3b) ; changer de piste se fait par commande, appliqué à un point
de service. Plusieurs joueurs sur une même machine jouent sur la même piste, chacun par
l'attache de ses appareils à son joueur (`play.binding.set` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16, un appareil
étant une source).

**L'ordre.** La frontière fusionne les anneaux par heure, puis par producteur, puis par numéro
d'ordre : un ordre total, qui ne dépend que des enregistrements. Un appui plus court qu'un pas
donne deux fronts, appliqués dans l'ordre (EX-14) : la commande voit « appuyé » puis
« relâché » dans le même pas, jamais rien.

**La carte d'entrées** (T-JEU-11, part de P2), **conçue à partir de nos besoins**. T-NON-47 et
DEC-206 excluent de reprendre les noms **et le découpage** d'une autre couche d'entrées ;
la forme qui suit part de cinq besoins, et chaque choix dit sa raison.

*Les besoins.* (1) Une action de jeu **est une commande** déjà déclarée, typée, relevée et
rejouée (DEC-132, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) : il ne faut pas un second catalogue d'« actions » à
tenir en accord avec le premier. (2) Le joueur remappe **toute** commande en jeu, inverse chaque
manche, règle la sensibilité d'au moins ±50 %, prend une bascule ou un maintien automatique à la
place d'un appui long (XAG 107, DEC-206), **par commandes** (règle n°3). (3) Une entrée
injectée suit le même chemin qu'une entrée réelle (PIL-13). (4) Rien ne coûte quand rien
n'arrive (D16), et la durée d'un geste est exacte au rejeu. (5) Un jeu a des états d'entrée (en
visée, sous l'eau, dans un menu) sans que leur mélange devienne une affaire d'ordre à
l'exécution.

*Comment d'autres font* (consulté le 2026-11-27, §3.2) : Steam Input déclare des actions et des
ensembles d'actions dans un manifeste, avec des couches qui remplacent des liaisons (I1) ; d'autres
nomment des actions qui reçoivent des événements, avec une zone morte **par action** (I2) ;
`leafwing-input-manager` résout les conflits **à l'exécution**, la plus longue combinaison
l'emportant (I3) ; SDL nomme les boutons de face par leur **position** (I4) ; Visual Studio
Code ne garde qu'une table de raccourcis, chacun avec une **condition** sur des clés de contexte
que l'application pose, sans pile (I5). Notre règle : on ne
parcourt pas **à chaque image toutes** les liaisons et toutes les actions, et la durée d'un
déclencheur ne se mesure pas par le temps de l'image.

*La forme retenue*, quatre notions à nous :

| Notion | Ce qu'elle est | Pourquoi ce choix | Ce qu'elle apporte |
|--------|----------------|-------------------|-----------------------|
| **la commande d'entrée** (une commande `play = input` qu'un module du jeu déclare, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | la cible d'une ligne, **sans objet intermédiaire** ; son argument est l'un de quatre genres de valeur : `press` (appuyé ou relâché), `scalar` (une valeur), `planar` (deux valeurs), `motion` (un déplacement relatif sommé sur le pas) | besoin 1 : le catalogue des commandes, gelé au démarrage, **est** la liste des actions ; le menu de remappage la lit par `input.command.list` | aucun accord à tenir entre deux catalogues ; une ligne vers une commande inconnue ou d'un autre genre se refuse **au chargement** (`input.map.unknown_command`, `input.map.kind_mismatch`) ; l'estampille et le rejeu sont ceux de toute commande |
| **la ligne** (`MapRow`) | `élément + geste + situations → commande + emplacement` ; l'élément est un élément physique nommé par sa **position** (touche physique, bouton de face sud, est, ouest, nord, gâchette gauche, manche droit, axe X de la souris) ; l'emplacement dit où va la valeur (`x`, `y`, `+x`, `−x`, `+y`, `−y` : quatre touches font une valeur `planar` en quatre lignes, sans objet « composite ») | besoins 1, 4 : une table plate, rangée au chargement par élément ; deux lignes sur le même élément et le même geste sont départagées par leurs situations, **au chargement** | à l'exécution, un front coûte **une** recherche dans la table de son élément et un test de masque par ligne de cet élément, quel que soit le nombre total de lignes ; aucun travail sans événement ; une ambiguïté se refuse au chargement en nommant les deux lignes (`input.map.ambiguous_rows`) au lieu de se résoudre à l'exécution par une priorité ou une consommation |
| **le profil de source** (`SourceShape`) | pour un joueur et un élément analogique (manche, gâchette, souris, molette) : zone morte (intérieure, extérieure ; **radiale** pour un manche, sur ses deux axes ensemble), sensibilité, courbe de réponse (exposant), inversion par axe, et un lissage facultatif (fenêtre en millisecondes, éteint par défaut) ; un enregistrement de taille fixe, **pas une chaîne d'objets** | besoins 2, 4 : la zone morte et la courbe sont des propriétés du **manche physique** du joueur, pas d'une ligne (une zone morte par action, I2 : deux actions sur un même manche n'ont alors pas la même zone morte) ; l'accessibilité (inversion par manche, sensibilité d'au moins ±50 %) se règle là, une fois | appliqué **une fois** par valeur lue de l'élément, partagé par toutes les lignes qui le lisent ; une fonction pure à champs fixes, sans appel indirect, sans allocation ; le joueur la règle par `input.shape.set` |
| **la situation** | un drapeau nommé par joueur (`aiming`, `underwater`, `menu`), au plus `SITUATION_BITS` par carte, tenus dans **un mot** de bits ; une ligne porte l'ensemble des situations qui doivent être vraies pour qu'elle serve (vide : toujours) ; posé par `input.situation.set` ou par le jeu, appliqué à la frontière suivante | besoin 5 : des états qui se combinent librement (en visée **et** sous l'eau) au lieu d'un ordre de pile ; la condition sur des clés de contexte d'I5, réduite à des bits | une ligne sert par **un test de masque** (`masque_ligne & situations == masque_ligne`) ; parmi les lignes d'un même élément et d'un même geste qui servent, **la plus précise** (le plus grand masque) l'emporte, et celles dont elle contient le masque se taisent ; deux lignes qui servent ensemble sans que l'un des masques contienne l'autre sont **refusées au chargement**, sauf si la carte les déclare ensemble (`together`) |

*Les gestes*, reconnus **sur l'élément**, une fois par joueur, à partir de l'**heure des
enregistrements**, jamais de l'horloge du pas : `down` (appui), `up` (relâche), `held` (tenu au
moins tant de millisecondes), `tap` (relâché avant tant de millisecondes), `double` (deux appuis
à moins de tant de millisecondes), `toggle` (chaque appui bascule la valeur : la bascule de
XAG 107). Les durées sont des valeurs de la ligne ; une ligne qui n'en donne pas prend celles du
joueur (`input.gesture.hold_ms`, `input.gesture.tap_ms`, `input.gesture.double_gap_ms`, portée
`user`, que le joueur règle pour son accessibilité). Un geste à durée **en attente** garde son
échéance dans une table de `input.map.max_pending_gestures` cases par joueur ; la frontière ne
regarde que les cases occupées, et une échéance tombée émet au pas qui la contient : le même
résultat au rejeu, puisque la commande est relevée. Le maintien automatique (XAG 107) est un
`toggle` sur une commande `press`.

**Le coût, et la mesure qui le montrera.** Par front : la recherche dans la table de son élément
(un tableau indexé par le code de l'élément, réservé au chargement), un test de masque par ligne
de cet élément, le profil de source pour une valeur analogique ; par pas : une lecture d'index
par anneau quand rien n'est arrivé, plus les cases de gestes en attente ; pour un axe relatif, la
somme du pas, et **une** commande par commande cible et par pas, seulement si la valeur change
(D16). Le travail suit le nombre d'**événements**, pas le nombre de lignes ni de commandes : un
pas sans événement ne coûte qu'une comparaison par anneau, que la carte ait dix lignes ou mille.
B10 `bench/carte-entrees` le chiffre (pas sans événement avec 1 000 lignes ; coût par front ;
précision d'un `held` contre l'heure injectée) ; **non mesuré**.

**Le remappage par le joueur, par commandes.** La carte du projet (`input.map.file`) est la
donnée de départ. Les lignes propres à un joueur vivent dans un réglage de portée `user` qui est
une **liste bornée de textes** (`input.map.player_rows`, `SettingList<SettingText>`, un type que
`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3 admet **aujourd'hui**, sans rien lui demander ; un réglage à clé n'irait pas :
il ne tient qu'une valeur scalaire par clé, sur un ensemble connu au gel, et les situations
viennent de la carte, chargée après le gel) : chaque élément de la liste est une ligne entière,
**situations comprises dans la valeur** (« commande emplacement situations élément geste »), que
le module vérifie contre la carte. Ses profils de source sont une autre liste,
`input.map.player_shapes` (« élément champs du profil »). **L'adresse est celle du profil**
(`input.map.player_rows@user:<profil>`, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4) : une valeur par profil, lue pour
chaque profil vivant. **Le profil d'un joueur** : `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` lie un profil à un ou plusieurs
joueurs « par le module qui les crée (P2, P7) » ; en P2, **aucun module de ce design ne crée de
profil ni ne le lie** : c'est au module des joueurs de P7 (la spec des mécaniques de jeu (à écrire)), par
`setting.user.create` et son lien. **D'ici là**, une seule règle : quand l'hôte a **un seul
joueur local et un seul profil vivant**, ce profil est celui du joueur (le jeu solo remappe dès
P2) ; dans tout autre cas (deux joueurs sur un écran partagé, aucun profil, plusieurs profils sans
lien), `input.row.*` et `input.shape.set` **refusent par leur nom**
(`input.player_has_no_profile`, avec la raison et le renvoi à P7), et chaque joueur joue sur la
carte du projet : aucun joueur ne reçoit les lignes d'un autre. Les commandes : `input.row.set` remplace ou ajoute une ligne du joueur (même cible,
même emplacement, mêmes situations, nouvel élément ou nouveau geste), `input.row.remove` la
retire, `input.row.clear` rend la carte du projet, `input.shape.set` règle un profil ;
`input.element.wait` rend le prochain élément que touche le joueur (pour un menu de remappage,
borné par son délai). Chacune vérifie la ligne contre la carte (cible, genre, ambiguïté) **avant**
de l'écrire, par le registre des réglages (`setting.user.set`, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`), donc sans fichier
à part ; la carte effective du joueur se rebâtit en travail de fond et s'échange au point de
service suivant. Le format du fichier et ses erreurs (une commande inconnue, un genre qui ne
colle pas, une ambiguïté) sont vérifiés au chargement, hors de l'image ; une carte refusée laisse
l'ancienne en place. Le format complet (champs, version, conversion vers les cartes d'entrées de
Trillion3D à l'export) s'écrit dans le lot `entrees-L2` et dans `docs/help/` ; P6b et P7
l'étendent sans le changer.

**La carte en service, et sa fin.** Une carte (et la carte effective de chaque joueur) se lit
par la frontière **et** par la lecture du début de l'image (`InputGlance`, qui en tire les
valeurs des commandes d'entrée de la caméra et de la visée). Chacune prend, au début de son
travail, la carte courante et le numéro de son époque ; une carte remplacée n'est rendue qu'au
point de service où plus aucune frontière en cours **ni aucune image en vol** ne tient son époque
(la règle des époques de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.12, appliquée à une donnée du processeur). Essai
`input_map_swap_waits_for_image_glance`.

**Aucun lissage par défaut** (EX-12, LAT-R15) : `input.mouse.smoothing = off` ; un lissage choisi
est un champ du profil de source, qui dit sa fenêtre.

**Le rejeu, l'injection, les agents.** Les actions qu'écrit la frontière sont des commandes de
jeu comme les autres : relevées avec leur estampille, rejouées à l'identique (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.8.3, §3.16) ; en rejeu, l'échantillonneur se tait (`input.replay_mutes_devices`). Une entrée
**injectée** (`input.event.simulate`, une commande) est écrite dans l'anneau d'injection, avec son
drapeau, et suit **exactement** le chemin d'une entrée réelle : même frontière, même carte, mêmes
lignes, mêmes commandes, même relevé, et la case de son appareil avancée comme celle d'un
appareil réel (ci-dessus, §3.9) (PIL-13, DEC-132) ; c'est ce qui permet à une IA de jouer, et au banc de
latence de mesurer le même chemin que le joueur (§12).

**L'âge à l'usage, borné** (EX-11). Notations : T_s le pas nominal, T_i l'intervalle entre deux
images, r_s le retard de départ d'un pas sur son échéance et r_i celui du départ d'une image
(tous deux publiés : `frame.status` et `present.status`).

| Usage | Âge d'une entrée arrivée à l'instant t, à son usage | Exemple de la règle, 120 pas et 120 images par seconde, sans retard |
|-------|----------------------------------------------------|----------------------------------------------------------------------|
| simulation | au plus T_s + r_s (la frontière suivante la consomme) | au plus 8,3 ms |
| affichage de la caméra | au plus T_i + r_i au début de l'image ; ramené à l'écart entre t et la soumission pour une entrée arrivée avant elle (§3.11) | au plus 8,3 ms, puis la durée de la préparation de l'image en moins |
| manette par GameInput (Windows ; l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)), lue à l'arrivée de chaque lecture | comme une touche : celui de la simulation ou de l'affichage ci-dessus, plus le délai de réveil du fil (mesuré par B6, comme pour les entrées brutes) ; l'heure est celle du système ; au repos, le premier appui réveille le fil à son arrivée | au plus 8,3 ms |
| manette par gestionnaires (GameController) | comme une touche : celui de la simulation ou de l'affichage ci-dessus | idem |
| manette XInput (Windows, **en repli seulement**), lue juste avant chaque frontière et chaque départ (l = `input.pad.read_lead_us`) | simulation : au plus T_s + l + r_s ; affichage : au plus T_i + l + r_i ; au repos, au plus `input.pad.rest_poll_ms` pour le premier appui | au plus 8,3 ms + l (l mesuré, non mesuré ici) |
| manette lue par gilrs (Linux ; Windows en repli) | celui de la simulation ou de l'affichage, plus, sous Windows, sa période d'interrogation (8 ms, G2, GI10) | au plus 8,3 ms + 8 ms sous Windows |

L'âge est **le même chemin** pour une touche, un bouton, un mouvement ou un toucher : la même
frontière, le même relevé ; une manette par GameInput arrive comme une touche, datée par le
système ; seule une manette du repli de Windows, **sans événement** (XInput) ou **interrogée**
(gilrs), a en plus l'écart entre son arrivée et sa lecture, écrit ci-dessus, et le repli `auto`
prend le plus petit des deux. Le test `input_age_same_for_every_kind` le vérifie par injection,
**XInput compris**, avec une source de manette d'essai sans événement, et des cadences de pas et
d'image différentes (T_i ≠ T_s, dans les deux sens) : l'âge relevé tient la borne de chaque ligne ;
l'essai `gameinput_age_is_that_of_a_key` (lot `entrees-gameinput`) fait de même avec une source
GameInput d'essai (des lectures datées, deux par appui bref) ; B6 le mesure par genre et par
plateforme sur de vrais appareils. **Sous Windows, par GameInput, une
manette a l'âge d'une touche** (DEC-268, l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)). **Seul le repli** (GameInput absent de la
machine, et `input.gamepad.fallback = allow`) garde un âge plus grand (en jeu, jusqu'à 8 ms de plus
par gilrs, `input.pad.read_lead_us` de plus par XInput ; au repos, jusqu'à
`input.pad.rest_poll_ms`, 16 ms par défaut, pour le premier appui sur une manette XInput) : c'est
l'**écart déclaré du repli**, écrit au §13.1, que le jeu peut lire (`input.gamepad.status`).

### 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14)

Trois lectures, de la plus sûre à la plus tardive, et une reprojection en option.

1. **Au début de l'image** (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12, défaut d'un projet : la caméra active porte
   `LatePresented`) : la présentation tardive reçoit le dernier état publié, `InputSinceBoundary`
   et l'heure d'affichage visée, et rend la transformation affichée.
2. **Juste avant la soumission** (chemin `submit`, défaut) : un nœud exclusif du lot d'image,
   posé juste avant `SubmitTask`, relit `InputSinceBoundary`, rappelle la présentation tardive
   pour le seul **ensemble de verrou** (la caméra active par défaut, `present.late_latch.set`) et
   **réécrit** le bloc de la caméra de l'image dans l'anneau d'envoi de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (§3.8), avant
   la soumission : une écriture du processeur avant la soumission, permise sur les trois API.
   Cela demande que les passes nomment la caméra **par son adresse dans l'anneau**, jamais par
   une copie faite à l'enregistrement : une exigence pour `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` et `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`
   (§13.6). Gain : la durée de l'enregistrement et de l'encodage sort de la latence de la
   caméra. Coût par image : un appel de la présentation tardive pour l'ensemble de verrou et
   l'écriture d'un bloc de caméra (de l'ordre de la centaine d'octets ; non mesuré,
   `bench/latence` le chiffre).
3. **À l'exécution par la carte graphique** (chemin `gpu`, T-LAT-3 : « un petit tampon que la
   carte lit à l'exécution »). Le producteur de la souris écrit, à chaque mouvement, ses sommes
   et leur heure dans une **boîte aux lettres** en mémoire visible de la carte ; un petit noyau en
   tête du travail GPU de l'image la lit, applique le **modèle de visée** déclaré par le jeu
   (lacet et tangage par unité de souris, butées), et tourne le bloc de la caméra avant les
   passes qui le lisent. Trois conditions, **non vérifiées aujourd'hui** sur aucune API, et le
   chemin ne se prend qu'une fois chacune lue par son lot (`presentation-L4`) : (a) une écriture
   du processeur faite **après** la soumission est vue par le travail qui commence ensuite
   (Vulkan, Direct3D 12, Metal en mémoire partagée) ; (b) une écriture concurrente d'une lecture
   du GPU donne une valeur fausse et non un comportement indéfini de l'API (même classe que la
   ligne « une image employée sur une autre file » de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §10) ; (c) son coût (B3). Le
   noyau demande un shader (`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`). D'ici là, `present.late_latch.mode =
   auto` prend `submit`, et `present.path.list` dit pourquoi (`gpu_latch: rule_unverified`).
4. **La reprojection de rotation** (T-LAT-14, éteinte par défaut, `present.reprojection.mode =
   off`) : l'image est rendue avec une marge de bord (`present.reprojection.guard_band_permille`
   de la largeur), et la passe finale composée (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, chemin `compose`) la tourne de
   l'écart entre la rotation rendue et la dernière, lue par le fil de présentation juste avant
   `present`. **Rotation seule** : aucun décalage de position avec remplissage avant l'avis du
   conseil sur les brevets (T-NON-4). Elle s'allume seulement si B3 la valide ; elle demande le chemin `compose` et son shader.

