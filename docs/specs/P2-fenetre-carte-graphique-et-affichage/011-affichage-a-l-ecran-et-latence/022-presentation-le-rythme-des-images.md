# presentation — 3.12 Le rythme des images … 3.20 L'interface qu'une console remplit (DEC-148 point 4) (partie 1/2)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.12 Le rythme des images

**L'horloge de présentation, par fenêtre** (`PacingClock`, qui réalise `PresentationClock` de
`002-boucle-d-image/001-frame-sommaire-et-validation.md` §4). Elle tient, pour la sortie de sa fenêtre :

| Ce que demande `002-boucle-d-image/001-frame-sommaire-et-validation.md` | Ce que rend `PacingClock` | D'où |
|---------------------------|---------------------------|------|
| `cadence()` : cadence nominale et plage variable | la cadence de l'écran de la fenêtre (§3.8), ou la cadence du limiteur si elle est plus basse ; la plage quand la fréquence variable est active | §3.8, limiteur ci-dessous |
| `next_target()` : l'heure d'affichage visée de l'image suivante | l'heure que donne le signal de l'écran (lien d'affichage : heure d'affichage estimée, A3, lue par `GpuSurface::link_update` dans `LinkUpdate::target_display`, §3.6 ; chorégraphe : heure attendue de la chronologie choisie, D1 ; `present_timing` : l'heure que nous visons, K1 ; DXGI : la dernière synchronisation lue plus le nombre de périodes, M5) ; sur le chemin de repli, la précédente plus la période | table des chemins, ligne `[clock]` |
| `last_gpu_end()` | la fin GPU de la dernière image, sur l'horloge étalonnée (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21) | `010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| `last_presented()` | la dernière heure d'affichage rapportée, avec l'image qu'elle concerne | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 (`presented_times`) ; sous Metal, une heure d'affichage n'est connue qu'après qu'une image gardée l'a reçue, et elle est lue à `acquire`, `link_update` ou `present` : `presented_times()` rend l'historique déjà écrit, sans appel natif (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P149) ; avec `gpu.metal.presented_times = estimate`, les heures sont dites `Estimated` |
| `frame_generation()` | faux en P2 (la génération d'images arrive en P3, T-RND-11) | — |
| `may_follow_sim()` | vrai quand la fréquence variable est active et que le mode le permet (§3.13) | ci-dessous |

Un changement de cadence ou d'écran fait émettre `frame.cadence_changed` par le conducteur au
cycle suivant (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9).

**Le départ de l'image, au plus tard** (Q-5, `present.late_start.mode = auto`). Le fil de
présentation reçoit le signal de l'écran pour l'image suivante (§3.13), avec l'heure visée V et,
quand l'API la donne, l'échéance de rendu E (lien d'affichage : `targetTimestamp`, A3, rendue par
`link_update` dans `LinkUpdate::render_deadline` ;
chorégraphe : échéance de la chronologie, D1 ; ailleurs E = V moins `present.deadline_guard_permille`
de la période).
Il calcule

> départ = E − P − m,

où P est le **travail prévu** (préparation de l'image, temps GPU, appel de présentation), au
centile `present.predict.quantile_permille` des images des `present.predict.window_ms` dernières
millisecondes, tenu dans un histogramme fixe comme D dans `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 (temps constant, aucune
allocation), et m la marge du départ, `present.late_start.margin_us`.

**Le départ ne dépend pas d'un sommeil imprécis.** `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 a mesuré, sur la machine de
mesure et pour le conducteur, un retard de réveil d'environ un quart de l'attente (4,0 ms au p99 à
120 Hz) et, sous charge, un p99 de 9 à 24 ms qu'aucune marge active ne ramène. Le fil de
présentation n'est pas mesuré (B5), mais rien ne permet de supposer qu'il ferait mieux. D'où trois
règles :

1. **Là où la plateforme donne une échéance, le système réveille lui-même au bon moment.** Le
   signal de l'écran **est** le réveil : le système appelle le délégué du lien quand l'image doit
   partir pour l'heure visée (A3 : `targetTimestamp`, échéance de rendu), le délégué réveille le
   fil de présentation par `unpark`, et ce fil lit les deux heures par `link_update` (§3.6, « Le
   réveil du fil de présentation par le lien » ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive), ligne 1) ; sa latence k
   règle combien d'images en avance ; le chorégraphe donne l'échéance de la chronologie choisie (D1) ;
   `present_timing` et la chaîne de composition laissent viser une heure d'affichage (K1, M3), ce
   qui retire le besoin de partir tard pour être à l'heure ; l'objet d'attente de DXGI se signale
   quand la file a de la place (M5). Sur ces chemins, le fil ne dort après le signal que si la
   règle 2 le permet.
2. **La marge du départ est tirée d'un fait lu, jamais d'un nombre de machine.**
   `present.late_start.margin_us = auto` vaut le **retard p99 mesuré du réveil de ce fil**, sur
   `present.predict.window_ms` (calibré au démarrage par `present.wait.calibration_samples`
   attentes hors de l'image, à la période de l'écran, puis tenu en glissant ; **un échantillon de
   retard n'est qu'un retour d'attente à son échéance ou après**, de retard « retour − échéance » :
   un retour avant l'échéance, avancé par le réveil du lien ou d'une autre source (§3.6), n'en est
   pas un et ne compte pas ; la calibration du démarrage se fait le lien en pause), diminué de ce que
   l'attente active retire (ci-dessous). Si « départ − maintenant » est plus petit que cette marge,
   dormir ne gagnerait rien que le retard ne reprenne : **l'image part tout de suite, au signal**.
   Sur la machine de mesure, d'après la mesure du conducteur, c'est le cas attendu sous charge : le
   départ tardif s'y réduit au calage sur le lien d'affichage (règle 1), ce qui ne fait manquer
   aucune image par la faute d'un sommeil.
3. **Là où seul le sommeil existe** (aucun signal lisible : le chemin de repli du minuteur, une
   sortie hors écran), le minuteur de repli du fil donne le signal à la cadence lue, et la même
   règle 2 s'applique : le fil ne dort jusqu'à un départ tardif que si sa précision mesurée le
   permet ; sinon l'image part au signal du minuteur, et `present.status` le dit
   (`late_start: at_signal (imprecise_wait)`). La cadence elle-même reste celle du minuteur, dont
   le retard se lit par les heures d'affichage et se compte (`missed_target`).

Puis le fil lève le drapeau « l'image peut partir » de sa sortie et réveille le conducteur
(`WakeHandle`). Avant, il publie l'heure de ce départ, que le fil des entrées brutes lit pour
caler sa lecture de XInput en repli sous Windows, ou celle de GameInput quand un seuil de réveil
est posé (pas par défaut) ou que sa poignée est déclarée bloquée (§3.9) ; si un outil de fabricant sert (§3.15), c'est lui qui appelle son sommeil (`010-carte-graphique/001-gpu-sommaire-et-validation.md` F31, refusé sur
un worker de frame), et notre attente ne s'ajoute pas. `OutputStage::image_due` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §4) ne
rend une demande d'image que si ce drapeau est levé et que la borne des images en vol le permet ;
**il ne juge pas la nouveauté** : le conducteur la juge, et met l'étage au repos quand il n'y en a
pas (« Le repos de l'étage », ci-dessous). Le conducteur ne dort donc jamais sur un minuteur pour
une image quand un signal de l'écran existe : la précision de son attente ne touche plus le
rythme ; elle ne règle que le départ des pas, que le verrouillage de phase place D avant l'image.

**L'attente précise du fil de présentation** (T-LAT-4, R10), quand la règle 2 la permet. Deux
temps : un sommeil jusqu'à « départ − marge active », puis une attente active jusqu'au départ
(sous Apple, ce sommeil est un `park_timeout` comme les autres : à chaque retour, le fil relit le
puits du lien avant de se rendormir, §3.6). La
marge active vient de la **précision mesurée** de l'attente sur ce fil (retard p99 sur une fenêtre
glissante, comme `ConductorWaiter::precision` de `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 7 ; un retour avancé par
un réveil n'y compte pas, règle 2) :
`present.wait.spin_margin_us` vaut `auto`, qui la prend, **bornée** pour que l'attente active ne
coûte pas plus de `present.wait.spin_budget_permille` d'un cœur à la cadence courante ; hors budget,
la marge active est réduite, le retard qui reste entre dans la marge du départ (règle 2), et
`present.status` le dit. **Pourquoi `auto` reste défendable** face au résultat de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (« aucune
marge active ne suffit » sous charge) : l'attente active n'est jamais la garantie du départ ; elle
ne sert que là où le retard mesuré de ce fil est assez étroit pour qu'une marge dans le budget en
couvre le p99, et sinon la règle 2 fait partir l'image au signal ; sur la machine de mesure, B5
dira laquelle des deux voies `auto` prend. Aucune valeur magique. Par plateforme : table des
chemins, ligne `[precise_wait]`.

**La borne des images en vol** (T-LAT-2, EX-1, Q-1). k = `present.images_in_flight`, 1 ou 2, et
au plus `gpu.images_in_flight_capacity` − 1 (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §9). L'image N + k ne démarre pas tant que
le compteur GPU de l'image N n'est pas atteint : la présentation lit `GpuDevice::completed` dans
`image_due`, et quand il manque, demande au fil de veille de `010-carte-graphique/001-gpu-sommaire-et-validation.md` de réveiller le conducteur à
cette valeur (`arm_wake`) ; **jamais d'attente**. Une synchronisation qui trouve k images en vol
n'est pas perdue : son image part dès la fin de la plus ancienne, une seule fois, sans attendre la
synchronisation suivante (demande 179 : l'image partait une période trop tard, la cadence tombait de
moitié). Quand l'image en vol n'a pas encore été présentée, c'est le fil de présentation qui
réveille le conducteur, son avis traité. Le fil de veille est armé une fois par image attendue,
jamais à chaque regard du conducteur : sa boîte pleine réveillerait aussitôt, et le conducteur
tournerait jusqu'à la fin de l'image. En `auto`, k vaut 1 quand le travail prévu du
processeur et celui de la carte graphique **ensemble** tiennent dans
`present.in_flight.auto_budget_permille` de la période (la règle de DXGI : une image quand les
deux font moins d'une image à eux deux, M5), 2 sinon, avec une hystérésis de
`present.in_flight.hysteresis_ms` (une durée, pas un nombre d'images, pour que la bascule ne
dépende pas de la cadence). Chaque plateforme reçoit aussi k en propre : `preferredFrameLatency`
du lien d'affichage, latence maximale de l'objet d'attente de DXGI, attente de la présentation
N − k sous Vulkan (table des chemins, ligne `[in_flight]` ; offerts par `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20,
L'ancien texte `001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4` (archive) lignes 11 à 13).

**La règle d'`auto`, en détail** (demande 179). Elle est lue une fois par synchronisation, sur le
conducteur, sans horloge à elle.

- **De une à deux.** Une image encore en vol à la synchronisation qui suit la sienne est en retard : elle
  compte pour une. Une image dont le travail connu passe le budget compte pour une aussi.
  À `present.in_flight.auto_late_images` dans `present.in_flight.hysteresis_ms`, k passe à deux.
- **Le travail connu** est celui du processeur, du départ de l'image à son avis « image soumise », plus celui de la carte quand elle le dit. Une carte
  qui ne dit pas son temps est jugée par les images en retard seulement.
- **De deux à une.** Il faut `present.in_flight.hysteresis_ms` entières sans une image en retard,
  ni un travail trop long.
- Deux bascules ne sont jamais plus proches que cette durée.
- **La couche** a, sous `auto`, les images qu'il faut pour deux en vol : une bascule ne refait
  jamais la surface.

État de l'art lu le 2026-12-22 : la bibliothèque de cadence d'Android suit le même principe (une
image en vol quand le processeur et la carte tiennent dans une période, deux sinon).

**Le signal de l'écran, écrit pour les systèmes d'Apple** (précision du 2026-12-28, demande 182).
La surface d'une fenêtre reçoit son lien d'affichage à sa création, sur le fil principal.

- **Le départ.** Chaque signal réveille le fil de présentation, qui lève le
  drapeau de la sortie. `image_due` rend une image par signal. Sans signal, il n'en rend que dans les cas
  écrits ci-dessous (repos, signal manqué, signal perdu).
- **Au repos.** Le conducteur refuse une image faute de neuf : le lien s'arrête, et rien ne réveille
  plus le programme. La sortie offre alors son image à chaque regard du conducteur. L'image neuve part
  donc tout de suite, et le lien repart avec elle.
- **Une image finie avant le signal suivant** attend ce signal. Elle n'est pas perdue.
- **Les réglages du lien** (pause, latence, cadence) tiennent dans un seul mot : le fil principal
  applique toujours l'état voulu le plus récent. Un mot écrit pendant qu'il en applique un autre est
  appliqué aussi. La promesse du §3.6 (aucun réglage perdu) tient donc sans file : un réglage n'est
  jamais refusé faute de place, et `link_setting_retried` n'a rien à compter tant qu'il n'y a pas de file.
- **Signal manqué** : après `present.signal_timeout_periods` périodes, une image part sans lui.
- **L'image vient toujours de la couche**, avec ou sans signal (précision du 2026-12-29). Le lien donne
  l'heure seule. Il reste en place quand le signal manque : rien ne dépend alors du fil principal.
  Avant, l'image de secours était prise à une couche liée au lien de Metal, et le programme s'arrêtait
  (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, demande 2, dit la règle, les sources et la forme écartée).
- **Signal perdu**, après `present.signal_fallback_after` manques de suite : la minuterie prend la
  sortie. Le premier signal qui revient reprend la sortie ; un changement de taille ne la rend pas au
  lien avant lui.
- **Lien refait** : à chaque signal perdu, le fil de présentation demande une fois un lien neuf. Il en
  demande un autre quand la fenêtre revient à la vue, son signal toujours perdu. Un écran qui a dormi, ou
  qu'on a rebranché, peut laisser l'ancien lien muet. La demande passe par le mot des réglages du lien.
  Rien ne la répète en boucle. Essai `a_link_its_display_left_is_made_anew`.
- **Fenêtre cachée** : le système n'appelle pas le lien d'une vue cachée. La sortie d'une fenêtre cachée
  ne présente pas. L'éditeur dessine une fenêtre avant de la montrer : cette image part sans signal.
  L'éditeur refait aussi le lien d'une fenêtre qui revient à la vue, et celui d'une fenêtre qui change
  d'écran. Un écran débranché déplace ses fenêtres sans les cacher. Un lien neuf refusé laisse l'ancien en
  place : le journal le dit, l'éditeur continue.
- **Surface chez le fil principal** : le fil de présentation ne lit plus le lien. Il dort alors comme au
  repos.
- **`present.status`** dit `clock`, `clock_reason`, `link_refusal`, `link_setting_refused` et
  `signal_missed`.

Restent à écrire dans `presentation-L2` : le départ tardif (l'image part au signal, comme la règle 2 le
permet), le limiteur, l'image d'une heure donnée et son état `dated`. Aucun de ces points n'est retiré. Les
signaux de Windows, de Linux et d'Android attendent les surfaces de ces systèmes : aucune
réalisation n'en fait encore.

**Les fenêtres d'un appareil partagent ses images en vol** (demande 195). Chaque fenêtre reçoit une
part égale de `gpu.images_in_flight_capacity` − 1, et au moins une image. Une fenêtre cachée dont
`present.occluded_policy` arrête les images ne prend pas de part. Avec trois régions, une
fenêtre seule va jusqu'à deux images en vol, deux fenêtres en gardent une chacune. Au-delà de
`gpu.images_in_flight_capacity` − 1 fenêtres, elles prennent leur tour (précision du 2026-12-28) :
toutes les sorties d'un appareil comptent aussi leurs images dans un même compte, qui ne passe jamais
`gpu.images_in_flight_capacity` − 1. Une image qui le trouve plein attend la fin d'une autre, comme
sous sa propre borne. Aucune image ne se perd faute de région.

**La borne compte aussi les avis non traités.** Une image soumise mais pas encore présentée par
le fil de présentation (son avis « image soumise » est encore dans l'anneau du fil) compte parmi
les k images en vol : `image_due` ne rend une image que si les avis en attente sont moins de k.
L'anneau des avis a `gpu.images_in_flight_capacity` places, au moins k + 1 : **il ne peut pas
être plein** par construction, même quand le fil de présentation prend du retard (deux
acquisitions bornées de suite) ; le retard du fil arrête le départ d'images neuves au lieu de
remplir l'anneau. Si `image_submitted` échouait malgré tout (un défaut), l'image n'est pas
présentée, se compte `Lost(NoticeRingFull)` et se dit ; l'essai
`notice_ring_never_fills_when_present_thread_lags` le vérifie.

**Le retard par défaut, en images** (EX-1), mode `fifo_paced`, entrée lue au début de l'image :

| Images en vol | Du début de l'image (lecture de l'entrée) à l'affichage |
|---------------|----------------------------------------------------------|
| 1 | le travail prévu plus la marge : **moins d'une période** quand le travail tient (le départ est calculé pour cela) |
| 2 | au plus deux périodes |

**Le limiteur** (`present.cap_hz`, vide par défaut). Il ne dort pas : il **choisit la cadence
visée**, que le signal de l'écran rythme ensuite.

- **Écran à cadence fixe** : la cadence visée est la cadence de l'écran divisée par l'entier m le
  plus petit qui la ramène sous le plafond (« pas de rendu entier du taux de l'écran », DEC-158) :
  aucune image ne bat contre la synchronisation (CL-2, LAT-R6) ; m se lit dans `present.status`.
- **Écran à fréquence variable** : la cadence visée est le plus petit du plafond et du haut de la
  plage **moins une marge** (T-LAT-11) : `present.vrr.cap_margin_us` vaut `auto`, qui prend le
  retard p99 mesuré des présentations sur leur heure visée, pour que l'image n'arrive jamais
  au-delà du haut de la plage, où la file du pilote ajouterait de la latence. Le pilote ne vise jamais sous le bas de la plage ; si le travail l'y pousse, l'écran
  répète l'image comme il le fait de lui-même, et cela se compte.
- **`follow_sim`** (T-CPU-21) : sur un écran à fréquence variable, quand `may_follow_sim` est vrai,
  le mode `auto` de `002-boucle-d-image/001-frame-sommaire-et-validation.md` peut faire partir l'image dès que le pas est publié. Le défaut de ce
  cas se décide **par la mesure** (TM-P1, §13.2), sur B7 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (`bench/frame-pipeline`,
  « allure ») et `bench/pacing` : d'ici là, `auto` le prend quand l'horloge le permet, comme
  `002-boucle-d-image/001-frame-sommaire-et-validation.md` l'écrit.

**Quand une image manque** (ce que voit le joueur). Une image qui ne finit pas avant son échéance
s'affiche à la synchronisation suivante : sur un écran fixe, l'image précédente reste une période
de plus (une saccade d'une période, comptée `missed_target`, avec son retard) ; sur un écran à
fréquence variable, l'écran attend jusqu'au haut de son intervalle, puis répète. Le pilote **ne
rattrape jamais** par deux images pour une même échéance : il repart sur l'échéance suivante ; la
simulation n'en est pas touchée (elle n'attend jamais le rendu) ; D suit la mesure (`002-boucle-d-image/001-frame-sommaire-et-validation.md`
§3.9). Des manques répétés font passer `auto` à deux images en vol, par l'hystérésis.

**Ce que coûte une bascule d'`auto`, et son suivi.** Passer de une à deux images en vol (ou
l'inverse) règle k sur chaque plateforme (§3.12, « La borne des images en vol ») ; sous Apple,
c'est la latence du lien d'affichage, réglée par `DisplayLinkControl::set_latency` (1 ou 2 images,
`APPLE_LINK_LATENCY_FRAMES`) sur le fil principal, **sans prêt de la surface et sans image perdue**
(`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1) ; la nouvelle latence prend effet à la mise à jour suivante du lien. Coût : une
demande au fil principal par bascule, au plus deux par seconde (`present.in_flight.hysteresis_ms`),
rien par image. **Suivi** : `bench/pacing` (C-6) relève les intervalles affichés autour de chaque
événement `present.in_flight_changed`, et une saccade qui suivrait une bascule se voit et se compte
à part (`present.in_flight_switch_slips`).

**Ce qui compte comme « quelque chose de neuf à montrer »**, et **une seule route pour la
demande d'image du système**. **Ce qui est neuf se décide au conducteur, à un seul endroit**
(`002-boucle-d-image` A22.2, à partir du critère de `conductor/cycle.rs`) : une demande
(`redraw`), une piste montrée éveillée, un instant affiché qui n'a pas rejoint le dernier pas
publié **qui a changé quelque chose** (`002-boucle-d-image` A22.10 (b) : une piste éveillée qui
ne change rien de publié ne fait plus dessiner), une entrée pour l'image, une activité de sortie tenue
(`OutputActivity`). `image_due` de `PresentStage` ne juge pas la nouveauté : **tant que son signal
tourne**, il rend une demande d'image à **chaque** rafraîchissement que l'écran et la borne des images
en vol permettent, et le conducteur ne la lance que s'il y a du neuf (l'ancien texte `010-les-retouches-demandees-par-la-conformite-du-controle` (archive)) ; au premier refus
faute de neuf, le conducteur met l'étage au repos et le signal s'arrête (« Le repos de l'étage »,
ci-dessous, l'ancien texte `011-les-retouches-de-la-seconde-conformite-du-controle-des-specs` (archive)). Un jeu à 120 pas par seconde sur un écran à 240 Hz dessine donc à 240. La route est **celle de `002-boucle-d-image/001-frame-sommaire-et-validation.md`**, écrite par son `002-boucle-d-image` A13.91 (la
demande de ce design, tenue ; lot `frame-demande-image`), et aucune autre :

1. **Qui demande, et par quel appel.** `002-boucle-d-image/001-frame-sommaire-et-validation.md` tient la table des demandes (`ImageRequests` :
   un mot de résumé et une case par étage de sortie, réservées à `add_output_stage`) et donne une
   poignée `ImageRequestHandle` (`Send + Sync`, clonable, possession partagée d'infrastructure,
   prise hors de l'image par `FrameConductor::image_requests`, à l'installation) aux modules qui
   demandent. **Qui la tient** : le module `window` (pour ses demandes du fil principal), et chaque
   fil de présentation, qui en reçoit une copie à sa création (pour une surface recréée) ; le
   module `gpu` tient la sienne (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8). **Quand elle manque** (un hôte sans boucle, un
   essai) : rien n'est demandé, et l'image vient au pas neuf suivant, comme `010-carte-graphique/001-gpu-sommaire-et-validation.md` le dit pour
   la sienne :
   - **la fenêtre** (ce design) : `request(stage)` pour **son** étage (`stage` : l'`OutputId` que
     rend `add_output_stage`), depuis le fil principal (une
     exposition après une occultation, un changement de taille ou d'échelle, un changement d'écran)
     ou depuis le fil de présentation (une surface recréée) ;
   - **la carte graphique** (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 11, et `002-boucle-d-image` A3, ligne 5) :
     `ImageRequestHandle::request_all()`, appelée par `gpu-L3` depuis le point de service qui a
     rendu prête une ressource, **au plus une fois par point de service** ;
   - **la présentation elle-même** (l'ancien texte `010-les-retouches-demandees-par-la-conformite-du-controle` (archive)) : `request(stage)` à chaque changement de
     cadence (`frame.cadence_changed`), d'espace de couleur ou de réserve de luminosité HDR, et
     quand un réglage de portée `output` change ;
   - `frame.output.redraw` (`on_demand` par défaut pour tout hôte, éditeur et jeu, `002-boucle-d-image/001-frame-sommaire-et-validation.md`
     L'ancien texte `022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design` (archive)) se relit dans `image_done` (les copies de ses réglages) ; il ne passe pas par
     cette route.
2. **Comment elle arrive à l'étage.** Chaque appel lève la case (ou toutes, pour `request_all`) et
   le mot de résumé, puis réveille le conducteur (`WakeHandle`). Le conducteur lit **le mot de
   résumé, une lecture atomique par cycle** (aucune par étage ni par image quand personne ne
   demande) ; s'il est levé, il le baisse, puis appelle `system_image_requested()` une fois sur
   chaque étage dont la case est levée, avant `image_due`.
3. **Ce que fait `PresentStage`.** `system_image_requested()` lève un booléen à lui (`&mut self`,
   aucune atomique) ; le `redraw` de ses copies de réglages fait de même ; `image_due` rend alors
   une demande d'image avec `redraw` vrai (le champ que `ImageRequest` porte déjà), et baisse le
   booléen. **Au plus une image par étage entre deux images**, quelles que soient la source et le
   nombre de demandes arrivées entre-temps ; et, du côté de la carte, au plus une demande par point
   de service : les deux règles tiennent ensemble, la seconde ne fait jamais plus d'une image par
   étage. Une demande arrivée pendant une recréation ou un prêt de la surface se fond dans la même
   image. Au repos, une demande non datée, comme tout neuf, fait sortir l'étage du repos par le
   conducteur (`rest(false)`), qui relance le signal de l'écran ; une demande datée
   (`system_image_requested_at`) est servie à son heure, sans sortir l'étage du repos (« Le repos de
   l'étage », ci-dessous).

Coût : rien quand personne ne demande, sauf la lecture du mot de résumé par cycle du conducteur ;
par demande, une écriture atomique, un réveil, un appel par étage visé. Essai
`system_image_requests_coalesce_into_one_image` (trois sources, dont `request_all`, entre deux
images : une seule image par étage).

**Quand rien ne change** (D16, Q-9, C-5). Sans neuf, le conducteur ne lance aucune image : aucune
préparation, aucune soumission, aucune présentation ; sous FIFO l'écran garde la dernière image,
sous fréquence variable il attend. Au premier refus, il met l'étage **au repos**, le signal s'arrête,
et `image_due` ne rend plus rien, faute de signal (« Le repos de l'étage », ci-dessous). Une fenêtre
occultée, réduite ou cachée n'a aucune image due (`present.occluded_policy = pause`) ; tout hôte, jeu
compris, redessine à la demande par défaut (`frame.output.redraw = on_demand`, `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 8
et l'ancien texte `022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design` (archive)). Le fil de présentation, lui, ne se réveille alors que sur ses signaux : le lien
d'affichage et le chorégraphe sont **mis en pause** quand l'étage est au repos ou la fenêtre occultée
(A3 : `isPaused`, par `DisplayLinkControl::set_paused` sur le fil principal, sans prêt de la surface,
§3.6 ; D1 : on ne poste pas de rappel), pour qu'une scène immobile ne réveille personne. Ce qui se
réveille encore au repos, et pourquoi, est la table « Les réveils au repos » du §6 ; tout le reste dort.

**Le repos de l'étage : qui l'y met, qui l'en sort, par quel signal** (l'ancien texte `011-les-retouches-de-la-seconde-conformite-du-controle-des-specs` (archive) ; la part du
conducteur est `002-boucle-d-image` A22.10 (a)).
1. **Le conducteur décide seul.** Il juge le neuf ; quand il refuse faute de neuf une image que
   `image_due` rendait due, il appelle une fois `PresentStage::rest(true)` ; au premier neuf qu'il voit
   pour un étage au repos (un pas publié qui a changé quelque chose pour une piste montrée, une entrée
   pour l'image, une demande non datée, une activité tenue), il appelle `rest(false)`. Tout neuf passe
   par lui : ce qui naît sur un autre fil arrive par la route de la demande (ci-dessus), qui le
   réveille ; ce qui naît chez lui (un pas publié après qu'une entrée ou une échéance a réveillé la
   piste) y est vu au cycle même. L'étage n'a donc jamais à deviner un neuf qui ne serait pas une
   demande.
2. **L'étage tient un état voulu, une seule écriture à la fois.** `PresentStage` (sur le fil du
   conducteur) écrit dans le **mot d'état** de sa sortie, atomique : au repos ou non, et l'heure
   datée attendue la plus proche ; puis réveille le fil de présentation (`unpark`). Le fil relit le mot
   après chaque retour d'attente. L'état du signal en découle : `running` si l'étage n'est pas au repos
   et la fenêtre visible ; `dated` si l'étage est au repos avec une heure attendue ; `paused` sinon.
   **À `rest(true)`, l'étage baisse aussi le drapeau « l'image peut partir »** de sa sortie, et le
   fil, à sa relecture du mot, oublie la dernière mise à jour du signal reçue (sous Apple, celle du
   lien d'affichage ; ailleurs, l'échéance qu'il visait) : la première image après le repos attend
   le signal repris et un départ calculé sur lui, jamais un drapeau levé avant la pause ni une heure
   du lien d'avant ; **une heure datée tenue n'est jamais retirée par `rest(true)`** : l'étage la
   garde, et son signal reste en `dated` (`002-boucle-d-image` A22.13) (précision 12, point 23 ; `002-boucle-d-image` A22.10 (a) ; essai
   `first_image_after_rest_within_one_period`, qui pose un drapeau levé juste avant la pause et
   vérifie que la première image part sur le signal repris). **Ce que le code fait aujourd'hui sous
   Apple** (précision du 2026-12-29, demande 182) : la première image part sans attendre le signal
   repris, donc plus tôt. Son heure visée est maintenant plus une période, jamais une heure d'avant la
   pause.
3. **Le fil applique, le fil principal pose.** En `running`, le fil lève le drapeau de départ à chaque
   signal, comme avant. En `dated`, le signal tourne, mais le fil ne lève le drapeau et ne réveille le
   conducteur qu'au rafraîchissement dû (ci-dessous) : pendant une vidéo, seul le fil de présentation
   se réveille à chaque rafraîchissement, le conducteur seulement aux images dues. En `paused`, le fil
   arrête son signal (sous Apple, une demande au fil principal, qui pose `set_paused` ; ailleurs, il
   n'arme plus son attente du rafraîchissement) et se gare **sans délai**, jusqu'à un `unpark`. Sous
   Apple, le fil principal ne reçoit pas des bascules : il lit, au moment d'appliquer, **le mot d'état
   le plus récent** et pose ce qu'il dit.
4. **Aucun réveil perdu, aucun neuf figé.** Les décisions viennent toutes du conducteur, dans l'ordre
   de ses cycles ; le mot garde la dernière ; le fil est réveillé après chaque écriture et relit après
   chaque retour ; le fil principal applique l'état le plus récent. Un neuf qui arrive pendant que la
   pause se pose fait écrire « pas au repos » et demander une application de plus : la pause posée en
   retard est défaite à cette application ; l'image part au rafraîchissement qui suit la reprise.
5. **Coût.** Au repos : rien (le conducteur dort, le fil est garé sans délai, le lien en pause).
   À chaque passage : un appel, une écriture atomique, un `unpark`, et sous Apple une demande au fil
   principal. La reprise réelle passe par le fil principal puis par le prochain rappel du lien : son
   délai est `[à vérifier : B6, « première image après repos »]` (`002-boucle-d-image` A22.4).

**L'image d'une heure donnée** (`002-boucle-d-image` A22.10 (c) ; une vidéo, un curseur qui
clignote). `PresentStage::system_image_requested_at(display_at)` garde l'heure la plus proche, dans son
état et dans le mot d'état. Le rafraîchissement dû est **le premier dont l'heure d'affichage visée V
vérifie V ≥ display_at − la moitié de la période** : `image_due` y rend une demande avec `redraw`, et
l'heure est consommée ; l'erreur est d'au plus une demi-période, et l'image ne part qu'une fois. Le
producteur repose l'heure de sa prochaine image à chaque image qu'il prépare ; aucune file ici.
Essai `video_frames_shown_at_their_display_time` (§12).

**La résolution dynamique et la boucle de mesure** (EX-8). Ce design ne règle aucune résolution ;
il publie, pour chaque image, son temps GPU **et** l'image à laquelle il appartient, avec son
retard en images : la boucle de P3 connaît donc le retard de sa mesure et n'oscille pas faute de
le savoir.

### 3.13 La présentation

**La boucle du fil de présentation**, une par sortie qui a une surface :

1. attendre, borné, l'un de : le signal de l'écran, l'avis « image N soumise », une demande
   (recréer, détruire, changer de mode), l'arrêt ; sous Apple, par l'entrelacement « regarder puis
   dormir » du §3.6 (`link_update`, les autres sources, `park_timeout`), chaque écrivain faisant
   `unpark` après son écriture ;
2. sur le signal de l'écran : mettre à jour l'horloge (§3.12), calculer le départ, attendre
   précisément s'il le faut, lever le drapeau et réveiller le conducteur ;
3. sur « image N soumise » (un avis poussé par un nœud exclusif placé après `SubmitTask` dans le
   lot d'image, qui ne fait que pousser un enregistrement de taille fixe dans l'anneau du fil et
   le réveiller) : prendre l'image de la chaîne (acquisition bornée, ou, sous Metal, l'image que
   `link_update` a tenue, rendue par `acquire` sans attente), appeler
   `GpuSurface::present(output, image, compose, target)` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §4), avec l'heure visée là où
   le chemin la porte, et **jamais tant qu'un lien sert la surface** : `target` est alors vide,
   toujours, quelle que soit l'origine de l'image, lien en pause compris. La règle est celle de
   `010-carte-graphique/001-gpu-sommaire-et-validation.md` (§3.20 demande 2, « Jamais une présentation à une heure tant qu'un lien sert la
   surface » ; P158 ; l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive), ligne 2), d'après la fiche d'Apple lue le 2026-11-28 (A6 :
   une présentation qui vise une heure, employée avec le lien, provoque une assertion) ; la
   frontière la garde : `present` refuse avant l'appel natif, par
   `gpu.surface.target_time_with_link`, et **tient l'image**. **Ce que fait ce design si elle
   refuse** (un défaut de ce design, jamais un chemin) : le refus est compté
   (`target_time_refused`, dans `present.status`) et écrit au journal au niveau `error`, puis
   l'image tenue est présentée tout de suite par un second appel, sans heure, dans le même tour :
   aucune image perdue, une saccade au plus. Une image d'une autre surface ou d'une chaîne
   recréée est refusée par `gpu.stale_handle` (une génération qui ne correspond pas, `010-carte-graphique/001-gpu-sommaire-et-validation.md`
   L'ancien texte `005-le-contrat-des-modules-repris` (archive), ligne 11) : la possession ne le permet pas ici, c'est donc un défaut, compté
   `Lost(RejectedByApi)` et écrit au journal au niveau `error`. Essai de ce côté :
   `present_passes_no_target_time_while_a_link_serves` ; celui de la frontière,
   `display_link_image_is_never_presented_at_a_time`, est à `metal-pont-L1` ; écrire les marqueurs ;
   lire les heures d'affichage et les comptes de la surface ;
4. sur une demande de recréation : recréer hors de l'image (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20) ; sur « détruire » :
   détruire la surface (sous Apple, la prêter sans retour au fil principal, qui la détruit, §3.6),
   rendre son porteur de fenêtre, confirmer au fil principal (§3.7).

Les fronts entre ces étapes sont des mots atomiques et un anneau à un écrivain par source ;
aucune n'alloue ; aucun verrou.

**Le mode, choisi par capacité** (T-LAT-1 amendé par DEC-158, EX-4). `present.mode = auto` prend,
dans cet ordre, le premier que la surface porte :

| Mode | Ce qu'il est | Pris par `auto` quand |
|------|--------------|-----------------------|
| `fifo_paced` | synchronisation verticale vraie, rythmée par **notre** pilote sur le signal réel de l'écran, avec l'heure visée là où l'API la prend, jamais tant qu'un lien d'affichage de Metal sert la surface (A6, `gpu.surface.target_time_with_link`) (Vulkan : FIFO « le plus récent prêt » quand l'heure visée sert, K4) | un signal de l'écran est lisible (table des chemins, ligne `[clock]`) : **le défaut** |
| `mailbox` | la plus récente image remplace la précédente, sans déchirure | aucun signal lisible et l'API l'offre : **repli visible** (`present.status` dit pourquoi) |
| `fifo` | synchronisation verticale, rythmée par le minuteur de repli | ni signal ni `mailbox` |
| `immediate` | sans synchronisation, avec déchirure | **seulement s'il est choisi**, ou exigé par la fréquence variable sous Windows (M5 : intervalle 0 et déchirure permise, l'écran à fréquence variable ne déchire pas dans sa plage) |

Le mode **effectif** et sa raison se lisent par `present.status` ; un changement de mode n'est
jamais silencieux (événement `present.mode_changed`, avec la raison ; CL-12, LAT-R13 : aucun état
du jeu ne force un mode). Sous Vulkan, un changement de mode se fait sans recréer la chaîne là
où la maintenance des chaînes est lue (K3), sinon par une recréation hors de l'image.

**L'acquisition et les trois chemins de `010-carte-graphique/001-gpu-sommaire-et-validation.md`.** L'image de la chaîne se prend **au dernier
moment**, sur le fil de présentation, après la soumission du rendu de l'image dans l'image de
sortie du moteur. Chemin par défaut : `compose` dès qu'une passe finale existe, `copy` pour le
premier aperçu (sans shader, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20) ; `direct` n'est pris que si on le force
(`gpu.surface.final_copy`), parce qu'il acquiert l'image **avant** le rendu, à l'opposé de « au
dernier moment ». Sous Metal, deux voies, choisies par `present.path.force[metal_drawable]` :
(**depuis le 2026-12-29, demande 182, seule la seconde existe : le lien ne sert que de signal**)
l'image **donnée par le lien d'affichage** (A3 : `CAMetalDisplayLink.Update.drawable`), voie
principale ; une image donnée et non présentée est **tenue** par la surface et reprise à la mise
à jour suivante (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, demande 2 acceptée ; ce que Metal en ferait autrement n'est pas
vérifié, P157, lot `metal-L1`) ; sinon le lien ne sert que de signal et l'image s'acquiert,
bornée (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20). **Dans les deux voies, aucune heure visée** : le lien sert la surface
(la même règle que la ligne `[target_time]` du §3.5 et le pas 3 ci-dessus ; A6, `010-carte-graphique/001-gpu-sommaire-et-validation.md` P158).

**Toutes les attentes, et leur borne** (EX-5, Q-7, LAT-R7). Chaque borne est un réglage dérivé
de la période de l'écran lue, jamais une durée en dur :

| Attente | Fil | Borne | Au-delà |
|---------|-----|-------|---------|
| le signal de l'écran | présentation | `present.signal_timeout_periods` périodes | l'image part sur le minuteur de repli ; compté (`signal_missed`) ; après `present.signal_fallback_after` manques de suite, la sortie passe au chemin de repli, visible (`present.mode_changed`), et y retourne quand le signal revient |
| l'acquisition (Metal ; Vulkan à délai nul ; DXGI déjà prête) | présentation | `present.acquire_timeout_periods` périodes ; **sous Metal, ce délai est ignoré** (Metal n'en laisse donner aucun) : la borne est celle de la couche, une seconde (`allowsNextDrawableTimeout`), mesurée et comptée par la frontière, dite par `gpu.surface.list` ; avec un lien qui donne l'image (voie principale), `acquire` rend l'image tenue sans attendre ; sur la voie « le lien ne sert que de signal », l'acquisition attend au plus la borne de la couche (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 8) | l'image n'est pas présentée : comptée `skipped` (raison `acquire_timeout`) ; l'image de sortie suivante la remplace ; rien n'est tenu par la présentation (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20) |
| la fin d'une présentation N − k (Vulkan) | présentation | `present.present_wait_timeout_periods` périodes | comptée (`present_wait_overrun`) ; l'heure d'affichage de N − k est dite estimée ; un manque répété marque la surface « peut-être occultée » (Wayland ne le dit pas, W5) |
| l'attente précise du départ | présentation | au plus jusqu'au départ, une période au plus ; sous Apple, chaque retour de son `park_timeout` relit le puits du lien (§3.6) | — |
| la destruction de la surface avant de rendre la main au système | principal | aucune coupure (§3.7) ; avertissement à `window.surface_release_warn_ms` | dit (`window.surface_release_slow`) |
| la création d'une surface sur une fenêtre dont l'ancienne surface n'est pas encore remise ou pas encore détruite (toutes les plateformes ; §3.7, « Jamais deux surfaces sur une fenêtre ») | présentation (le fil neuf) | réveillé par celui qui rend la case « aucune surface » ; filet : `park_timeout` jusqu'à `window.surface_release_warn_ms`, puis l'avertissement, et l'attente reprend sans coupure ; le jeton d'arrêt du fil neuf l'en sort ; aucune reprise consommée | dit (`window.surface_release_slow`) ; sous Apple, le fil neuf attend de même ; le fil principal n'attend rien |
| l'arrêt de `present` | lot de service (S3, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | **aucune attente** : il lève les jetons d'arrêt et rend la main (§3.7) | — ; sous iOS, à l'arrêt du moteur, le rappel de sortie, sur le fil principal, attend les tours bornés des fils de présentation, avec le même avertissement |
| l'événement suivant de gilrs | manettes | `input.pad.idle_wait_ms` | rien : le fil relit son jeton d'arrêt et reprend |
| l'appel de présentation lui-même (`present` de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) | présentation | aucune borne à nous : un appel du système ; sous le FIFO de Mesa, il peut bloquer (non vérifié, §13.2) ; aucune page lue ne borne sa durée | **non borné, compté et dit** : sa durée est dans les marqueurs (appel de présentation, début et fin) ; au-delà d'une période, compté (`present.present_call_slow`) et dit par `present.wait_overrun` ; il n'arrête aucun fil de l'image |
| le travail de GameInput (Windows ; l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) : `Dispatch`, puis le parcours des lectures neuves | entrées brutes | une tranche de `Dispatch` par passage, visée `input.gameinput.dispatch_quota_us`, sans garantie (GI12) ; s'il reste du travail, la boucle repasse sans attendre (`Rearm::Again`), après avoir lu ses messages avec un délai nul : aucune attente entre deux tranches, et les messages jamais plus d'une tranche en retard (§3.9) ; le parcours lit au plus les lectures arrivées (une demi-seconde par appareil, GI7) | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| la lecture de XInput (Windows, en repli) | entrées brutes | aucune borne à nous : un appel du système sans délai ; la documentation lue n'en dit pas la durée | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| le sommeil de l'outil du fabricant | présentation | celle de l'outil (`010-carte-graphique/001-gpu-sommaire-et-validation.md` F31) ; il remplace notre attente, il ne s'y ajoute pas | dit par `vendor_latency.status` |
| le prêt de la surface au fil principal (Apple : création, taille, échelle, destruction) | présentation | **aucune attente** : le fil reprend sa boucle bornée ; l'avis de l'image soumise reste dans l'anneau, et l'image part au retour de la surface (§3.6) | compté (`present.loan_delayed`) ; une taille changée sur le chemin `copy` : `Lost(Recreating)` |

**Les images perdues, comptées par raison** (EX-15, LAT-R16, T-LAT-15), par sortie : images
**rendues** (lancées par le conducteur), **présentées**, **affichées** (heure rapportée), et pour
celles qui ne l'ont pas été : sautée faute de réserve (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10), acquisition expirée,
fenêtre occultée, surface en recréation (et, sur le chemin `copy`, une image rendue à l'ancienne taille), avis non reçu (un
défaut, ci-dessus), refusée par l'API (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20), remplacée sans être
montrée (MAILBOX, ou attente de présentation de Vulkan qui le dit, K2), affichée après son heure
(`missed_target`, avec le retard). Aucune image n'est rendue « dans le vide » comme dans le moteur
étudié (CL-15) : une image qui ne peut pas être présentée n'est pas rendue (sautée au début, faute
d'image à venir) ou l'est et se compte.

**Une présentation refusée se refait ; une image perdue se redemande** (demande 189, demande 197). Un refus par
`gpu.queue_busy` laisse son image à la surface : le fil de présentation l'acquiert de nouveau et refait
`present`, pendant `present.queue_retry_periods` périodes au plus. Il dort un court instant entre deux
essais, sans attendre un verrou. Passé cette borne, l'image est perdue et comptée. Une image perdue sur
ce fil (acquisition expirée, refus de l'API, surface en recréation, avis sans place) en demande une
autre à l'étage de sa fenêtre, qui la dessine à son rafraîchissement suivant, au repos aussi ; une
fenêtre au repos ne garde donc jamais l'ancien contenu. Une fenêtre cachée n'en dessine aucune avant
son retour. Une surface refaite ou reconfigurée (taille, format, images de sa couche) ne montre rien :
elle demande aussi une image. Une image demandée par l'étage et refusée par l'ordonnanceur reste
demandée.

**Des pertes sans fin s'espacent.** Quand les pertes de suite durent `present.rest_wake_ms`, le fil ne
demande plus qu'une image par durée égale. La première image présentée rend le rythme normal. Une
carte qui refuse tout ne fait donc pas dessiner une scène au repos à chaque rafraîchissement.

**L'occultation.** winit la signale sous macOS et iOS (W5), et la boucle lit sous macOS l'état de départ (§3.7) ; sous Windows, la réduction donne une
taille nulle (non vérifié, §3.7), l'horloge du compositeur rend « occultée » quand l'écran est éteint
(M4), et le statut d'une présentation de DXGI peut le dire (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, demande 3 acceptée, non vérifié) ;
sous Wayland, rien ne la dit :
les attentes de présentation dépassées la font soupçonner ; sous Android, la surface est retirée
(§3.7). Une sortie occultée n'a aucune image due ; elle reprend au premier signal de l'écran
après le retour.

**Les profils de sortie HDR** (T-LAT-12, R7, part de P2). Quatre profils : `sdr`,
`extended_linear` (scRGB sous Windows, EDR sous Apple : flottants de 16 bits, linéaires),
`hdr10_pq` (BT.2020, PQ, 10 bits), `hlg`. `present.hdr.profile = auto` prend le profil que
**l'écran de la fenêtre** porte et que le système a allumé (macOS : marge EDR courante au-dessus
de 1, A1 ; Windows : espace de couleur avancé de la sortie, par `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; Vulkan : espaces de la
chaîne), **et que la surface sait donner**, sinon `sdr`, dit. Sous Apple, la couche porte un espace
de couleur (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 14) : sRGB, Display P3 et sRGB étendu sous macOS ; sRGB
linéaire étendu, PQ et HLG par la lecture de leur nom (P191), et les six sous iOS ; d'ici le lot qui
code la lecture de P191 (`metal-pont-L1`, seconde partie), les métadonnées HDR10 et HLG sont refusées (`gpu.path_blocked`, P112) : `auto` ne prend
alors ni `hdr10_pq` ni `hlg` sous Apple, et `present.path.list` dit pourquoi ; le profil `sdr` y
pose sRGB, que le système convertit pour l'écran, et non plus une couche sans gestion des couleurs. Le profil se relit à chaque changement d'écran ou de marge, et la
surface se reconfigure hors de l'image (`configure`, et `set_hdr_metadata` pour les
métadonnées HDR, `010-carte-graphique/001-gpu-sommaire-et-validation.md` F21), sans redémarrer. Le **blanc de papier**
(`present.hdr.paper_white_nits`) vaut la valeur du système quand elle se lit, sinon 203 cd/m²,
le blanc de référence de BT.2408 (H1), et se règle par le joueur ; l'**écran de calibration** que
DEC-158 et T-LAT-12 demandent (une mire où le joueur choisit son blanc) est une interface, portée
par `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (P3b, demande au §13.6) : il écrit ce même réglage par
`setting.user.set`, et ce design n'a rien d'autre à offrir pour lui. **Le contrat de la passe
finale** (chemin `compose`), que `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` compile et `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (P3c)
remplit : elle lit l'image de sortie en lumière linéaire, en flottants ; elle reçoit le profil, le
pic lu de l'écran et le blanc de papier ; elle applique la tonalité, le passage de gamut et la
fonction de transfert du profil, puis compose l'interface au blanc de papier ; toutes ses
variantes (une par profil) sont compilées au chargement (C-3). En P2, le premier aperçu passe par
`copy` en SDR ; le chemin `extended_linear` est vérifié à l'écran de la machine de mesure par
`examples/p2-fenetre` dès que la passe existe.

**La barrière de présentation d'une grappe** (T-PV-4, T-PV-5) : écrite comme capacité, bloquée et
visible sans le matériel ; son usage est à P9c.

