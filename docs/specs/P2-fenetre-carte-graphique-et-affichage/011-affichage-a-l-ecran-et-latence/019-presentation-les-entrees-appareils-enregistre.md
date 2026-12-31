# presentation — 3.9 Les entrées : appareils, enregistrements, anneaux, heure … 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14) (partie 1/3)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.9 Les entrées : appareils, enregistrements, anneaux, heure

**Un enregistrement de 64 octets par événement**, écrit par son producteur dans son anneau,
sans allocation (`InputRecord`, §4) :

| Champ | Taille | Pourquoi |
|-------|-------:|----------|
| heure, en nanosecondes de l'horloge monotone du moteur (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | 8 | l'heure de l'événement : du système, ramenée à notre horloge, quand elle existe ; sinon celle de la réception |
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
de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`BoundedQueue`), de la même taille, consommée par la même frontière (§3.10). Le fil
du chorégraphe n'en a pas : il ne produit pas d'entrée. Chaque anneau est un `SpscRing` de
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, de `input.ring_records` enregistrements, réservé à l'allumage du module ; le texte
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
| Windows | manettes | **GameInput** pour **toutes** les manettes qu'il voit (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) ; **en repli seulement** (GameInput absent ou refusant l'API v4, `input.gamepad.fallback = allow`) : XInput tant que toutes les manettes branchées sont XInput, **ou** gilrs (Windows.Gaming.Input) pour **toutes** dès qu'une manette que XInput ne voit pas arrive, ou quand le retard mesuré du fil rend XInput plus vieux que gilrs (ci-dessous) | tant que GameInput sert, ni XInput ni gilrs ne sont lancés ; dans le repli, Windows.Gaming.Input énumère aussi les manettes XInput : gilrs ne tourne **jamais** en même temps que la lecture de XInput ; à la bascule, XInput se tait (aucune lecture), puis gilrs démarre ; au retrait de la dernière manette non XInput, l'inverse ; un changement de chemin en marche (réglage, rechargement du module) écrit d'abord les relâchés synthétiques de l'ancien |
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
| fil des entrées brutes (Windows) | réception par lots, sur un fil dédié, à l'horloge monotone de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | aucune | conçu sans être mesuré |
| GameInput (Windows), lu par le fil des entrées brutes (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) | **l'heure du système** de chaque lecture, en microsecondes, « quand l'entrée a été faite » (GI7) | la base de l'horloge de GameInput n'est pas écrite (GI7) : à chaque réveil, une paire de lectures (l'heure courante de GameInput, puis notre horloge monotone) donne l'écart, appliqué à chaque lecture du réveil ; l'erreur est l'intervalle entre les deux lectures, mesuré et publié (`input.gamepad.status`) ; le refus d'une heure trop loin (ci-dessous) s'applique | conçu sans être mesuré ; la base de l'horloge lue par le lot `entrees-gameinput` dans l'en-tête et sur la CI de Windows |
| XInput (Windows, en repli seulement), lu par le fil des entrées brutes | l'heure de la lecture (XInput ne date rien ; un état lu est celui du moment de la lecture) | aucune | conçu sans être mesuré |
| rappels de GameController (Apple) | l'heure de l'événement si la fiche la donne (non vérifié) | même base que l'horloge monotone d'Apple si la fiche le confirme (non vérifié, lot `apple-pont-L1`) ; sinon réception | conçu ; à mesurer ici (B6) |
| fil des manettes (gilrs) | Linux : l'heure du noyau (G2), en heure murale ; macOS, Windows (en repli) : l'heure murale prise par gilrs à la création de l'événement (G2) | l'écart entre heure murale et horloge monotone, relu à chaque événement (deux lectures d'horloge) | conçu sans être mesuré ; macOS à mesurer ici (B6) |
| injection (`input.event.simulate`) | l'heure de l'acceptation de la commande, ou celle que l'appel donne (rejeu d'une suite enregistrée), à au plus `input.inject.time_window_ms` de l'acceptation, avant ou après, sinon l'appel est refusé `input.time_out_of_range` (l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) point 79) | aucune | essais |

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
  reçoit en arrière-plan (M2) pour ne rien perdre au retour du focus. Comme une seule fenêtre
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

