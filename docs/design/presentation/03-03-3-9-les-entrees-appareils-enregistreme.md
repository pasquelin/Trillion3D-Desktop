# presentation — 3.9 Les entrées : appareils, enregistrements, anneaux, heure … 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14)
Index : [presentation.md](../presentation.md)

### 3.9 Les entrées : appareils, enregistrements, anneaux, heure

**Un enregistrement de 64 octets par événement**, écrit par son producteur dans son anneau,
sans allocation (`InputRecord`, §4) :

| Champ | Taille | Pourquoi |
|-------|-------:|----------|
| heure, en nanosecondes de l'horloge monotone du moteur (`core.md`) | 8 | l'heure de l'événement : du système, ramenée à notre horloge, quand elle existe ; sinon celle de la réception |
| numéro d'ordre du producteur | 4 | l'ordre total dans un anneau, et le départage de deux heures égales |
| appareil (`AttachedDevice` : case et génération) | 4 | quel appareil ; une case réemployée change de génération |
| fenêtre (`WindowId`, forme compacte) | 4 | le focus ; 0 pour un appareil sans fenêtre (manette) |
| genre (touche, bouton, axe absolu, mouvement relatif, molette, toucher, texte, branchement) | 1 | ce que porte la charge |
| drapeaux : heure du système ou de réception, synthétique, injecté, répétition, débordement | 1 | ce que l'on sait de l'événement ; un événement injecté porte son drapeau jusqu'aux marqueurs |
| code (touche physique, bouton, axe) | 2 | l'élément de l'appareil |
| charge (deux `f64` pour un mouvement, valeur `f32` d'un axe, position et pression d'un toucher, ou position et longueur d'un texte dans l'anneau de texte) | 36 | la valeur ; un texte vit à part |
| réserve | 4 | alignement ; jamais lue |

**Un anneau par producteur, un seul écrivain** : les événements de winit (fil principal) ; les
rappels de GameController (un anneau à eux, écrit lui aussi sur le fil principal, par l'écrivain
que tiennent les gestionnaires de la frontière, PA4) ; le fil des manettes ; le fil des entrées
brutes (qui écrit aussi les lectures de GameInput, et en repli les états de XInput, seul lecteur
de l'un et de l'autre) ; l'injection par
commande, qui a plusieurs écrivains possibles
(tout fil qui sert une commande) et prend donc la file bornée sans verrou à plusieurs écrivains
de `core.md` (`BoundedQueue`), de la même taille, consommée par la même frontière (§3.10). Le fil
du chorégraphe n'en a pas : il ne produit pas d'entrée. Chaque anneau est un `SpscRing` de
`core.md`, de `input.ring_records` enregistrements, réservé à l'allumage du module ; le texte
(saisie, méthode de saisie) a son anneau d'octets, `input.text_ring_bytes`.

**Ce que l'on garde à côté des anneaux, pour lire sans consommer** (`InputStateBoard`, une case
par appareil, réservée) : les **sommes monotones** des mouvements relatifs (souris, molette),
en entiers à virgule fixe sur 64 bits, à l'échelle de la constante `MOTION_SUM_SCALE` (§9) ; les
derniers états des axes absolus (manches, gâchettes) avec leur heure, sous un numéro de
séquence ; les boutons tenus, en mots de bits atomiques. Un lecteur lit une **différence de
sommes** entre deux relevés : deux lecteurs d'une même image lisent la même chose (Q-11), et
aucun ne gêne l'autre. Tout est fait de mots atomiques : aucun verrou, aucun `unsafe`.

**Qui écrit la case d'un appareil.** Pour un appareil réel, **son seul producteur** : les axes
sous numéro de séquence n'admettent qu'un écrivain. Pour un appareil **injecté**
(`input.event.simulate`, plusieurs écrivains possibles), l'écrivain qui pousse l'enregistrement
avance aussi la case, par des opérations qui admettent plusieurs écrivains : les sommes par
addition atomique (l'addition ne dépend pas de l'ordre), les boutons tenus par « ou » et « et »
atomiques sur leur bit, la valeur d'un axe absolu injecté et son numéro d'injection dans **un
seul mot atomique** (valeur en 32 bits, numéro en 32 bits), sans numéro de séquence, et l'heure
de la plus récente injection par maximum atomique sur un mot à part. Ainsi la
lecture du début de l'image voit l'entrée injectée **comme une entrée réelle**, sans attendre la
frontière du pas (essai `injected_motion_seen_by_image_glance`). GameInput, et XInput en repli,
n'ont qu'un lecteur, le fil des entrées brutes : l'état d'où se tirent leurs fronts n'a jamais deux
écrivains.

**Un genre d'entrée, un seul producteur** (EX-3, EX-14 : un appui donne un front, jamais deux).
Dès qu'un chemin natif sert un genre d'entrée, l'autre chemin **se tait pour ce genre** : il
n'écrit aucun enregistrement de ce genre, et la case de l'appareil n'a qu'un écrivain. Le choix
est publié dans un mot de bits atomique de `InputStateBoard` (« genres servis en natif »), posé
par le module `input` à l'allumage d'un chemin natif et lu par l'autre producteur avant d'écrire
(une lecture atomique par événement, sur son fil, hors de l'image) ; un changement de chemin en
marche écrit d'abord un relâché synthétique pour chaque bouton tenu de l'ancien producteur, puis
bascule le mot. Par plateforme :

| Plateforme | Genre | Producteur retenu | L'autre chemin, et comment il se tait |
|------------|-------|-------------------|---------------------------------------|
| Windows | touches, boutons de la souris, mouvement relatif, molette | les entrées brutes (`t3dd-input-raw`), quand `input.mouse.path` prend le chemin natif | les événements de **fenêtre** de winit (touches, boutons, molette) ne sont pas écrits comme fronts ; winit ne garde que le **texte** (`KeyEvent.text`, la méthode de saisie), la position absolue du curseur et le focus ; ses événements d'appareil sont déjà coupés (ci-dessous) |
| Windows | manettes | **GameInput** pour **toutes** les manettes qu'il voit (amendement 12) ; **en repli seulement** (GameInput absent ou refusant l'API v4, `input.gamepad.fallback = allow`) : XInput tant que toutes les manettes branchées sont XInput, **ou** gilrs (Windows.Gaming.Input) pour **toutes** dès qu'une manette que XInput ne voit pas arrive, ou quand le retard mesuré du fil rend XInput plus vieux que gilrs (ci-dessous) | tant que GameInput sert, ni XInput ni gilrs ne sont lancés ; dans le repli, Windows.Gaming.Input énumère aussi les manettes XInput : gilrs ne tourne **jamais** en même temps que la lecture de XInput ; à la bascule, XInput se tait (aucune lecture), puis gilrs démarre ; au retrait de la dernière manette non XInput, l'inverse ; un changement de chemin en marche (réglage, rechargement du module) écrit d'abord les relâchés synthétiques de l'ancien |
| macOS, iOS, iPadOS | touches, boutons de la souris, mouvement relatif | GameController (`GCKeyboard`, `GCMouse`), quand `input.mouse.path` prend le chemin natif | winit n'écrit plus de fronts de touches ni de boutons, ni de `DeviceEvent::MouseMotion` ; il garde le texte, la méthode de saisie, la position du curseur et le focus |
| macOS | manettes | GameController | gilrs n'est lancé que s'il est forcé (`input.gamepad.path = gilrs`), et GameController se tait alors pour les manettes |
| Linux, Android | touches, souris | winit seul | — |
| Linux | manettes | gilrs seul (il ne lit que des manettes) | — |

Essais, chacun dans le lot qui pose le chemin natif : `one_press_one_front_per_platform` (un appui
réel simulé par les deux chemins de chaque plateforme donne un seul front et une bascule `toggle`
qui ne s'annule pas ; les sommes de la souris ne doublent pas), au lot `entrees-L4` ;
`pad_kind_has_one_producer_on_windows` (une manette XInput, puis une manette non XInput branchée :
aucun front en double, relâchés synthétiques à la bascule ; et GameInput servant, ni XInput ni gilrs
lancés), au lot `entrees-L4`.

**Lire sans fin, jamais.** Une lecture sous numéro de séquence qui croise une écriture (une
souris à 8 000 Hz écrit sans cesse) recommence **au plus `input.read_retries` fois**, puis rend la
valeur du relevé précédent, gardée à côté, et le compte (`input.read_stale`, par appareil) ; le
temps d'une lecture du début de l'image est donc borné.

**Anneau plein.** Le producteur n'attend jamais : l'enregistrement qui ne tient pas est
**compté** (`input.ring_overflowed`, par producteur, regroupé en un événement par
`input.report_interval_ms` au plus) et la case de l'appareil reste juste
(sommes, états et boutons tenus sont écrits quoi qu'il arrive). La frontière suivante voit le
débordement et **resynchronise** les fronts sur les boutons tenus : aucune touche ne reste
enfoncée, aucun relâché n'est perdu ; ce qui peut se perdre, et se compte, est un appui plus
court que l'intervalle de débordement. La resynchronisation suit le tableau, qui voit déjà les écritures encore dans l'anneau : un appui ou un relâché daté après l'instant de la frontière en sort donc jusqu'à un pas en avance, à l'heure de la frontière, sans sa fenêtre, et son vrai enregistrement est ensuite jeté comme ne changeant rien. Rien n'est perdu ni joué deux fois ; seules l'heure et la fenêtre de ces quelques événements sont perdues, et seulement après un débordement, qui est déjà compté. Attendre que l'anneau soit vidé avant de resynchroniser garderait l'heure, mais laisserait une touche tenue tant que l'anneau n'est pas vidé.

**L'heure d'un événement, plateforme par plateforme.** Chaque enregistrement dit si son heure
vient du système ou de sa réception. La réception se date sur un fil qui dort jusqu'à
l'événement et ne fait rien d'autre : l'écart avec l'arrivée réelle est le délai de réveil du
fil, que B6 mesure (non mesuré ici).

| Producteur | Heure | Conversion vers l'horloge du moteur | État |
|------------|-------|--------------------------------------|------|
| fil principal (winit, toutes plateformes) | réception (winit 0.30 n'en donne pas, W7) | aucune | conçu ; macOS à mesurer ici (B6) |
| fil des entrées brutes (Windows) | réception par lots, sur un fil dédié, à l'horloge monotone de `core.md` | aucune | conçu sans être mesuré |
| GameInput (Windows), lu par le fil des entrées brutes (amendement 12) | **l'heure du système** de chaque lecture, en microsecondes, « quand l'entrée a été faite » (GI7) | la base de l'horloge de GameInput n'est pas écrite (GI7) : à chaque réveil, une paire de lectures (l'heure courante de GameInput, puis notre horloge monotone) donne l'écart, appliqué à chaque lecture du réveil ; l'erreur est l'intervalle entre les deux lectures, mesuré et publié (`input.gamepad.status`) ; le refus d'une heure trop loin (ci-dessous) s'applique | conçu sans être mesuré ; la base de l'horloge lue par le lot `entrees-gameinput` dans l'en-tête et sur la CI de Windows |
| XInput (Windows, en repli seulement), lu par le fil des entrées brutes | l'heure de la lecture (XInput ne date rien ; un état lu est celui du moment de la lecture) | aucune | conçu sans être mesuré |
| rappels de GameController (Apple) | l'heure de l'événement si la fiche la donne (non vérifié) | même base que l'horloge monotone d'Apple si la fiche le confirme (non vérifié, lot `apple-pont-L1`) ; sinon réception | conçu ; à mesurer ici (B6) |
| fil des manettes (gilrs) | Linux : l'heure du noyau (G2), en heure murale ; macOS, Windows (en repli) : l'heure murale prise par gilrs à la création de l'événement (G2) | l'écart entre heure murale et horloge monotone, relu à chaque événement (deux lectures d'horloge) | conçu sans être mesuré ; macOS à mesurer ici (B6) |
| injection (`input.event.simulate`) | l'heure de l'acceptation de la commande, ou celle que l'appel donne (rejeu d'une suite enregistrée), à au plus `input.inject.time_window_ms` de l'acceptation, avant ou après, sinon l'appel est refusé `input.time_out_of_range` (amendement 8 point 79) | aucune | essais |

Une heure du système plus récente que la réception, ou plus ancienne qu'elle de plus de
`input.timestamp.max_skew_ms`, est **refusée** : l'enregistrement prend l'heure de réception, et
le refus se compte (`input.stamp_rejected`, par producteur). Une horloge murale qui saute (mise à
l'heure du système) ne peut donc pas dater un événement dans le futur ni loin dans le passé.

**Les appareils, branchés et retirés à chaud.** Une table de `input.devices.max` cases ; chaque
case a un état, et un seul compte (les appareils présents) :

| État | On y entre par | Compté présent | On en sort par, et ce qui la fait |
|------|----------------|:--------------:|-----------------------------------|
| libre | le départ ; la case rendue | non | branchement vu par un producteur → branché ; table pleine : refus compté (`input.device_table_full`), l'appareil n'est pas lu |
| branché | branchement (gilrs, entrées brutes, avis d'arrivée d'un appareil par le rappel d'appareils de GameInput, avis d'arrivée suivi d'une lecture de XInput en repli, GameController, premier événement d'un appareil de winit) : génération augmentée, `input.device.added` | oui | retrait → retiré |
| retiré | retrait vu par le producteur : il écrit un relâché **synthétique** pour chaque bouton tenu, remet ses axes au repos, puis l'enregistrement de retrait | non | la frontière qui lit l'enregistrement de retrait le confirme → libre (la case revient à sa génération suivante, `input.device.removed`) |

Une case retirée n'est jamais réemployée avant la confirmation : un enregistrement encore dans
l'anneau ne peut pas être attribué au nouvel appareil.

**La perte du focus.** Quand une fenêtre perd le focus, le fil principal écrit un relâché
synthétique pour chaque touche et bouton tenus par cette fenêtre (`input.focus_loss.release`,
vrai par défaut) : le joueur ne retrouve pas une touche « collée » au retour (le symptôme
« appuyer deux fois » de CL-14).

**La souris brute.** Elle n'a ni accélération ni lissage (EX-12). winit livre un mouvement brut
(W6) partout ; deux chemins natifs le remplacent là où ils existent :

- **Windows** : la frontière inscrit la souris et le clavier aux entrées brutes de sa **fenêtre
  cachée de niveau supérieur**, sur `t3dd-input-raw` (la même fenêtre que celle des avis, §3.6), et les lit **par lots** (M2), avec l'option qui les
  reçoit en arrière-plan (S31) pour ne rien perdre au retour du focus. Comme une seule fenêtre
  par classe d'appareil peut être inscrite dans un processus (M1), le module demande d'abord à
  winit de ne plus écouter les événements d'appareil, puis s'inscrit, puis vérifie son
  inscription à chaque changement d'appareil ; une inscription perdue se refait et se compte
  (`input.raw_registration_lost`). L'ordre exact dans lequel winit inscrit et retire ses classes
  se lit dans son source (lot `win32-pont-L1`).
- **Apple** : `GCMouse` de GameController, dont les gestionnaires donnent les mouvements bruts
  (A2) ; ils tombent sur le fil principal (§3.6).

**Jamais de saut au recentrage du curseur** (CL-8). Le mouvement relatif ne se tire **jamais**
d'une différence de positions du curseur : il vient des chemins bruts (entrées brutes, `GCMouse`,
`DeviceEvent::MouseMotion` de winit), qui donnent le déplacement de l'appareil. Quand la souris
est verrouillée (`window.set { cursor: locked }`), le système tient le curseur là où il le peut
(winit sous macOS et Wayland) ; là où winit ne le peut pas (sous Windows, d'après sa
documentation : non relu mot à mot, lot `fenetre-L1`), le curseur est confiné et caché, et un
recentrage éventuel par le fil principal ne change aucun déplacement brut. Que le mouvement brut
de chaque plateforme ne contienne jamais un recentrage fait par le programme : non vérifié par
plateforme, essai `cursor_recenter_never_jumps` (souris d'essai, recentrage simulé) et B6.

**Les manettes.** gilrs est le chemin commun de Linux (pile imposée, G1) ; ses valeurs, comme celles
de chaque chemin, sont brutes, sans zone morte (les zones mortes sont dans les profils de source de
la carte d'entrées, par joueur, §3.10). gilrs n'est **lancé que là où il sert** (§3.6) : sous
Linux ; sous Windows, **en repli seulement**, tant qu'une manette que XInput ne voit pas est
branchée (ci-dessous) ; sous macOS, seulement si `input.gamepad.path = gilrs`. Deux chemins natifs
retirent l'âge qu'ajoute un fil qui sonde à son rythme, et la perte d'un appui bref :

- **Windows : GameInput** (DEC-268, amendement 12 ; sources GI1 à GI9). Toutes les manettes que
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
    échoue** (aucune interface rendue) **reste chargé et n'est plus jamais appelé** (amendement 12,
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
    ci-dessous). **Une seule règle pour le travail en file** (amendement 12, point 11) : réveillé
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
    jamais passer par l'attente (amendement 12, point 25). Ils sont **gardés ensemble** : la source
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
  - **Une manette posée qui produit des lectures, et ce qui se passe au repos** (amendement 12,
    point 14). Qu'un appareil immobile produise des lectures (rapports HID répétés, bruit d'un
    manche) n'est pas écrit dans la documentation ; **s'il en produit, la conséquence entière, sans
    garde, serait** : le fil réveillé à la cadence des rapports de l'appareil ; chaque lecture qui
    change un axe d'un bruit écrirait un enregistrement d'axe (les valeurs sont brutes, sans zone
    morte, ci-dessus) ; le conducteur, qui compte comme neuf « un anneau d'entrées qui a du neuf »
    (`frame.md`, critère du neuf), se réveillerait et ferait dessiner : **tout le moteur
    redessinerait, une manette posée sur la table**, contre « aucun réveil au repos » (C-5, DEC-241).
    **Deux gardes,
    chacune avec un défaut** : (1) **un plancher de réveil des axes, au producteur**,
    `input.gamepad.axis_change_floor_permille` (**3 ‰** par défaut ; amendement 12, point 26, qui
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
    de réveil de GameInput** `input.gameinput.wake_threshold_permille`, **0 par défaut** (amendement
    12, point 26 : plus `auto` au plancher) : un seuil posé devient le seuil analogique du rappel de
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
    principal (amendement 8, points 26 et 44 : `input.background`, `accepts_presses`) ; l'entrée en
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

### 3.10 L'échantillonnage au plus tard, et la carte d'entrées

**Deux points d'échantillonnage, deux lecteurs, aucun conflit.**

| Point | Qui le fait, sur quel fil | Ce qu'il lit | Ce qu'il en fait |
|-------|---------------------------|--------------|------------------|
| **la frontière de chaque pas** de la piste des entrées | le nœud 1 de `frame.md`, sur son worker, **au tout début**, avant l'étape (a′) qui applique les actions du pas (point d'accroche demandé au §13.6) | il **consomme** les anneaux jusqu'à l'instant où il s'exécute | la carte d'entrées change chaque geste reconnu sur un élément en **commande de jeu** typée, datée de **ce** pas, estampillée (joueur de la source, source de l'appareil, numéro par source), écrite dans les actions du pas ; il publie le relevé de sa frontière (sommes, derniers numéros, heure la plus récente) |
| **le début de chaque image** | le premier nœud du lot d'image (`PresentStage`), sur un worker de frame, puis une seconde fois juste avant la soumission (§3.11) | il **lit sans consommer** les sommes, les derniers états et les boutons tenus | il bâtit `InputSinceBoundary` : les valeurs des commandes d'entrée arrivées depuis la frontière du pas que l'image montre ; la présentation tardive (`LatePresentation`, `frame.md` §3.12) s'en sert pour la caméra et la visée |

Une entrée agit donc **une fois** sur la simulation (par la frontière, qui seule consomme) et se
**voit** dès l'image suivante (par la lecture du début de l'image), sans attendre le pas
suivant. La frontière ne lit jamais l'état « affiché » ; l'image ne change jamais la simulation,
sauf par une commande datée qu'elle envoie par le même chemin typé (la visée, `frame.md` §3.17
point 6, que la présentation tardive du jeu émet en P7).

**Une seule piste lit les appareils.** Les anneaux n'ont qu'un consommateur : seule la piste
des entrées (`input.track`, la piste principale par défaut) appelle l'échantillonneur à sa
frontière. Une piste d'aperçu ou de l'éditeur ne reçoit pas les appareils (l'éditeur reçoit
les siens par son interface, P3b) ; changer de piste se fait par commande, appliqué à un point
de service. Plusieurs joueurs sur une même machine jouent sur la même piste, chacun par
l'attache de ses appareils à son joueur (`play.binding.set` de `commandes.md` §3.16, un appareil
étant une source).

**L'ordre.** La frontière fusionne les anneaux par heure, puis par producteur, puis par numéro
d'ordre : un ordre total, qui ne dépend que des enregistrements. Un appui plus court qu'un pas
donne deux fronts, appliqués dans l'ordre (EX-14) : la commande voit « appuyé » puis
« relâché » dans le même pas, jamais rien.

**La carte d'entrées** (T-JEU-11, part de P2), **conçue à partir de nos besoins**. T-NON-47 et
DEC-206 excluent les noms **et le découpage** de la couche d'entrées du moteur étudié (contextes
empilés par priorité, actions, liaisons, modificateurs, déclencheurs, `etude-code-de-jeu.md`
§4.3) ; la forme qui suit part de cinq besoins, et chaque choix dit sa raison.

*Les besoins.* (1) Une action de jeu **est une commande** déjà déclarée, typée, relevée et
rejouée (DEC-132, `commandes.md` §3.16) : il ne faut pas un second catalogue d'« actions » à
tenir en accord avec le premier. (2) Le joueur remappe **toute** commande en jeu, inverse chaque
manche, règle la sensibilité d'au moins ±50 %, prend une bascule ou un maintien automatique à la
place d'un appui long (XAG 107, DEC-206), **par commandes** (règle n°3). (3) Une entrée
injectée suit le même chemin qu'une entrée réelle (PIL-13). (4) Rien ne coûte quand rien
n'arrive (D16), et la durée d'un geste est exacte au rejeu. (5) Un jeu a des états d'entrée (en
visée, sous l'eau, dans un menu) sans que leur mélange devienne une affaire d'ordre à
l'exécution.

*Comment d'autres font* (consulté le 2026-11-27, §3.2) : Steam Input déclare des actions et des
ensembles d'actions dans un manifeste, avec des couches qui remplacent des liaisons (I1) ; Godot
nomme des actions qui reçoivent des événements, avec une zone morte **par action** (I2) ;
`leafwing-input-manager` résout les conflits **à l'exécution**, la plus longue combinaison
l'emportant (I3) ; SDL nomme les boutons de face par leur **position** (I4) ; Visual Studio
Code ne garde qu'une table de raccourcis, chacun avec une **condition** sur des clés de contexte
que l'application pose, sans pile (I5). Le moteur étudié, lu dans son source le 2026-11-27 pour
le comparer, parcourt **à chaque image toutes** ses liaisons et toutes ses actions, et mesure la
durée de ses déclencheurs par le temps de l'image.

*La forme retenue*, quatre notions à nous :

| Notion | Ce qu'elle est | Pourquoi ce choix | Ce qu'elle fait mieux |
|--------|----------------|-------------------|-----------------------|
| **la commande d'entrée** (une commande `play = input` qu'un module du jeu déclare, `commandes.md`) | la cible d'une ligne, **sans objet intermédiaire** ; son argument est l'un de quatre genres de valeur : `press` (appuyé ou relâché), `scalar` (une valeur), `planar` (deux valeurs), `motion` (un déplacement relatif sommé sur le pas) | besoin 1 : le catalogue des commandes, gelé au démarrage, **est** la liste des actions ; le menu de remappage la lit par `input.command.list` | aucun accord à tenir entre deux catalogues ; une ligne vers une commande inconnue ou d'un autre genre se refuse **au chargement** (`input.map.unknown_command`, `input.map.kind_mismatch`) ; l'estampille et le rejeu sont ceux de toute commande |
| **la ligne** (`MapRow`) | `élément + geste + situations → commande + emplacement` ; l'élément est un élément physique nommé par sa **position** (touche physique, bouton de face sud, est, ouest, nord, gâchette gauche, manche droit, axe X de la souris) ; l'emplacement dit où va la valeur (`x`, `y`, `+x`, `−x`, `+y`, `−y` : quatre touches font une valeur `planar` en quatre lignes, sans objet « composite ») | besoins 1, 4 : une table plate, rangée au chargement par élément ; deux lignes sur le même élément et le même geste sont départagées par leurs situations, **au chargement** | à l'exécution, un front coûte **une** recherche dans la table de son élément et un test de masque par ligne de cet élément, quel que soit le nombre total de lignes ; aucun travail sans événement ; une ambiguïté se refuse au chargement en nommant les deux lignes (`input.map.ambiguous_rows`) au lieu de se résoudre à l'exécution par une priorité ou une consommation |
| **le profil de source** (`SourceShape`) | pour un joueur et un élément analogique (manche, gâchette, souris, molette) : zone morte (intérieure, extérieure ; **radiale** pour un manche, sur ses deux axes ensemble), sensibilité, courbe de réponse (exposant), inversion par axe, et un lissage facultatif (fenêtre en millisecondes, éteint par défaut) ; un enregistrement de taille fixe, **pas une chaîne d'objets** | besoins 2, 4 : la zone morte et la courbe sont des propriétés du **manche physique** du joueur, pas d'une ligne (Godot la met par action, I2 : deux actions sur un même manche n'ont alors pas la même zone morte) ; l'accessibilité (inversion par manche, sensibilité d'au moins ±50 %) se règle là, une fois | appliqué **une fois** par valeur lue de l'élément, partagé par toutes les lignes qui le lisent ; une fonction pure à champs fixes, sans appel indirect, sans allocation ; le joueur la règle par `input.shape.set` |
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
`reglages.md` §3.3 admet **aujourd'hui**, sans rien lui demander ; un réglage à clé n'irait pas :
il ne tient qu'une valeur scalaire par clé, sur un ensemble connu au gel, et les situations
viennent de la carte, chargée après le gel) : chaque élément de la liste est une ligne entière,
**situations comprises dans la valeur** (« commande emplacement situations élément geste »), que
le module vérifie contre la carte. Ses profils de source sont une autre liste,
`input.map.player_shapes` (« élément champs du profil »). **L'adresse est celle du profil**
(`input.map.player_rows@user:<profil>`, `reglages.md` §3.4) : une valeur par profil, lue pour
chaque profil vivant. **Le profil d'un joueur** : `reglages.md` lie un profil à un ou plusieurs
joueurs « par le module qui les crée (P2, P7) » ; en P2, **aucun module de ce design ne crée de
profil ni ne le lie** : c'est au module des joueurs de P7 (`mecaniques-de-jeu.md`), par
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
de l'écrire, par le registre des réglages (`setting.user.set`, `reglages.md`), donc sans fichier
à part ; la carte effective du joueur se rebâtit en travail de fond et s'échange au point de
service suivant. Le format du fichier et ses erreurs (une commande inconnue, un genre qui ne
colle pas, une ambiguïté) sont vérifiés au chargement, hors de l'image ; une carte refusée laisse
l'ancienne en place. Le format complet (champs, version, conversion vers les cartes d'entrées de
Trillion3D à l'export) s'écrit dans le lot `entrees-L2` et dans `docs/manual/` ; P6b et P7
l'étendent sans le changer (`etude-code-de-jeu.md` §8 : « le format de la carte d'entrées (P2 et
P6b) »).

**La carte en service, et sa fin.** Une carte (et la carte effective de chaque joueur) se lit
par la frontière **et** par la lecture du début de l'image (`InputGlance`, qui en tire les
valeurs des commandes d'entrée de la caméra et de la visée). Chacune prend, au début de son
travail, la carte courante et le numéro de son époque ; une carte remplacée n'est rendue qu'au
point de service où plus aucune frontière en cours **ni aucune image en vol** ne tient son époque
(la règle des époques de `gpu.md` §3.12, appliquée à une donnée du processeur). Essai
`input_map_swap_waits_for_image_glance`.

**Aucun lissage par défaut** (EX-12, LAT-F15) : `input.mouse.smoothing = off` ; un lissage choisi
est un champ du profil de source, qui dit sa fenêtre.

**Le rejeu, l'injection, les agents.** Les actions qu'écrit la frontière sont des commandes de
jeu comme les autres : relevées avec leur estampille, rejouées à l'identique (`commandes.md`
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
| manette par GameInput (Windows ; amendement 12), lue à l'arrivée de chaque lecture | comme une touche : celui de la simulation ou de l'affichage ci-dessus, plus le délai de réveil du fil (mesuré par B6, comme pour les entrées brutes) ; l'heure est celle du système ; au repos, le premier appui réveille le fil à son arrivée | au plus 8,3 ms |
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
manette a l'âge d'une touche** (DEC-268, amendement 12). **Seul le repli** (GameInput absent de la
machine, et `input.gamepad.fallback = allow`) garde un âge plus grand (en jeu, jusqu'à 8 ms de plus
par gilrs, `input.pad.read_lead_us` de plus par XInput ; au repos, jusqu'à
`input.pad.rest_poll_ms`, 16 ms par défaut, pour le premier appui sur une manette XInput) : c'est
l'**écart déclaré du repli**, écrit au §13.1, que le jeu peut lire (`input.gamepad.status`).

### 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14)

Trois lectures, de la plus sûre à la plus tardive, et une reprojection en option.

1. **Au début de l'image** (`frame.md` §3.12, défaut d'un projet : la caméra active porte
   `LatePresented`) : la présentation tardive reçoit le dernier état publié, `InputSinceBoundary`
   et l'heure d'affichage visée, et rend la transformation affichée.
2. **Juste avant la soumission** (chemin `submit`, défaut) : un nœud exclusif du lot d'image,
   posé juste avant `SubmitTask`, relit `InputSinceBoundary`, rappelle la présentation tardive
   pour le seul **ensemble de verrou** (la caméra active par défaut, `present.late_latch.set`) et
   **réécrit** le bloc de la caméra de l'image dans l'anneau d'envoi de `gpu.md` (§3.8), avant
   la soumission : une écriture du processeur avant la soumission, permise sur les trois API.
   Cela demande que les passes nomment la caméra **par son adresse dans l'anneau**, jamais par
   une copie faite à l'enregistrement : une exigence pour `render-graph.md` et `renderer.md`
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
   ligne « une image employée sur une autre file » de `gpu.md` §10) ; (c) son coût (B3). Le
   noyau demande un shader (`shaders-et-pipelines.md`). D'ici là, `present.late_latch.mode =
   auto` prend `submit`, et `present.path.list` dit pourquoi (`gpu_latch: rule_unverified`).
4. **La reprojection de rotation** (T-LAT-14, éteinte par défaut, `present.reprojection.mode =
   off`) : l'image est rendue avec une marge de bord (`present.reprojection.guard_band_permille`
   de la largeur), et la passe finale composée (`gpu.md` §3.20, chemin `compose`) la tourne de
   l'écart entre la rotation rendue et la dernière, lue par le fil de présentation juste avant
   `present`. **Rotation seule** : aucun décalage de position avec remplissage avant l'avis du
   conseil sur les brevets (T-NON-4, `etude-brevets-rendu.md`). Elle s'allume seulement si B3 la
   valide ; elle demande le chemin `compose` et son shader.

