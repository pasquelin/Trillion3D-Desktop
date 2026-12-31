# presentation — 3.9 Les entrées : appareils, enregistrements, anneaux, heure … 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14) (partie 2/3)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

**Les manettes.** gilrs est le chemin commun de Linux (pile imposée, G1) ; ses valeurs, comme celles
de chaque chemin, sont brutes, sans zone morte (les zones mortes sont dans les profils de source de
la carte d'entrées, par joueur, §3.10). gilrs n'est **lancé que là où il sert** (§3.6) : sous
Linux ; sous Windows, **en repli seulement**, tant qu'une manette que XInput ne voit pas est
branchée (ci-dessous) ; sous macOS, seulement si `input.gamepad.path = gilrs`. Deux chemins natifs
retirent l'âge qu'ajoute un fil qui sonde à son rythme, et la perte d'un appui bref :

- **Windows : GameInput** (DEC-268, l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive) ; sources GI1 à GI9). Toutes les manettes que
  GameInput voit (Xbox, par ses pilotes ; les manettes HID qu'il sait lire par ses correspondances,
  dont celles d'autres constructeurs, GI9) passent par lui, et lui seul (un seul producteur,
  ci-dessus) :
  - **Le moteur d'exécution, choisi au démarrage.** À l'allumage d'`input` (le chemin des manettes
    n'étant pas `off` ; sans le module `window`, seulement si ce chemin est nommé, `auto` valant
    alors `off`, §3.6, §3.19),
    le fil `t3dd-input-raw` charge le moteur d'exécution de GameInput par la frontière (FW7).
    **La règle de Microsoft** (GI4) : des trois candidats, celui de Windows (`GameInput.dll`,
    dossier du système), le redistribuable installé et celui livré à côté de l'exécutable
    (`GameInputRedist.dll`), **le plus récent** (la plus haute version de fichier). **Ce que ce
    design y ajoute, par son choix et non par GI4** : (1) à version égale, celui du jeu, puis
    l'installé, puis celui de Windows, parce que la copie du jeu est celle avec laquelle le jeu a été
    essayé ; (2) **si le candidat retenu échoue** (une autre architecture, `0x800700D8`, GI4 ; un
    moteur trop ancien qui refuse l'API v4, `E_NOINTERFACE`, GI6 ; un échec de chargement), **le
    suivant dans l'ordre est essayé**, jusqu'au dernier, parce qu'une copie neuve mais cassée ne
    doit pas cacher un moteur plus ancien qui porte la v4 ; chaque refus se compte et se dit
    (`input.gamepad.status`, la liste des candidats essayés et leur raison) ;
    `input.gameinput.runtime_source` ne garde qu'un candidat, pour les essais. Chaque bibliothèque se
    charge par son **chemin complet**, dans ces seuls dossiers, jamais par la recherche ordinaire de
    Windows (contre une bibliothèque piégée). **Quand aucun candidat ne sert, le chemin passe au
    repli** si `input.gamepad.fallback = allow` (défaut), **ou bloque les manettes, dit**, avec
    `block` ; la raison est celle du dernier candidat essayé, ou « aucun moteur trouvé », publiée
    (`input.gamepad.status`, événement `input.gamepad.path_changed`). **Un candidat chargé qui
    échoue** (aucune interface rendue) **reste chargé et n'est plus jamais appelé** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive),
    point 28) : rien n'écrit que son chargement ou son initialisation manquée n'a lancé aucun fil
    (GI12), et le décharger relèverait de la même précondition non lue que PW47 ; deux bibliothèques
    de GameInput peuvent donc être chargées dans le processus, dont une seule sert : qu'elles ne se
    gênent pas est `[à vérifier]` (PW49, l'essai `gameinput_failed_candidate_tries_the_next` sur la
    CI de Windows, avec deux moteurs présents) ; un candidat qui ne se charge même pas ne laisse
    rien. **Un seul moteur qui sert par processus** : **le premier qui a servi** (qui a rendu
    l'interface v4) reste celui du processus (sa bibliothèque n'est jamais déchargée avant la fin du
    processus, §10, invariant 1) ; une réouverture (rechargement du module) le reprend par le même
    chemin, et une réouverture qui en demanderait un autre
    (`input.gameinput.runtime_source` changé en marche) garde le premier et le dit
    (`runtime_fixed_for_process`) : le changement prend effet au redémarrage.
    **Pendant tout P2, le repli est vraisemblablement le cas général sous Windows** : rien ne livre
    encore les fichiers de GameInput avec un jeu (l'export qui les pose par défaut est en P8, question 9
    tranchée par DEC-273), et le moteur
    d'origine de Windows ne porte probablement pas l'API v4 (un moteur trop ancien pour exporter la
    fonction d'initialisation ne sert que la v0, GI6 ; à relever sur une machine Windows, B6) ; seule
    une machine où le redistribuable a été installé (GI5 : une commande d'installation pour le
    développement) prend GameInput. C'est dit au §13.1.
  - **Le fil, et aucun réveil au repos.** Le fil prend un **répartiteur** de GameInput (GI8) : les
    rappels ne tombent plus sur un fil de GameInput, mais sur `t3dd-input-raw`, quand il les
    exécute. La boucle du fil (FW2) attend **ensemble** ses messages, son arrêt et la **poignée du
    répartiteur**, qui « signale quand du travail est disponible » (GI8) ; **sans délai** au repos
    quand seul GameInput sert (en jeu, sous un seuil de réveil non nul, le délai tombe aux visées,
    ci-dessous). **Une seule règle pour le travail en file** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 11) : réveillé
    par la poignée, le fil appelle **une** tranche de `Dispatch` (visée `input.gameinput.dispatch_quota_us`,
    une cible et non une borne, GI12), parcourt aussitôt les lectures des manettes que cette tranche a
    marquées, puis regarde ce que `Dispatch` a rendu : **s'il reste du travail** (`Dispatch` rend vrai,
    GI12), la source le dit à la boucle (`Rearm::Again`), qui **repasse sans attendre** : elle lit ses
    messages et son arrêt avec un délai nul (la souris à 8 000 Hz n'attend donc jamais plus d'une
    tranche), puis rappelle la source **même si la poignée n'est pas signalée** ; **s'il n'en reste
    plus**, la source rend `Rearm::Wait` et la boucle se remet en attente sur la poignée. Ainsi le
    quota a un sens (une tranche entre deux lectures de messages) et rien ne dépend de la façon dont
    la poignée se réarme, **que la documentation n'écrit pas** (GI12 ; PW46, `non vérifiée`) : dans
    les deux cas connus, la règle tient. **Poignée qui se remet à zéro d'elle-même au réveil** : du
    travail arrivé pendant notre tranche la relève, et ce qui restait en file est repris par
    `Rearm::Again`, sans attendre de signal ; aucune lecture ne reste en file. **Poignée qui reste
    levée tant que la file n'est pas vide** : le premier appel qui vide la file la baisse, et un
    réveil de trop ne coûte qu'une tranche vide. **Les deux cas qui casseraient** sont une poignée
    qui resterait levée **file vide** (la boucle se réveillerait sans fin), et un `Dispatch` qui
    rendrait « il reste du travail » sans rien livrer (du travail interne de GameInput, des éléments
    que nos rappels filtrés ne voient pas, un élément remis en file : rien de cela n'est écrit, GI12) :
    `Rearm::Again` ferait alors repasser la boucle sans fin, **un cœur à 100 %**, au repos, sans
    jamais passer par l'attente (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 25). Ils sont **gardés ensemble** : la source
    compte **les passages de suite qui n'ont rien livré** (aucune lecture, aucun avis), qu'ils
    viennent d'un retour d'attente immédiat (la poignée trouvée levée dès l'entrée dans l'attente) ou
    d'un `Again` ; un passage qui livre quelque chose remet le compte à zéro ;
    au-delà de `input.gameinput.stuck_handle_wakes` de suite, la poignée est **déclarée bloquée** :
    la boucle ne l'attend plus, et GameInput est lu **aux visées** (`ReadAims`, ci-dessous : juste
    avant chaque frontière de pas et chaque départ d'image tant que le jeu tourne, et toutes les
    `input.pad.rest_poll_ms` au repos), une tranche de `Dispatch` puis le parcours de l'historique
    à chaque visée ; rien n'est perdu (l'historique garde une demi-seconde, bien plus que l'écart
    entre deux visées), seuls l'âge et les réveils au repos deviennent ceux des visées ; c'est dit
    (`input.gamepad.status` : `wake = aimed`, raison `handle_stuck` ; `input.gamepad.path_changed`)
    et compté. **Une poignée déclarée bloquée le reste pour la session**, jusqu'au rechargement du
    module (rien ne dit qu'elle se remettrait). À une visée, une tranche qui rend « il reste du
    travail » ne fait pas repasser sans attendre : la tranche suivante attend la visée suivante, si
    bien qu'aucune boucle sans fin ne reste possible. L'essai `gameinput_handle_rearms_after_dispatch` (CI de Windows, vrai moteur) lit le
    vrai comportement ; les essais `gameinput_work_left_is_resumed_without_wait` et
    `gameinput_stuck_handle_falls_back_to_aims` (source d'essai, partout) jouent les quatre cas (le
    quatrième : un `Dispatch` d'essai qui rend toujours « il reste du travail » sans rien livrer :
    déclaré bloqué après `input.gameinput.stuck_handle_wakes` passages, puis lu aux visées, le fil
    au repos entre deux visées).
    **Aucun réveil périodique de notre fait** : rien n'arrive, rien ne réveille ; le seul réveil est
    l'arrivée d'une lecture ou d'un avis d'appareil.
  - **Une manette posée qui produit des lectures, et ce qui se passe au repos** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive),
    point 14). Qu'un appareil immobile produise des lectures (rapports HID répétés, bruit d'un
    manche) n'est pas écrit dans la documentation ; **s'il en produit, la conséquence entière, sans
    garde, serait** : le fil réveillé à la cadence des rapports de l'appareil ; chaque lecture qui
    change un axe d'un bruit écrirait un enregistrement d'axe (les valeurs sont brutes, sans zone
    morte, ci-dessus) ; le conducteur, qui compte comme neuf « un anneau d'entrées qui a du neuf »
    (`002-boucle-d-image/001-frame-sommaire-et-validation.md`, critère du neuf), se réveillerait et ferait dessiner : **tout le moteur
    redessinerait, une manette posée sur la table**, contre « aucun réveil au repos » (C-5, DEC-241).
    **Deux gardes,
    chacune avec un défaut** : (1) **un plancher de réveil des axes, au producteur**,
    `input.gamepad.axis_change_floor_permille` (**3 ‰** par défaut ; l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 26, qui
    remplace la forme du point 14). **Il ne touche jamais à la valeur que le jeu lit** : la case de
    l'appareil (`InputStateBoard`) reçoit **chaque** valeur lue, exacte, avec son heure ; la
    frontière du pas et la lecture du début de l'image prennent la valeur d'un axe absolu dans cette
    case (§3.10), jamais dans le dernier enregistrement. Le plancher ne décide que **si un changement
    devient un événement**, c'est-à-dire un enregistrement dans l'anneau, qui réveille le conducteur
    et fait dessiner : un changement d'axe s'y écrit quand la valeur s'écarte du **dernier
    enregistrement** de cet axe d'au moins le plancher, **ou quand elle atteint une borne de sa
    course** (0 ou 1 pour une gâchette, −1 ou 1 pour un manche), **ou quand elle revient à la valeur
    neutre de l'axe** (0), quel que soit l'écart : une gâchette relâchée pas à pas, un manche qui
    revient au centre, un appui à fond s'écrivent donc toujours. Ce n'est **ni un lissage ni une zone
    morte** (EX-12) : aucune valeur n'est moyennée, retardée, recentrée ni retenue. **La lecture que
    ce design fait d'EX-3 pour les axes** : un axe est un état, lu exact à chaque usage ; un
    changement sous le plancher est dans la case, avec son heure, mais n'est pas un événement de
    l'anneau ; si rien d'autre ne réveille le moteur, l'image peut montrer un axe à moins du
    plancher de sa vraie valeur jusqu'au réveil suivant, jamais une borne ni le neutre manqués.
    **Le défaut, 3 ‰** : sous le pas d'un axe codé sur un octet (une gâchette de XInput va de 0 à
    255 : 1/255 ≈ 3,9 ‰), pour qu'un pas réel d'un tel axe soit toujours un événement ; il retient
    le bruit des axes plus fins (un manche sur seize bits a des pas de 0,03 ‰) ; un bruit d'un pas
    sur un octet fait alors dessiner, ce que C-5 et B6 relèvent par modèle ; c'est plus de soixante
    fois moins que la zone morte par défaut d'un moteur répandu (0,2, I2), que la carte d'entrées
    applique ensuite à sa place (§3.10) ; 0 fait un événement de toute lecture. (2) **Le seuil
    de réveil de GameInput** `input.gameinput.wake_threshold_permille`, **0 par défaut** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 26 : plus `auto` au plancher) : un seuil posé devient le seuil analogique du rappel de
    lecture (GI8 ; montré par la page des rappels, absent de la page de référence, GI12 : `[à
    vérifier dans l'en-tête]` ; s'il manque, le réglage est bloqué et dit), et une lecture sous le
    seuil ne réveille même pas le fil ; mais **à quoi GameInput compare ce seuil n'est pas écrit**
    (à la lecture d'avant, ou à celle du dernier rappel) : un retour au neutre fait de petits pas
    pourrait ne déclencher aucun rappel, et la case resterait, au repos, sur une valeur fausse. **Il
    n'est donc pas posé par défaut** : il le sera, par amendement, quand l'en-tête et B6 auront
    montré qu'une borne ou le neutre déclenchent toujours le rappel. Posé, un bouton réveille
    toujours, et un mouvement de manche sous le seuil reste dans l'historique : tant que le jeu
    tourne, le fil relit alors les manettes juste avant chaque frontière de pas et chaque départ
    d'image, par les visées (`ReadAims`). **Au repos**, donc, par défaut : une manette posée dont le
    bruit reste sous le plancher **ne réveille que le fil** de GameInput (une tranche et un parcours,
    sans événement : ni conducteur, ni image ; un réveil déclaré au §6) ; **une manette dont le bruit dépasse le
    plancher fait encore dessiner**, à la cadence de ses rapports : c'est un écart déclaré (§13.1,
    ligne de C-5), que le joueur ou le jeu lève en montant le plancher, et que **C-5 et B6 mesurent
    par modèle de manette sur une machine Windows** : lectures par seconde, enregistrements écrits,
    réveils du conducteur et images dessinées, manette posée (§12). La zone morte de la carte
    d'entrées ne l'empêche pas : elle s'applique à la frontière du pas, après le critère du neuf.
    **Où le plancher s'applique : à tout producteur de manettes, sur toutes les plateformes**
    (DEC-148) : GameInput et XInput (Windows), gilrs (Linux, et le repli de Windows),
    GameController (Apple), les événements de manette d'Android ; une seule écriture,
    `axis_moved` de `t3dd_input` (`src/axis_floor.rs`, lot `entrees-L2`), que chaque producteur
    appelle avant d'écrire un enregistrement d'axe (une comparaison) ; une même manette donne les
    mêmes événements partout. Ce que fait le producteur d'Android, dont le chemin exact est lu par
    `fenetre-L2`, y est vérifié par le même essai. **Une zone morte de bruit au producteur**
    (recentrer à 0 toute valeur proche du centre) **est écartée** : elle changerait la valeur
    elle-même, et la zone morte est un choix du jeu, par joueur, dans la carte (§3.10, EX-12).
  - **Chaque lecture, une à une, datée.** Le rappel de lecture (filtré aux manettes et contrôleurs)
    ne sert qu'à marquer la manette « à lire » dans une table fixe de la frontière ; après le
    `Dispatch`, le fil parcourt, pour chaque manette marquée, **toutes** les lectures arrivées
    depuis la dernière lue (`GetNextReading`, dans l'historique d'une demi-seconde par appareil,
    GI7), dans l'ordre : chaque lecture donne, par différence avec la précédente, ses fronts
    (appui, relâche) et ses axes, **à l'heure du système de cette lecture** (§3.9, table des
    heures). Un appui et son relâché arrivés entre deux réveils sont deux lectures : **deux
    fronts, jamais perdus** (EX-14), sans dépendre de ce qu'un rappel regroupe ou non. **La limite
    du matériel** : un appui plus bref que l'intervalle entre deux rapports de l'appareil n'est dans
    aucune lecture (l'appareil ne l'a jamais envoyé) ; aucun chemin ne peut le voir, et ce design
    n'en promet rien. Le seul cas où une lecture rapportée manque est un fil resté endormi plus d'une demi-seconde après une lecture (la
    lecture de référence a quitté l'historique, GI7) : il est **compté**
    (`input.pad_history_lost`, par manette), et la manette se resynchronise sur sa lecture
    courante, avec les relâchés synthétiques de ses boutons, comme après un débordement d'anneau.
  - **L'arrivée et le départ.** Le rappel d'appareils (GI9) donne d'abord chaque manette déjà
    branchée, puis chaque arrivée, départ ou changement, dans le même ordre que les lectures (GI8) ;
    en v4, ces premiers avis arrivent **après** l'inscription, par la file de travail, donc pendant
    une tranche de `Dispatch` sur ce fil, jamais pendant l'appel d'inscription (GI12 : l'énumération
    est toujours asynchrone en v4, l'énumération bloquante est retirée) ; l'état que nomme le rappel
    est de toute façon **épinglé avant l'inscription** (PW48), si bien qu'un avis qui tomberait
    pendant l'appel, sur ce même fil, trouverait un état valide :
    l'arrivée prend une case (génération augmentée, `input.device.added`), son nom vient de
    GameInput ; le départ écrit les relâchés synthétiques et remet les axes au repos (§3.9, table des
    appareils). L'identifiant stable de l'appareil (GI9) est gardé dans sa description, pour qu'un
    joueur retrouve sa manette d'une partie à l'autre (P7).
  - **La correspondance des boutons.** L'état d'une manette de GameInput (quatre boutons de face,
    croix, épaules, gâchettes de 0 à 1, deux manches de −1 à 1, boutons des manches, vue et menu,
    palettes) se range dans nos éléments **par position** (`Face(South)` pour le bouton du bas,
    quel que soit son libellé ; §3.10, la table des éléments d'`entrees-L2`) ; les libellés que
    l'appareil annonce, s'il en annonce (aucune page lue ne les décrit : `[à vérifier dans
    l'en-tête]` par `entrees-gameinput` ; absents, la description n'en porte pas), vont dans la
    description de l'appareil, pour les icônes de l'interface (P3b) ;
    un contrôleur qui n'est pas une manette (volant, manche de vol) donne ses boutons et ses axes
    comme un appareil générique, dans les codes de `BUTTON_CODES` et `AXIS_CODES`, un code au-delà
    étant refusé et compté (`input.unknown_code`) ; les boutons du système (guide, partage)
    appartiennent au système et ne sont pas lus.
  - **Les vibrations.** GameInput les porte (`SetRumbleState`, quatre moteurs de 0 à 1, appliqués
    seulement quand le jeu a le focus, GI9). Le chemin est écrit ici, codé en P7 avec la commande
    de retour de force pour toutes les plateformes (§13.1) : le jeu écrit l'état voulu d'une manette
    dans une case atomique ; le fil des entrées brutes l'applique à son réveil suivant, la dernière
    valeur gagnant ; la commande réveille le fil par un événement de la frontière, attendu avec les
    autres (FW9).
  - **Le focus.** Le moteur d'exécution livré à côté du jeu ne gère pas le focus (GI4) : la règle du
    focus du processus de ce design s'applique à GameInput comme à tout producteur hors du fil
    principal (l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive), points 26 et 44 : `input.background`, `accepts_presses`) ; l'entrée en
    arrière-plan n'est jamais demandée à GameInput.
  - **Ce que coûte ce chemin.** Aucune allocation de notre code en régime : la table des manettes
    de la frontière (une case par appareil, sa dernière lecture gardée, son dernier état) est
    réservée à l'allumage à `input.devices.max` cases ; les lectures sont des objets de GameInput,
    tenus et rendus un par un ; ce que GameInput alloue lui-même passe par **son propre tas**, que
    l'allocateur qui compte de C-2 ne voit pas : la CI de Windows le relève **hors du processus**
    (la mémoire privée du processus d'essai, lue par l'étape de CI avant et après dix mille lectures
    de la manette synthétique, sans code de plus dans la frontière) et le publie à part, en disant
    que c'est une croissance de mémoire et non un compte d'allocations (§6, §12). Aucun verrou sur le chemin d'une image : les fronts vont dans l'anneau du fil, les
    états dans les mots atomiques de la case (§3.9) ; aucun appel à GameInput hors de ce fil. **Rien
    ne coûte sans manette** (aucune lecture, aucun réveil de notre fait), et **rien n'est chargé**
    quand le chemin des manettes est `off` ou que le module `input` n'a jamais été allumé (ni
    bibliothèque, ni fil). Un module `input` **éteint en marche** après avoir chargé GameInput rend
    tout (rappels, lectures, appareils, poignée, répartiteur, interface) et son fil s'arrête, mais la
    bibliothèque **reste chargée jusqu'à la fin du processus** (§10, invariant 1 ; PW47), avec les
    fils que le moteur d'exécution y garderait : un écart déclaré au §13.1.
  - **Ce que le jeu en sait.** `input.gamepad.status` dit le chemin qui sert et pourquoi, le moteur
    d'exécution pris (origine, version, version d'API) ou la raison de son absence, les candidats
    essayés et la raison de chaque refus, si le repli est permis, la façon dont le fil est réveillé
    (`handle`, ou `aimed` après une poignée déclarée bloquée), et les comptes (lectures perdues de
    l'historique, changements que XInput n'a pas vus en repli, retours d'attente vides,
    changements d'axe retenus sous le plancher) ; `input.gamepad.path_changed` part à chaque changement ; `input.device.list` dit le
    chemin de chaque manette (`gameinput`, `xinput`, `gilrs`).
- **Windows, le repli (seulement quand GameInput manque ou refuse l'API v4, et que
  `input.gamepad.fallback = allow`)** : gilrs (Windows.Gaming.Input) est lancé tant qu'une manette
  que XInput ne voit pas est branchée (l'avis d'arrivée d'un appareil de jeu, sur
  `t3dd-input-raw`, suivi d'une lecture de XInput qui ne trouve pas de case neuve, le lance ; le
  retrait de la dernière l'arrête), et il lit alors **toutes** les manettes (un seul producteur,
  ci-dessus) ; sinon XInput, pour les manettes à ce protocole, par `rusty-xinput` (G4, sûr : aucune
  frontière à nous), lu par **un seul fil**, `t3dd-input-raw`, qui a le droit d'attendre le
  système, **juste avant chacun de ses deux usages**, quelle que soit la cadence de l'écran :
  - **avant chaque frontière de pas** : l'échantillonneur publie l'instant de sa dernière
    frontière et la période du pas de la piste des entrées (deux mots atomiques à nous) ; le fil
    vise la frontière suivante moins `input.pad.read_lead_us` ;
  - **avant chaque départ d'image** : chaque fil de présentation publie l'heure de son prochain
    départ (un mot atomique) ; le fil vise le plus proche moins la même avance ;
  - deux visées plus proches que l'avance se fondent en une lecture ; la boucle du fil attend ses
    messages avec un délai qui tombe à la lecture suivante (l'attente de messages de FW2, rien de
    plus), et `input.pad.read_lead_us = auto` vaut le **retard p99 mesuré** de ce réveil (calibré
    au démarrage, puis glissant, comme au §3.12) : jamais un nombre de machine ;
  - **au repos** (aucune frontière ni aucun départ depuis deux périodes), il lit toutes les
    `input.pad.rest_poll_ms`, pour qu'un appui réveille le jeu ;
  - chaque état lu passe le plancher de changement des axes (`input.gamepad.axis_change_floor_permille`,
    ci-dessus) avant d'écrire un enregistrement d'axe : une manette XInput posée et bruitée ne fait
    pas dessiner à chaque lecture du repos.

  **L'âge, depuis l'arrivée** (l = `input.pad.read_lead_us`) : pour la simulation, au plus
  T_s + l + r_s (une lecture par pas, juste avant sa frontière) ; pour l'affichage, au plus
  T_i + l + r_i ; à comparer à T_s + r_s et T_i + r_i pour une touche (§3.10). **Le choix, dans
  le repli, par le retard lu** : le repli (`input.gamepad.path` à `auto` sans GameInput, ou à
  `xinput`) prend XInput tant que l est plus petit que la période d'interrogation de gilrs sous
  Windows (8 ms, G2), et passe **toutes** les manettes à gilrs sinon (un seul producteur) : la
  simulation reçoit l'entrée la plus jeune des deux chemins du repli, quelles que soient la cadence
  du pas et celle de l'écran, et `input.gamepad.status` dit lequel sert et pourquoi. **Ce que coûte le fil qui attend** : rien quand aucune manette XInput
  n'est branchée (aucun délai armé : le fil ne se réveille que sur ses messages) ; sinon un réveil
  et un appel au système par manette, à chaque pas et à chaque image (fondus quand ils tombent
  ensemble), sur un fil qui n'est pas un worker (non mesuré, B6).

  XInput ne donne pas d'événement : un front se tire de deux états lus, et le numéro de paquet de
  l'état (G4) dit qu'un changement a eu lieu même quand les deux états lus sont égaux : un appui
  plus court que l'intervalle entre deux lectures ne se voit pas, et **se compte**
  (`input.pad_change_unseen`) au lieu de se perdre en silence : l'appui est perdu pour le jeu,
  seulement compté. C'est l'**écart déclaré du repli** contre EX-14, écrit au §13.1 (DEC-268 l'y
  réduit) ; une manette lue par gilrs sous Windows perd aussi un appui plus bref que son
  interrogation de 8 ms, **sans compte** (GI10 ; même ligne du §13.1). Les cases vides ne sont lues **qu'à l'avis
  d'arrivée** d'un appareil de jeu (l'interrogation d'une case vide est lente d'après l'usage
  courant, non vérifié, B6), jamais à intervalle.
- **Apple** : `GCController`, par des **gestionnaires** posés sur la file principale, comme la
  souris : chaque changement arrive dès que le système le donne, sans sondage. La lecture directe
  des éléments depuis un worker n'est pas prise : le fil permis pour ces lectures n'est pas
  établi (lot `apple-pont-L1`).

Le retour de force (vibrations, gâchettes) n'est pas dans P2, sur aucune plateforme : écart au §13.1 ;
sous Windows, son chemin par GameInput est écrit ci-dessus, pour P7.

**Le toucher, le stylet, le texte.** Le toucher passe par winit (absent de winit sous macOS, où
le pavé tactile est une souris, W5) ; chaque doigt a son identifiant, ses phases (début,
déplacement, fin, annulation) et sa pression quand l'appareil la donne. Le stylet a son chemin
natif écrit par plateforme (table des chemins, ligne `[pen]`) ; en P2 il n'a pas de lot, et ce
n'est pas faute de matériel : écart au §13.1, avec son coût. Le texte et la méthode de saisie
passent par winit (`Ime`, à permettre par fenêtre, W5), sauf sous iOS et Android où winit ne les
porte pas (chemin natif écrit, écart au §13.1) : la chaîne que winit donne est recopiée dans l'anneau
de texte, et l'enregistrement en porte la position et la longueur ; la saisie de texte est
éteinte par défaut dans un jeu (`window.ime_default`), allumée par l'interface quand un champ de
texte prend le focus (P3b).

#### 3.9.1 Ce qu'une interface du moteur reçoit (l'éditeur)

Un jeu lit les anneaux de l'entrée. Une interface du moteur, comme l'éditeur, a besoin de plus : le signe
d'une touche, la position du pointeur, les fenêtres filles. Elle les reçoit par la même boucle, sans
employer `winit`.

**La ligne des événements** (`EventLine`). L'interface l'inscrit par `WindowClient::serve_events`. La
boucle la fabrique sur le fil principal et la garde d'une vie du module à l'autre. Elle lui donne chaque
événement, une fois la table des fenêtres à jour. Un appui que l'en-tête de la fenêtre prend ne va qu'à
l'en-tête. À la fin d'un passage, elle la sert une fois, avant
d'appliquer les demandes : une demande faite là s'applique dans le même passage. La ligne dit par `due`
quand elle veut le passage suivant. Un autre fil la réveille par `WindowClient::wake_loop`. Le client
d'une vie finie ne demande plus rien à la boucle : `EventWindows::client` donne celui de la vie servie. Sans ligne,
un événement coûte un test. Avec une ligne, la boucle n'alloue rien, à chaque déplacement du pointeur
compris.

**Les touches.** Une touche porte deux choses :

| Ce qu'on lit | Type | Pour quoi |
|---|---|---|
| sa place sur le clavier | `KeyPlace`, son usage HID | les commandes d'un jeu, les raccourcis de position |
| son sens selon la disposition | `LogicalKey` : un nom, un signe, une touche morte | les raccourcis écrits par leur signe |

**Le signe de chaque place** (demande 280). `KeySigns` dit ce que chaque touche tape seule, par sa place.
Un menu l'écrit pour une touche lue par sa place : `Z` pour `KeyW` sur un clavier français.
`PlatformEvent::KeySigns` le donne, et le redonne quand il change :

- macOS : AppKit le dit au premier passage de la boucle, puis quand la personne change de disposition
  (`t3dd_metal_bridge::KeyLayout`, `sign_of_key`) ;
- Windows et Linux : une touche pressée apprend son signe, avant l'événement de cette touche. winit ne
  donne rien de plus : un signe reste inconnu jusqu'à cet appui. Une touche qui tape un autre signe
  qu'avant dit que la disposition a changé : la boucle oublie alors les autres signes.

Une touche sans usage HID va à la ligne seule, jamais à l'anneau. Les touches maintenues (Majuscule,
Contrôle, Alt, Commande) arrivent par `Modifiers`, sans touche au départ du focus.

**Le texte.** Un champ de texte lit `Text`, jamais la touche : lui seul porte un signe composé. Il ouvre la
méthode de saisie (`WindowChange::Ime`) quand il prend le focus. Sans elle, macOS ne compose pas les
touches mortes. `Composition` donne le texte en cours, à montrer au curseur ; vide, la composition est
finie. `WindowChange::CompositionArea` dit où le texte s'écrit, pour y placer la liste des choix. macOS
donne un texte même quand Commande est maintenue : le champ l'écarte alors.

Sous macOS, winit 0.30.13 perd la touche pressée après un choix fait à la souris dans la liste (sa demande
4650). La boucle ferme donc puis rouvre la méthode de saisie après chaque texte qu'elle a donné, sauf si une
autre composition a commencé (`Entry::hear_the_next_key`). Limite : un texte que le système insère sans
composition en cours n'arrive pas, winit ne le dit pas.

**Le pointeur.** `PointerMoved` donne sa position en pixels de la fenêtre, depuis le coin haut gauche de
la zone intérieure. Pendant qu'un bouton est maintenu, elle peut sortir de la fenêtre. Un curseur
verrouillé n'a pas de position : rien n'est dit. Un jeu tourne sa vue par le mouvement brut, jamais par
cette position.

**Les fenêtres filles** (`WindowPlacement::child`). Une fille nomme sa mère et son rôle. Elle se ferme avant
sa mère, sa surface rendue d'abord. Une fille dont la mère est partie est refusée.

**Une fenêtre que son programme dessine** (`WindowPlacement::own_surface`). Le module `present` ne lui donne
aucune sortie. Toutes les fenêtres de l'éditeur sauf la principale sont dans ce cas.

| Système | Palette | Menu et bulle d'aide | Au-dessus de la mère par |
|---|---|---|---|
| Windows | oui | oui | la fenêtre propriétaire du système |
| macOS | oui | oui | le niveau de la fenêtre, baissé sous les fenêtres ordinaires quand l'application perd le focus |
| X11 | oui | oui, hors du gestionnaire de fenêtres | le même niveau et le type de la fenêtre |
| Wayland | oui, placée par le système | non : `window.child_unavailable` | rien |
| Android, iOS | selon le système | non : `window.child_unavailable` | rien |

Le niveau baissé est sous les fenêtres ordinaires, jamais parmi elles. Une fenêtre qui entre dans un niveau
peut passer devant celles qui y sont déjà : elle couvrirait l'application que la personne vient d'ouvrir.
Pendant ce temps, la mère peut couvrir sa fille ; la fille revient devant avec le focus. Le niveau baisse
un dixième de seconde après la perte du focus : passer d'une fenêtre du moteur à une autre ne fait rien
clignoter. Un menu ouvert sans le focus s'ouvre au niveau ordinaire, au-dessus de sa mère. Un menu X11 échappe
au gestionnaire de fenêtres, donc au niveau : l'interface le ferme quand le focus part. Sous Windows, la fille
se cache avec sa mère réduite ; sous macOS et X11, l'interface la cache.

Là où le système ne pose pas un menu, l'interface le dessine dans sa fenêtre.
`WindowClient::floats_children` le dit d'avance, une fois la boucle lancée. Un menu demandé avant est refusé
par la boucle : la ligne reçoit `closed`. Le lien direct entre deux fenêtres (`with_parent_window`)
est écarté : `winit` le marque `unsafe`, et sous Windows il coupe la fille au bord de la mère. Un appui
dans un menu peut lui donner le focus (macOS, Windows) : l'interface le rend par `WindowChange::Focus`.

**La place sur le bureau.** `EventWindows::frame_of` lit la place d'une fenêtre à son ouverture et à la fin
d'un passage. Wayland ne la donne pas : la réponse est vide. `WindowPlace` nomme le coin du cadre. Une place à
garder s'écrit depuis le coin de son écran (`WindowPlace::OnDisplay`, donné par `EventWindows::place_of`) :
sous macOS, deux écrans d'échelles différentes n'ont pas de pixels communs, et `Desktop` y est ambigu. D'un
lancement à l'autre, macOS et X11 peuvent changer le numéro d'un écran : l'interface garde aussi son nom. Une place
dans la mère reste juste quand la mère et la fille sont sur deux écrans d'échelles différentes. La marque « document modifié » existe sous macOS seulement ;
ailleurs, le titre le dit.
