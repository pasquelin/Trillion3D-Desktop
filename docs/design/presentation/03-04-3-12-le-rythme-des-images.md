# presentation — 3.12 Le rythme des images … 3.20 L'interface qu'une console remplit (DEC-148 point 4)
Index : [presentation.md](../presentation.md)

### 3.12 Le rythme des images

**L'horloge de présentation, par fenêtre** (`PacingClock`, qui réalise `PresentationClock` de
`frame.md` §4). Elle tient, pour la sortie de sa fenêtre :

| Ce que demande `frame.md` | Ce que rend `PacingClock` | D'où |
|---------------------------|---------------------------|------|
| `cadence()` : cadence nominale et plage variable | la cadence de l'écran de la fenêtre (§3.8), ou la cadence du limiteur si elle est plus basse ; la plage quand la fréquence variable est active | §3.8, limiteur ci-dessous |
| `next_target()` : l'heure d'affichage visée de l'image suivante | l'heure que donne le signal de l'écran (lien d'affichage : heure d'affichage estimée, A3, lue par `GpuSurface::link_update` dans `LinkUpdate::target_display`, §3.6 ; chorégraphe : heure attendue de la chronologie choisie, D1 ; `present_timing` : l'heure que nous visons, K1 ; DXGI : la dernière synchronisation lue plus le nombre de périodes, M5) ; sur le chemin de repli, la précédente plus la période | table des chemins, ligne `[clock]` |
| `last_gpu_end()` | la fin GPU de la dernière image, sur l'horloge étalonnée (`gpu.md` §3.21) | `gpu.md` |
| `last_presented()` | la dernière heure d'affichage rapportée, avec l'image qu'elle concerne | `gpu.md` §3.20 (`presented_times`) ; sous Metal, une heure d'affichage n'est connue qu'après qu'une image gardée l'a reçue, et elle est lue à `acquire`, `link_update` ou `present` : `presented_times()` rend l'historique déjà écrit, sans appel natif (`gpu.md` P149) ; avec `gpu.metal.presented_times = estimate`, les heures sont dites `Estimated` |
| `frame_generation()` | faux en P2 (la génération d'images arrive en P3, T-RND-11) | — |
| `may_follow_sim()` | vrai quand la fréquence variable est active et que le mode le permet (§3.13) | ci-dessous |

Un changement de cadence ou d'écran fait émettre `frame.cadence_changed` par le conducteur au
cycle suivant (`frame.md` §3.9).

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
millisecondes, tenu dans un histogramme fixe comme D dans `frame.md` §3.9 (temps constant, aucune
allocation), et m la marge du départ, `present.late_start.margin_us`.

**Le départ ne dépend pas d'un sommeil imprécis.** `frame.md` §3.5 a mesuré, sur la machine de
mesure et pour le conducteur, un retard de réveil d'environ un quart de l'attente (4,0 ms au p99 à
120 Hz) et, sous charge, un p99 de 9 à 24 ms qu'aucune marge active ne ramène. Le fil de
présentation n'est pas mesuré (B5), mais rien ne permet de supposer qu'il ferait mieux. D'où trois
règles :

1. **Là où la plateforme donne une échéance, le système réveille lui-même au bon moment.** Le
   signal de l'écran **est** le réveil : le système appelle le délégué du lien quand l'image doit
   partir pour l'heure visée (A3 : `targetTimestamp`, échéance de rendu), le délégué réveille le
   fil de présentation par `unpark`, et ce fil lit les deux heures par `link_update` (§3.6, « Le
   réveil du fil de présentation par le lien » ; `gpu.md` amendement 4, ligne 1) ; sa latence k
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
est posé (pas par défaut) ou que sa poignée est déclarée bloquée (§3.9) ; si un outil de fabricant sert (§3.15), c'est lui qui appelle son sommeil (`gpu.md` F31, refusé sur
un worker de frame), et notre attente ne s'ajoute pas. `OutputStage::image_due` (`frame.md` §4) ne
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
glissante, comme `ConductorWaiter::precision` de `frame.md` §3.16 point 7 ; un retour avancé par
un réveil n'y compte pas, règle 2) :
`present.wait.spin_margin_us` vaut `auto`, qui la prend, **bornée** pour que l'attente active ne
coûte pas plus de `present.wait.spin_budget_permille` d'un cœur à la cadence courante ; hors budget,
la marge active est réduite, le retard qui reste entre dans la marge du départ (règle 2), et
`present.status` le dit. **Pourquoi `auto` reste défendable** face au résultat de `frame.md` (« aucune
marge active ne suffit » sous charge) : l'attente active n'est jamais la garantie du départ ; elle
ne sert que là où le retard mesuré de ce fil est assez étroit pour qu'une marge dans le budget en
couvre le p99, et sinon la règle 2 fait partir l'image au signal ; sur la machine de mesure, B5
dira laquelle des deux voies `auto` prend. Aucune valeur magique. Par plateforme : table des
chemins, ligne `[precise_wait]`.

**La borne des images en vol** (T-LAT-2, EX-1, Q-1). k = `present.images_in_flight`, 1 ou 2, et
au plus `gpu.images_in_flight_capacity` − 1 (`gpu.md` §9). L'image N + k ne démarre pas tant que
le compteur GPU de l'image N n'est pas atteint : la présentation lit `GpuDevice::completed` dans
`image_due`, et quand il manque, demande au fil de veille de `gpu.md` de réveiller le conducteur à
cette valeur (`arm_wake`) ; **jamais d'attente**. En `auto`, k vaut 1 quand le travail prévu du
processeur et celui de la carte graphique **ensemble** tiennent dans
`present.in_flight.auto_budget_permille` de la période (la règle de DXGI : une image quand les
deux font moins d'une image à eux deux, M5/S4), 2 sinon, avec une hystérésis de
`present.in_flight.hysteresis_ms` (une durée, pas un nombre d'images, pour que la bascule ne
dépende pas de la cadence). Chaque plateforme reçoit aussi k en propre : `preferredFrameLatency`
du lien d'affichage, latence maximale de l'objet d'attente de DXGI, attente de la présentation
N − k sous Vulkan (table des chemins, ligne `[in_flight]` ; offerts par `gpu.md` §3.20,
amendement 1 lignes 11 à 13).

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

| Images en vol | Du début de l'image (lecture de l'entrée) à l'affichage | Le moteur étudié, par défaut (spec §6.2) |
|---------------|----------------------------------------------------------|------------------------------------------|
| 1 | le travail prévu plus la marge : **moins d'une période** quand le travail tient (le départ est calculé pour cela) | une image de rendu, jusqu'à deux images de recouvrement, et la file de présentation (trois images) quand la carte graphique limite |
| 2 | au plus deux périodes | idem |

**Le limiteur** (`present.cap_hz`, vide par défaut). Il ne dort pas : il **choisit la cadence
visée**, que le signal de l'écran rythme ensuite.

- **Écran à cadence fixe** : la cadence visée est la cadence de l'écran divisée par l'entier m le
  plus petit qui la ramène sous le plafond (« pas de rendu entier du taux de l'écran », DEC-158) :
  aucune image ne bat contre la synchronisation (CL-2, LAT-F6) ; m se lit dans `present.status`.
- **Écran à fréquence variable** : la cadence visée est le plus petit du plafond et du haut de la
  plage **moins une marge** (T-LAT-11) : `present.vrr.cap_margin_us` vaut `auto`, qui prend le
  retard p99 mesuré des présentations sur leur heure visée, pour que l'image n'arrive jamais
  au-delà du haut de la plage, où la file du pilote ajouterait de la latence (étude, S18, résumés
  seulement). Le pilote ne vise jamais sous le bas de la plage ; si le travail l'y pousse, l'écran
  répète l'image comme il le fait de lui-même, et cela se compte.
- **`follow_sim`** (T-CPU-21) : sur un écran à fréquence variable, quand `may_follow_sim` est vrai,
  le mode `auto` de `frame.md` peut faire partir l'image dès que le pas est publié. Le défaut de ce
  cas se décide **par la mesure** (TM-P1, §13.2), sur B7 de `frame.md` (`bench/frame-pipeline`,
  « allure ») et `bench/pacing` : d'ici là, `auto` le prend quand l'horloge le permet, comme
  `frame.md` l'écrit.

**Quand une image manque** (ce que voit le joueur). Une image qui ne finit pas avant son échéance
s'affiche à la synchronisation suivante : sur un écran fixe, l'image précédente reste une période
de plus (une saccade d'une période, comptée `missed_target`, avec son retard) ; sur un écran à
fréquence variable, l'écran attend jusqu'au haut de son intervalle, puis répète. Le pilote **ne
rattrape jamais** par deux images pour une même échéance : il repart sur l'échéance suivante ; la
simulation n'en est pas touchée (elle n'attend jamais le rendu) ; D suit la mesure (`frame.md`
§3.9). Des manques répétés font passer `auto` à deux images en vol, par l'hystérésis.

**Ce que coûte une bascule d'`auto`, et son suivi.** Passer de une à deux images en vol (ou
l'inverse) règle k sur chaque plateforme (§3.12, « La borne des images en vol ») ; sous Apple,
c'est la latence du lien d'affichage, réglée par `DisplayLinkControl::set_latency` (1 ou 2 images,
`APPLE_LINK_LATENCY_FRAMES`) sur le fil principal, **sans prêt de la surface et sans image perdue**
(`gpu.md` amendement 3, ligne 1) ; la nouvelle latence prend effet à la mise à jour suivante du lien. Coût : une
demande au fil principal par bascule, au plus deux par seconde (`present.in_flight.hysteresis_ms`),
rien par image. **Suivi** : `bench/pacing` (C-6) relève les intervalles affichés autour de chaque
événement `present.in_flight_changed`, et une saccade qui suivrait une bascule se voit et se compte
à part (`present.in_flight_switch_slips`).

**Ce qui compte comme « quelque chose de neuf à montrer »**, et **une seule route pour la
demande d'image du système**. **Ce qui est neuf se décide au conducteur, à un seul endroit**
(`frame.md` amendement 22 point 2, à partir du critère de `conductor/cycle.rs`) : une demande
(`redraw`), une piste montrée éveillée, un instant affiché qui n'a pas rejoint le dernier pas
publié **qui a changé quelque chose** (`frame.md` amendement 22 point 10 (b) : une piste éveillée qui
ne change rien de publié ne fait plus dessiner), une entrée pour l'image, une activité de sortie tenue
(`OutputActivity`). `image_due` de `PresentStage` ne juge pas la nouveauté : **tant que son signal
tourne**, il rend une demande d'image à **chaque** rafraîchissement que l'écran et la borne des images
en vol permettent, et le conducteur ne la lance que s'il y a du neuf (amendement 10) ; au premier refus
faute de neuf, le conducteur met l'étage au repos et le signal s'arrête (« Le repos de l'étage »,
ci-dessous, amendement 11). Un jeu à 120 pas par seconde sur un écran à 240 Hz dessine donc à 240. La route est **celle de `frame.md`**, écrite par son amendement 13, point 91 (la
demande de ce design, tenue ; lot `frame-demande-image`), et aucune autre :

1. **Qui demande, et par quel appel.** `frame.md` tient la table des demandes (`ImageRequests` :
   un mot de résumé et une case par étage de sortie, réservées à `add_output_stage`) et donne une
   poignée `ImageRequestHandle` (`Send + Sync`, clonable, possession partagée d'infrastructure,
   prise hors de l'image par `FrameConductor::image_requests`, à l'installation) aux modules qui
   demandent. **Qui la tient** : le module `window` (pour ses demandes du fil principal), et chaque
   fil de présentation, qui en reçoit une copie à sa création (pour une surface recréée) ; le
   module `gpu` tient la sienne (`gpu.md` §3.8). **Quand elle manque** (un hôte sans boucle, un
   essai) : rien n'est demandé, et l'image vient au pas neuf suivant, comme `gpu.md` le dit pour
   la sienne :
   - **la fenêtre** (ce design) : `request(stage)` pour **son** étage (`stage` : l'`OutputId` que
     rend `add_output_stage`), depuis le fil principal (une
     exposition après une occultation, un changement de taille ou d'échelle, un changement d'écran)
     ou depuis le fil de présentation (une surface recréée) ;
   - **la carte graphique** (`gpu.md`, amendement 2, ligne 11, et amendement 3, ligne 5) :
     `ImageRequestHandle::request_all()`, appelée par `gpu-L3` depuis le point de service qui a
     rendu prête une ressource, **au plus une fois par point de service** ;
   - **la présentation elle-même** (amendement 10) : `request(stage)` à chaque changement de
     cadence (`frame.cadence_changed`), d'espace de couleur ou de réserve de luminosité HDR, et
     quand un réglage de portée `output` change ;
   - `frame.output.redraw` (`on_demand` par défaut pour tout hôte, éditeur et jeu, `frame.md`
     amendement 22) se relit dans `image_done` (les copies de ses réglages) ; il ne passe pas par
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
compris, redessine à la demande par défaut (`frame.output.redraw = on_demand`, `frame.md` §3.17 point 8
et amendement 22). Le fil de présentation, lui, ne se réveille alors que sur ses signaux : le lien
d'affichage et le chorégraphe sont **mis en pause** quand l'étage est au repos ou la fenêtre occultée
(A3 : `isPaused`, par `DisplayLinkControl::set_paused` sur le fil principal, sans prêt de la surface,
§3.6 ; D1 : on ne poste pas de rappel), pour qu'une scène immobile ne réveille personne. Ce qui se
réveille encore au repos, et pourquoi, est la table « Les réveils au repos » du §6 ; tout le reste dort.

**Le repos de l'étage : qui l'y met, qui l'en sort, par quel signal** (amendement 11 ; la part du
conducteur est `frame.md` amendement 22 point 10 (a)).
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
   garde, et son signal reste en `dated` (`frame.md` amendement 22 point 13) (amendement 12, point 23 ; `frame.md` amendement 22 point 10 (a) ; essai
   `first_image_after_rest_within_one_period`, qui pose un drapeau levé juste avant la pause et
   vérifie que la première image part sur le signal repris).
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
   délai est `[à vérifier : B6, « première image après repos »]` (`frame.md` amendement 22 point 4).

**L'image d'une heure donnée** (`frame.md` amendement 22 point 10 (c) ; une vidéo, un curseur qui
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
   `GpuSurface::present(output, image, compose, target)` (`gpu.md` §4), avec l'heure visée là où
   le chemin la porte, et **jamais tant qu'un lien sert la surface** : `target` est alors vide,
   toujours, quelle que soit l'origine de l'image, lien en pause compris. La règle est celle de
   `gpu.md` (§3.20 demande 2, « Jamais une présentation à une heure tant qu'un lien sert la
   surface » ; P158 ; amendement 4, ligne 2), d'après la fiche d'Apple lue le 2026-11-28 (A6 :
   une présentation qui vise une heure, employée avec le lien, provoque une assertion) ; la
   frontière la garde : `present` refuse avant l'appel natif, par
   `gpu.surface.target_time_with_link`, et **tient l'image**. **Ce que fait ce design si elle
   refuse** (un défaut de ce design, jamais un chemin) : le refus est compté
   (`target_time_refused`, dans `present.status`) et écrit au journal au niveau `error`, puis
   l'image tenue est présentée tout de suite par un second appel, sans heure, dans le même tour :
   aucune image perdue, une saccade au plus. Une image d'une autre surface ou d'une chaîne
   recréée est refusée par `gpu.stale_handle` (une génération qui ne correspond pas, `gpu.md`
   amendement 5, ligne 11) : la possession ne le permet pas ici, c'est donc un défaut, compté
   `Lost(RejectedByApi)` et écrit au journal au niveau `error`. Essai de ce côté :
   `present_passes_no_target_time_while_a_link_serves` ; celui de la frontière,
   `display_link_image_is_never_presented_at_a_time`, est à `metal-pont-L1` ; écrire les marqueurs ;
   lire les heures d'affichage et les comptes de la surface ;
4. sur une demande de recréation : recréer hors de l'image (`gpu.md` §3.20) ; sur « détruire » :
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
| `immediate` | sans synchronisation, avec déchirure | **seulement s'il est choisi**, ou exigé par la fréquence variable sous Windows (S6 : intervalle 0 et déchirure permise, l'écran à fréquence variable ne déchire pas dans sa plage) |

Le mode **effectif** et sa raison se lisent par `present.status` ; un changement de mode n'est
jamais silencieux (événement `present.mode_changed`, avec la raison ; CL-12, LAT-F13 : aucun état
du jeu ne force un mode). Sous Vulkan, un changement de mode se fait sans recréer la chaîne là
où la maintenance des chaînes est lue (K3), sinon par une recréation hors de l'image.

**L'acquisition et les trois chemins de `gpu.md`.** L'image de la chaîne se prend **au dernier
moment**, sur le fil de présentation, après la soumission du rendu de l'image dans l'image de
sortie du moteur. Chemin par défaut : `compose` dès qu'une passe finale existe, `copy` pour le
premier aperçu (sans shader, `gpu.md` §3.20) ; `direct` n'est pris que si on le force
(`gpu.surface.final_copy`), parce qu'il acquiert l'image **avant** le rendu, à l'opposé de « au
dernier moment ». Sous Metal, deux voies, choisies par `present.path.force[metal_drawable]` :
l'image **donnée par le lien d'affichage** (A3 : `CAMetalDisplayLink.Update.drawable`), voie
principale ; une image donnée et non présentée est **tenue** par la surface et reprise à la mise
à jour suivante (`gpu.md` §3.20, demande 2 acceptée ; ce que Metal en ferait autrement n'est pas
vérifié, P157, lot `metal-L1`) ; sinon le lien ne sert que de signal et l'image s'acquiert,
bornée (`gpu.md` §3.20). **Dans les deux voies, aucune heure visée** : le lien sert la surface
(la même règle que la ligne `[target_time]` du §3.5 et le pas 3 ci-dessus ; A6, `gpu.md` P158).

**Toutes les attentes, et leur borne** (EX-5, Q-7, LAT-F7). Chaque borne est un réglage dérivé
de la période de l'écran lue, jamais une durée en dur :

| Attente | Fil | Borne | Au-delà |
|---------|-----|-------|---------|
| le signal de l'écran | présentation | `present.signal_timeout_periods` périodes | l'image part sur le minuteur de repli ; compté (`signal_missed`) ; après `present.signal_fallback_after` manques de suite, la sortie passe au chemin de repli, visible (`present.mode_changed`), et y retourne quand le signal revient |
| l'acquisition (Metal ; Vulkan à délai nul ; DXGI déjà prête) | présentation | `present.acquire_timeout_periods` périodes ; **sous Metal, ce délai est ignoré** (Metal n'en laisse donner aucun) : la borne est celle de la couche, une seconde (`allowsNextDrawableTimeout`), mesurée et comptée par la frontière, dite par `gpu.surface.list` ; avec un lien qui donne l'image (voie principale), `acquire` rend l'image tenue sans attendre ; sur la voie « le lien ne sert que de signal », l'acquisition attend au plus la borne de la couche (`gpu.md` amendement 5, ligne 8) | l'image n'est pas présentée : comptée `skipped` (raison `acquire_timeout`) ; l'image de sortie suivante la remplace ; rien n'est tenu par la présentation (`gpu.md` §3.20) |
| la fin d'une présentation N − k (Vulkan) | présentation | `present.present_wait_timeout_periods` périodes | comptée (`present_wait_overrun`) ; l'heure d'affichage de N − k est dite estimée ; un manque répété marque la surface « peut-être occultée » (Wayland ne le dit pas, W5) |
| l'attente précise du départ | présentation | au plus jusqu'au départ, une période au plus ; sous Apple, chaque retour de son `park_timeout` relit le puits du lien (§3.6) | — |
| la destruction de la surface avant de rendre la main au système | principal | aucune coupure (§3.7) ; avertissement à `window.surface_release_warn_ms` | dit (`window.surface_release_slow`) |
| la création d'une surface sur une fenêtre dont l'ancienne surface n'est pas encore remise ou pas encore détruite (toutes les plateformes ; §3.7, « Jamais deux surfaces sur une fenêtre ») | présentation (le fil neuf) | réveillé par celui qui rend la case « aucune surface » ; filet : `park_timeout` jusqu'à `window.surface_release_warn_ms`, puis l'avertissement, et l'attente reprend sans coupure ; le jeton d'arrêt du fil neuf l'en sort ; aucune reprise consommée | dit (`window.surface_release_slow`) ; sous Apple, le fil neuf attend de même ; le fil principal n'attend rien |
| l'arrêt de `present` | lot de service (S3, `core.md`) | **aucune attente** : il lève les jetons d'arrêt et rend la main (§3.7) | — ; sous iOS, à l'arrêt du moteur, le rappel de sortie, sur le fil principal, attend les tours bornés des fils de présentation, avec le même avertissement |
| l'événement suivant de gilrs | manettes | `input.pad.idle_wait_ms` | rien : le fil relit son jeton d'arrêt et reprend |
| l'appel de présentation lui-même (`present` de `gpu.md`) | présentation | aucune borne à nous : un appel du système ; sous le FIFO de Mesa, il peut bloquer (non vérifié, §13.2) ; aucune page lue ne borne sa durée | **non borné, compté et dit** : sa durée est dans les marqueurs (appel de présentation, début et fin) ; au-delà d'une période, compté (`present.present_call_slow`) et dit par `present.wait_overrun` ; il n'arrête aucun fil de l'image |
| le travail de GameInput (Windows ; amendement 12) : `Dispatch`, puis le parcours des lectures neuves | entrées brutes | une tranche de `Dispatch` par passage, visée `input.gameinput.dispatch_quota_us`, sans garantie (GI12) ; s'il reste du travail, la boucle repasse sans attendre (`Rearm::Again`), après avoir lu ses messages avec un délai nul : aucune attente entre deux tranches, et les messages jamais plus d'une tranche en retard (§3.9) ; le parcours lit au plus les lectures arrivées (une demi-seconde par appareil, GI7) | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| la lecture de XInput (Windows, en repli) | entrées brutes | aucune borne à nous : un appel du système sans délai ; la documentation lue n'en dit pas la durée | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| le sommeil de l'outil du fabricant | présentation | celle de l'outil (`gpu.md` F31) ; il remplace notre attente, il ne s'y ajoute pas | dit par `vendor_latency.status` |
| le prêt de la surface au fil principal (Apple : création, taille, échelle, destruction) | présentation | **aucune attente** : le fil reprend sa boucle bornée ; l'avis de l'image soumise reste dans l'anneau, et l'image part au retour de la surface (§3.6) | compté (`present.loan_delayed`) ; une taille changée sur le chemin `copy` : `Lost(Recreating)` |

**Les images perdues, comptées par raison** (EX-15, LAT-F16, T-LAT-15), par sortie : images
**rendues** (lancées par le conducteur), **présentées**, **affichées** (heure rapportée), et pour
celles qui ne l'ont pas été : sautée faute de réserve (`gpu.md` §3.10), acquisition expirée,
fenêtre occultée, surface en recréation (et, sur le chemin `copy`, une image rendue à l'ancienne taille), avis non reçu (un
défaut, ci-dessus), refusée par l'API (`gpu.md` §3.20), remplacée sans être
montrée (MAILBOX, ou attente de présentation de Vulkan qui le dit, K2), affichée après son heure
(`missed_target`, avec le retard). Aucune image n'est rendue « dans le vide » comme dans le moteur
étudié (CL-15) : une image qui ne peut pas être présentée n'est pas rendue (sautée au début, faute
d'image à venir) ou l'est et se compte.

**L'occultation.** winit la signale sous macOS et iOS (W5) ; sous Windows, la réduction donne une
taille nulle (non vérifié, §3.7), l'horloge du compositeur rend « occultée » quand l'écran est éteint
(M4), et le statut d'une présentation de DXGI peut le dire (`gpu.md` §3.20, demande 3 acceptée, non vérifié) ;
sous Wayland, rien ne la dit :
les attentes de présentation dépassées la font soupçonner ; sous Android, la surface est retirée
(§3.7). Une sortie occultée n'a aucune image due ; elle reprend au premier signal de l'écran
après le retour.

**Les profils de sortie HDR** (T-LAT-12, R7, part de P2). Quatre profils : `sdr`,
`extended_linear` (scRGB sous Windows, EDR sous Apple : flottants de 16 bits, linéaires),
`hdr10_pq` (BT.2020, PQ, 10 bits), `hlg`. `present.hdr.profile = auto` prend le profil que
**l'écran de la fenêtre** porte et que le système a allumé (macOS : marge EDR courante au-dessus
de 1, A1 ; Windows : espace de couleur avancé de la sortie, par `gpu.md` ; Vulkan : espaces de la
chaîne), **et que la surface sait donner**, sinon `sdr`, dit. Sous Apple, la couche porte un espace
de couleur (`gpu.md` amendement 5, ligne 14) : sRGB, Display P3 et sRGB étendu sous macOS ; sRGB
linéaire étendu, PQ et HLG par la lecture de leur nom (P191), et les six sous iOS ; d'ici le lot qui
code la lecture de P191 (`metal-pont-L1`, seconde partie), les métadonnées HDR10 et HLG sont refusées (`gpu.path_blocked`, P112) : `auto` ne prend
alors ni `hdr10_pq` ni `hlg` sous Apple, et `present.path.list` dit pourquoi ; le profil `sdr` y
pose sRGB, que le système convertit pour l'écran, et non plus une couche sans gestion des couleurs. Le profil se relit à chaque changement d'écran ou de marge, et la
surface se reconfigure hors de l'image (`configure`, et `set_hdr_metadata` pour les
métadonnées HDR, `gpu.md` F21), sans redémarrer. Le **blanc de papier**
(`present.hdr.paper_white_nits`) vaut la valeur du système quand elle se lit, sinon 203 cd/m²,
le blanc de référence de BT.2408 (H1), et se règle par le joueur ; l'**écran de calibration** que
DEC-158 et T-LAT-12 demandent (une mire où le joueur choisit son blanc) est une interface, portée
par `interface-de-jeu.md` (P3b, demande au §13.6) : il écrit ce même réglage par
`setting.user.set`, et ce design n'a rien d'autre à offrir pour lui. **Le contrat de la passe
finale** (chemin `compose`), que `shaders-et-pipelines.md` compile et `image-finale.md` (P3c)
remplit : elle lit l'image de sortie en lumière linéaire, en flottants ; elle reçoit le profil, le
pic lu de l'écran et le blanc de papier ; elle applique la tonalité, le passage de gamut et la
fonction de transfert du profil, puis compose l'interface au blanc de papier ; toutes ses
variantes (une par profil) sont compilées au chargement (C-3). En P2, le premier aperçu passe par
`copy` en SDR ; le chemin `extended_linear` est vérifié à l'écran de la machine de mesure par
`examples/p2-fenetre` dès que la passe existe.

**La barrière de présentation d'une grappe** (T-PV-4, T-PV-5) : écrite comme capacité, bloquée et
visible sans le matériel ; son usage est à P9c.

### 3.14 La latence mesurée : marqueurs, erreur d'animation, sources de saccade

**Un enregistrement par image** (`ImageMarkers`, taille fixe), dans un anneau par sortie de
`present.markers.records` enregistrements (dérivé de `present.markers.history_ms` et de la cadence
la plus haute lue). Chaque champ a **un seul écrivain**, qui l'écrit par une écriture atomique ;
l'enregistrement est **complet** quand l'heure d'affichage (ou la raison de sa perte) est
écrite, et seuls les enregistrements complets se lisent (un numéro de séquence le garde).
**Un écrivain en retard n'écrit jamais dans la case d'une autre image** : les temps GPU, par
exemple, reviennent par l'anneau de lecture plusieurs images plus tard, quand la case a pu être
réemployée. Chaque champ a donc à côté de lui le numéro de l'image qui l'a écrit (32 bits bas),
écrit **après** la valeur ; l'écrivain lit le numéro de l'image de la case avant d'écrire et
n'écrit pas s'il a changé, et le lecteur ne prend un champ que si son numéro est celui de
l'enregistrement : une valeur arrivée trop tard se perd et se compte
(`present.marker_late_dropped`), jamais elle ne se mêle à une autre image. Essai
`late_marker_never_lands_in_a_reused_slot`.

**Les jalons du jeu** (spec §16, « poser un jalon de latence à soi »). Un jeu nomme ses jalons
(« visée prise », « tir envoyé ») ; chacun se pose par `present.milestone.add` (ou par l'appel
qu'elle enveloppe, `ImageMarkers::milestone`, depuis le code du jeu sur un worker de frame : une
écriture atomique, aucune allocation). Un jalon porte son nom (au plus `present.milestones.max`
noms, réservés à la première pose, au-delà : refus nommé `present.milestone_table_full`), l'heure
et le numéro de l'image ; il s'écrit dans un anneau à côté des marqueurs, de
`present.markers.records` × `present.milestones.per_image` entrées, et se lit avec eux par
`present.latency.read`. Au-delà de `present.milestones.per_image` jalons pour une image, le jalon
se compte (`present.milestone_dropped`) et ne s'écrit pas. L'énumération des marqueurs de
`frame.md` reste fermée : les jalons du jeu ne vont pas aux outils des fabricants, qui ne
connaissent que leurs propres points.

| Champ | Écrit par |
|-------|-----------|
| numéro de l'image, sortie, pas montré | le premier nœud du lot d'image |
| heure de la plus récente entrée consommée par la frontière du pas montré, sa source d'heure, le numéro de l'injection qu'elle porte s'il y en a une | la frontière (relevé publié) |
| heure de la plus récente entrée lue au début de l'image, puis à la soumission | les deux lectures du §3.11 |
| début et fin de la simulation du pas montré | `frame.md` (`PacingMarkers`) |
| début et fin de la préparation de l'image, soumission | le lot d'image |
| début et fin GPU | `gpu.md` §3.21, à leur retour par l'anneau de lecture |
| signal de l'écran reçu, départ calculé, départ réel, heure visée | le fil de présentation |
| acquisition (durée), appel de présentation (début, fin) | le fil de présentation |
| heure d'affichage rapportée, ou estimée (drapeau), ou la raison de la perte | le fil de présentation |

**La latence d'une image**, pour chaque genre de lecture : heure d'affichage moins heure de la
plus récente entrée qui l'a changée. **L'erreur d'animation** (C-6, étude S29b) : pour deux images
affichées qui se suivent, l'écart entre l'avance de l'instant simulé montré et l'avance de l'heure
d'affichage ; une image affichée au bon rythme mais avec un instant simulé faux se voit ainsi, ce
qu'un nombre d'images par seconde cache. Les deux se calculent sur l'enregistrement complet, sans
outil extérieur. `present.latency.read` rend les enregistrements, `present.latency.get` leurs
centiles par mode et par genre d'entrée, `present.latency.export` les écrit dans un fichier (CSV,
et sous Windows un fichier aux colonnes de PresentMon, outil MIT, S29 : les colonnes sont lues par
le lot `presentation-L3`).

**Ce qui se mesure sur la machine de mesure, et ce qui ne s'y mesure pas.**

| Grandeur | macOS (Metal) | Ailleurs |
|----------|---------------|----------|
| heure de l'entrée | réception (winit) ; GameController si la fiche la donne | conçu sans être mesuré |
| heure d'affichage | heure de présentation du drawable, lue sur les images gardées, arrivée une image plus tard au moins (`gpu.md` P149) ; le marqueur de l'image se complète alors ; au repos, le marqueur de la dernière image reste incomplet jusqu'à l'image suivante, et `present.latency.read` le dit en attente | statistiques de DXGI, `present_timing` : conçu sans être mesuré |
| temps GPU | début et fin du tampon de commandes (`gpu.md`) | conçu sans être mesuré |
| ce que rien ne mesure | la pile d'entrée du système avant l'heure de réception ; le balayage de l'écran après l'heure d'affichage rapportée ; la réponse des cristaux de l'écran | idem (DEC-157 : pas de capteur) |

**L'indicateur de mesure** (`present.latency.flash`, éteint par défaut) : à un clic marqué (réel
ou injecté), un petit carré de `present.latency.flash_size_px` pixels logiques, au coin
`present.latency.flash_corner`, d'un gris de `present.latency.flash_level_permille` du blanc,
s'écrit dans l'image de sortie par une copie d'un petit tampon (sans shader, `gpu.md` §3.10) ; il
sert au banc matériel le jour où il existe (B8, conçu, non lancé, DEC-157).

**Les neuf sources de saccade de la spec et leur compteur** (EX-9, spec §15.2) :

| Source | Ce qui la rend observable |
|--------|---------------------------|
| 1. phase du plafond contre la synchronisation | impossible sur écran fixe (pas entier, §3.12) ; `present.status` : m et les images dont l'intervalle affiché diffère de l'intervalle visé (`phase_slips`) |
| 2. images perdues quand la carte graphique dépasse | `missed_target` et son retard ; temps GPU par image |
| 3. blocage de la présentation ou de l'acquisition | durées dans les marqueurs ; `signal_missed`, `acquire_timeout`, `present_wait_overrun` |
| 4. file pleine, carte graphique qui limite | images en vol effectives, `FrameLoad` (`frame.md`) |
| 5. redimensionnement, changement d'écran | `recreations`, `display_changes`, images sautées pendant la recréation |
| 6. changement de résolution dynamique | P3 : son compteur ; ce design publie ce dont la boucle a besoin (§3.12) |
| 7. précision du sommeil | précision mesurée du fil de présentation (p99, p99,9) et celle du conducteur (`frame.md`) |
| 8. boîte aux lettres et pilote naïf | mode effectif et sa raison ; images remplacées sans être montrées |
| 9. mode changé en silence | impossible : `present.mode_changed` avec sa raison à chaque changement |

### 3.15 Une seule interface de « mode basse latence » (T-LAT-13, T-LAT-5, R3)

`LatencyAssist` (§4) a un chemin présent partout, **`engine`** : notre pilote de rythme (§3.12).
Les outils des fabricants s'y branchent par le module `vendor_latency`, **par le pilote
seulement** (DEC-156) :

| Chemin | Vulkan (Windows, Linux) | Direct3D 12 (Windows) | Ailleurs |
|--------|-------------------------|-----------------------|----------|
| `reflex` | `VK_NV_low_latency2` (étude, S13), par `gpu.md` F31 | bibliothèque livrée avec le pilote, chargée au lancement, après lecture de sa licence (DEC-156) | — |
| `anti_lag` | `VK_AMD_anti_lag` (S35), par F31 | bibliothèque du pilote, idem | — |
| `xell` | — | la bibliothèque est livrée **avec le jeu**, pas avec le pilote (S15) : hors de DEC-156, **pas en P2** (question 4 (a) du §13.4, DEC-251) : bloquée et dite ; la question se rouvre quand une machine Windows de mesure existe et que sa licence est lue | — |

Le contrat est celui que la spec dit bien fait (§13 : « a-t-on attendu ? ») : quand un outil fait
le sommeil de l'image, notre pilote ne dort pas en plus ; quand il ne le fait pas, le nôtre le fait.
**Le fil du sommeil** : `LatencyAssist::sleep_before_input` est appelé par le fil de présentation
de la sortie (`t3dd-present-<n>`), après le signal de l'écran et avant qu'il lève le drapeau de
départ, jamais par un worker de frame, que `gpu.md` refuse (`gpu.wait_in_frame`, F31, amendement 1
ligne 15) ; ce fil est un fil dédié qui a le droit d'attendre (§3.6).
**Les marqueurs sont posés toujours** (T-LAT-13), même chemin éteint : les mêmes points que
`PacingMarkers` de `frame.md`, plus l'échantillon d'entrée (demande à `frame.md`, §13.6) et la
présentation ; avec le module absent, ils ne vont qu'aux marqueurs du moteur (§3.14). Le chemin
pris, forcé ou bloqué se lit par `vendor_latency.status`.

### 3.16 Plusieurs fenêtres, l'éditeur, le processus du jeu

Chaque fenêtre est une sortie de `frame.md` (§3.16 point 5) avec sa surface, son fil de
présentation, son horloge et ses réglages de portée `output` : un rythme par fenêtre (T-EDI-6),
redessin à la demande dans l'éditeur, rien au repos. Une fenêtre détachée sur un autre écran prend
la cadence de cet écran. L'image du jeu lancé par « Jouer » vient d'un processus enfant par une
surface partagée (`gpu.md` §3.19, DEC-207) et se compose dans la fenêtre de l'éditeur comme
n'importe quelle image ; ses entrées passent par l'éditeur, qui les **injecte** dans le processus
enfant par le canal de l'éditeur (P8), donc par le même chemin qu'une entrée réelle de l'enfant ;
le coût de ce passage se mesure par `prep-editeur-latence-entree` (T-EDI-6), non mesuré ici.

### 3.17 Le module `xr` (T-XR-1, T-XR-2, T-XR-5 à T-XR-7)

**Éteint par défaut, bloqué et visible sans casque** (DEC-142, DEC-182). Deux chemins, un module
(amendement 2, accordé à l'amendement 7 de `gpu.md` et à ses retouches) : **OpenXR** (Windows,
Linux, Android) et **les services de composition d'Apple** (visionOS ; macOS 26 pour le rendu d'un
Mac vers un casque). Sur l'un et l'autre, les objets natifs de la carte vivent dans les
crates-frontière de `gpu.md` (DEC-251 ; par analogie sous Apple, `gpu.md` §3.20 point 7) : ce module
n'en reçoit que des types sûrs et de simples valeurs, et reste en Rust sûr. Le module non choisi, ni
OpenXR, ni les services de composition, ni la liaison de la carte ne sont compilés (§3.3).

**Ce qui est commun aux deux chemins.** Des surfaces faites des images du runtime
(`SurfaceTarget::Runtime`, `gpu.md` §4), en **vues au pluriel**. Le fil `t3dd-xr-frame`
(`spawn_dedicated`, `Peripheral { clock: true }`, §3.6) est **le fil de présentation de la sortie
du casque** : il crée la session et tout ce qu'elle rend, et rien n'en sort ; les marques `Send` de
l'attente et du flot ne sont pas vérifiées (`gpu.md` §13.3), et ce choix n'en demande aucune (PX7).
Sa boucle est pilotée par le runtime : attendre le signal d'image du runtime ; fournir à `frame.md`
une source d'horloge extérieure de genre `XrRuntime` (`frame.md` §3.16 point 3), avec l'heure
d'affichage prédite ; commencer l'image ; acquérir ; réveiller le conducteur ; recevoir « image
soumise » ; présenter ; finir l'image. La pose se relit au dernier instant avant la soumission
(même chemin `submit` que la caméra, §3.11). L'attente du runtime n'a pas de délai dans son API :
comme l'appel de présentation sous Wayland (§3.13), elle est **non bornée, comptée et dite**, sur ce
seul fil, sans arrêter un fil de l'image. La reprojection est celle du runtime ; la nôtre reste
**rotation seule** (T-XR-5). Le regard et les mains ne passent jamais par le journal ni par une
réplique sans accord explicite (T-XR-6 : un filtre de genre dans les enregistrements d'entrée, test
`gaze_and_hands_never_logged`). La latence publiée va de la pose prédite à la soumission, jamais
« du mouvement au photon » (T-XR-7).

**OpenXR.** **Décidé** (question 8 (a) du §13.4, DEC-251) et **écrit par `gpu.md`** (amendement 7,
§3.20 « la session d'un casque », F33) : la création de la session, sa liaison graphique et les
chaînes d'images du runtime vivent dans les crates-frontière de Vulkan et de Direct3D 12 de
`gpu.md`, avec leurs lignes d'audit ; `t3dd_openxr_bridge` ne garde que **le chargeur, l'instance
et l'attente d'image** (FX1, FX2, FX4) ; FX3 et FX5, PX2, PX3 et PX5 sont passées à `gpu.md` (§10).
Le déroulé, sur `t3dd-xr-frame` :

1. FX1 charge le chargeur ; FX2 crée l'instance d'OpenXR 1.1 avec l'extension de liaison de la
   carte : sous Vulkan, `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon
   `XR_KHR_vulkan_enable2` (la première laisse la frontière Vulkan créer seule son instance et son
   appareil, sans appel non sûr de plus) ; sous Direct3D 12, `XR_KHR_D3D12_enable`. L'instance se
   prête (`&openxr::Instance`), avec l'identifiant du système.
2. `t3dd_xr` lit les exigences du runtime par des appels sûrs de la crate et les passe à
   `t3dd_gpu` en simples valeurs (`DeviceOptions::runtime`, `RuntimeConstraints` : noms
   d'extensions, bornes de version, adaptateur imposé) ; sous Vulkan, l'adaptateur que le runtime
   impose se lit par `t3dd_gpu_vulkan::xr_adapter`. Si l'appareil ouvert ne les tient pas,
   l'allumage du module `xr` **rouvre une fois** le module `gpu` (le chemin de la réouverture,
   `gpu.md` §3.21 ; une coupure de l'image comme une réouverture, dite par son événement).
3. `create_xr_session` **de la réalisation de l'appareil ouvert** (`t3dd_gpu_vulkan` ou
   `t3dd_gpu_d3d12`, sous leur option `xr` ; `t3dd_gpu` ne nomme aucun type d'OpenXR) rend
   `XrSessionParts` : `session`, l'enveloppe `XrSession` (commencer et finir la session, demander
   la sortie, jeux d'actions, espaces, vues situées ; aucune création de chaîne d'images) ;
   `waiter`, l'attente d'image telle quelle (`openxr::FrameWaiter`) ; `frames`, le flot d'images
   derrière le jeton de soumission de la file principale (`XrFrameGate::begin`,
   `end(display_time, views, blend)`, qui construit les couches de projection dans la frontière :
   ce design ne donne que la pose, le champ et le rectangle de chaque vue) ; `surface`, la surface
   du runtime.
4. L'attente d'image passe à FX4, qui ne reçoit plus le flot de la crate : **le début et la fin
   d'une image sont appelés par `t3dd_xr` sur `XrFrameGate`**, parce qu'une crate-frontière
   n'emploie aucune crate du moteur (§10, « Règles de la frontière ») ; les vues se situent par
   l'enveloppe ; les modes de mélange se lisent sur l'instance (FX4).

**Le verrou, carte par carte** (`gpu.md` §3.20, point 6) : tant que la liste des lignes d'audit
que la frontière **de la carte ouverte** engage et qui ne sont pas lues pour son API n'est pas vide
(Vulkan : P113, P196, P197, P199, et P202, P203 pour la seule voie `XR_KHR_vulkan_enable2` ;
Direct3D 12 : P113, P196, P197, P200, P201), `xr_adapter` et `create_xr_session` refusent par
`gpu.path_blocked { capability: "xr_session", reason }` avant de toucher à leurs arguments, et
`xr.session.create` rend ce refus tel quel (§9) ; une carte ne s'ouvre jamais par la lecture d'une
autre. **L'ordre de destruction** (PX6, tenu par la possession) : la surface du runtime d'abord (ses
images sortent de la table à leur époque, puis ses chaînes sont détruites) ; puis l'enveloppe, le
flot et l'attente, dans n'importe quel ordre : la dernière copie de la session détruit la session
native, et la session de la crate tient son instance (`SessionInner`, lu par `gpu.md`) ; l'instance
tient son chargeur et ne le lâche qu'après l'instance native (X2). Aucun ordre n'est donc à tenir à
la main entre `t3dd_openxr_bridge` et `gpu.md`.

**La reprise après `gpu.queue_busy`** (retouches de l'amendement 7 de `gpu.md`, §3.20 point 4).
`XrFrameGate::begin` et `end`, et `acquire` et `present` d'une surface de runtime, prennent le jeton
de soumission de la file principale comme une soumission ; tenu, l'appel est refusé par
`gpu.queue_busy` sans rien faire. Le jeton n'est tenu que le temps de l'appel natif d'une
soumission, sans aucune attente dedans (`gpu.md`, invariant 6). `t3dd-xr-frame` **cède son tour**
(`std::thread::yield_now`, sans sommeil ni verrou) et refait l'appel, jusqu'à une **borne** :
l'échéance que le runtime a donnée pour l'image, moins une marge de
`xr.busy_retry_margin_permille` millièmes de la période d'affichage du runtime (sous OpenXR :
l'heure d'affichage prédite et la période prédite, rendues par l'attente ; sous visionOS : l'échéance
de rendu de l'image et l'écart entre ses deux dernières heures de présentation prédites, rendus par
la boucle de la couche, si `gpu.md` y fait refuser un appel par `gpu.queue_busy`). La borne passée,
l'image du casque est **perdue et comptée** (`LostReason::RuntimeQueueBusy`, §4) ; ce que le runtime
fait d'une image commencée et non finie est la règle de la boucle, non relue (PX4). Comptes, dans
`xr.status` : `busy_retries` (appels refaits), `busy_lost` (images perdues à la borne), la plus longue
suite de reprises d'une image. **Coût** : rien sur le chemin d'une soumission, rien pour un jeu sans
casque ; une reprise coûte un `yield_now` et l'échange atomique du jeton ; aucun cœur n'est pris
au-delà de la borne. Le défaut de la marge attend une mesure sur un casque (TM-P5, §13.2).

**Le casque d'Apple** (visionOS ; macOS 26 pour le rendu d'un Mac vers un casque ; T-XR-2,
DEC-184). visionOS n'a pas d'OpenXR : un espace immersif s'y dessine par les services de composition
d'Apple. Leurs textures et la boucle d'une image sont **dans la frontière Metal de `gpu.md`** (F34 :
`compositor_adapter`, `create_compositor_session`, `CompositorFrameGate`, la surface de la couche ;
lot `metal-pont-xr`, `gpu.md` §3.20 point 7), pas dans une crate-frontière de ce design. Ce que ce
design en écrit :

1. **La scène et la couche.** La couche n'est donnée à une application que par une scène SwiftUI,
   contenu d'un espace immersif (C1) ; UIKit a un rôle de scène pour un espace immersif, sans moyen
   écrit d'en tirer la couche (C2), et l'essai rapporté échoue (C3). **Comment une application
   écrite en Rust reçoit la couche n'est pas établi** : ce design n'invente pas la voie. Ce qu'il
   fixe, quelle qu'elle soit : la couche reçue passe tout droit à la frontière Metal, qui l'enveloppe
   et la tient (`CompositorRenderer`, P204 de `gpu.md`) ; aucune crate de ce design ne tient son
   pointeur ni ne le passe comme une simple valeur (la voie (a) que DEC-251 a écartée pour la
   carte) ; `t3dd_xr` demande la couche reçue à `t3dd_gpu_metal` par un appel sûr qui la rend
   enveloppée, ou rien (demande à `gpu.md`, §13.6). D'ici là, ce chemin est **bloqué par son nom** :
   sous visionOS, `xr.session.create` rend `xr.blocked { reason: "compositor_layer_not_received" }`.
   Écart au §13.1.
2. **Le fil de la boucle.** `CompositorFrameGate` n'est ni `Send` ni `Sync` (`gpu.md` P205) :
   `compositor_adapter` puis l'ouverture de l'appareil sous l'adaptateur imposé
   (`RuntimeConstraints`), puis `create_compositor_session`, se font sur `t3dd-xr-frame`, où vivent
   ensuite la boucle et la surface de la couche, un appel à la fois, comme pour OpenXR. La boucle,
   dans l'ordre que tient `CompositorFrameGate` : prendre l'image suivante ; prévoir ses heures ;
   attendre l'heure optimale de lecture de l'entrée (l'attente de ce fil, `park_timeout` jusqu'à
   l'heure lue ; la base de temps des heures de la couche contre l'horloge monotone du moteur n'est
   pas lue, lot `xr-L2`) ; lire la pose et les vues ; mettre l'image à jour ; commencer la
   soumission ; acquérir (les textures inscrites dans la table) ; réveiller le conducteur ; recevoir
   « image soumise » ; présenter (encodé par la frontière) ; finir la soumission. **L'état de la
   couche** (en pause, en marche, invalidée, C2) : en pause, le fil attend qu'elle reparte, et
   `xr.status` le dit ; invalidée, la session finit comme à `xr.session.destroy`.
3. **Les heures et les vues, de simples valeurs.** L'heure de présentation prédite fait la source
   d'horloge `XrRuntime` de `frame.md`, comme l'heure d'affichage prédite d'OpenXR ; l'échéance de
   rendu borne la reprise ; les vues (transformation, tangentes, rectangle de chaque vue) arrivent
   en nombres, et la caméra s'en sert par le chemin `submit` (§3.11). **La pose de l'appareil** :
   Apple la veut posée sur l'image comme un objet d'ARKit, prédit pour l'heure de présentation (C2) ;
   cet objet ne quitte pas la frontière Metal, qui le prend d'ARKit et le pose sur l'image, et ce
   design n'en reçoit que la pose en nombres (demande à `gpu.md`, §13.6). Les mains et le regard
   sous visionOS ne sont pas écrits par cet amendement (ARKit, avec l'accord de la personne ; non
   lus) : T-XR-6 s'y appliquera tel quel.
4. **Le lot** : `xr-L2` (§14), après `xr-L1` et `metal-pont-xr`.

**Le regard** (T-XR-4) arrive comme un genre d'enregistrement d'entrée, filtré du journal
(T-XR-6) ; la fovéation qu'il piloterait est à P3, et la fovéation pilotée par le regard n'est pas
écrite avant le conseil sur les brevets (T-NON-21). **Le mélange avec les caméras du casque**
(T-XR-9, NICE) : le mode de mélange de l'environnement que le runtime annonce (opaque, additif, par
transparence) se lit et se choisit par `xr.blend_mode` ; bloqué sans casque, comme le reste.

### 3.18 Réglages système d'accessibilité, zones sûres, curseur (T-UI-7, T-UI-9)

Le module `window` est **l'auteur des faits d'accessibilité de la plateforme que `reglages.md`
définit déjà** (§3.4, table par plateforme §3.19) : `platform.a11y.text_scale`,
`platform.a11y.high_contrast`, `platform.a11y.reduce_motion`, `platform.a11y.captions`, dont les
réglages `ui_access.*` de P3b tirent leurs valeurs de départ. Il n'en crée pas d'autre famille ;
il demande **un seul fait de plus** dans cette famille, `platform.a11y.screen_reader` (un lecteur
d'écran est actif), à `reglages.md` (§13.6). Chacun est **absent avec sa raison** là où il n'est
pas lu (table des chemins, ligne `[accessibility]`) ; il se relit **sur l'avis du système** là où
il en donne un (Windows : `WM_SETTINGCHANGE` de la fenêtre cachée de la frontière ; macOS : la
notification des options d'affichage de l'accessibilité, par la frontière d'Apple), sinon au
retour du focus, jamais sur un minuteur. La zone sûre d'une fenêtre (encoche, coins arrondis,
bords d'un téléviseur) se lit par `window.get`, par le chemin natif de la ligne `[safe_area]`
(lot `fenetre-L2`) ; d'ici là, absente avec sa raison. Le curseur est celui du système (aucun
curseur dessiné par le moteur, donc aucune image de retard sur le curseur) : visible, caché,
confiné, verrouillé, et sa forme, par `window.set`.

### 3.19 Sans fenêtre

Un hôte sans fenêtre (`window` absent ou éteint) garde le conducteur sur le fil principal ; le
module `input` sert l'injection et le rejeu, et les manettes **seulement si leur chemin est nommé**
(`input.gamepad.path` à `native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, rien n'est
chargé (ni GameInput, ni gilrs, ni fil des entrées brutes), ce qui est le cas d'un serveur dédié ;
un outil sans fenêtre qui veut les manettes nomme leur chemin, et sous Windows le fil
`t3dd-input-raw` est alors lancé pour elles seules (§3.6 ; amendement 12, point 17) ; le module `present` sert les surfaces hors
écran de `gpu.md` à `frame.output.rate_hz`, par le minuteur de son fil de présentation (aucun
signal d'écran). **Ce minuteur est le signal de cet étage** : il suit le même protocole du repos
que la fenêtre (§3.12 : `running`, `dated`, `paused`), le fil de présentation réveille le conducteur
à chaque image due, et `PresentStage::next_due` y vaut `None` comme ailleurs ; **cet étage n'est donc
pas un étage « à cadence propre qui suit `next_due` »** au sens de `frame.md` amendement 22 point 10
(a) (3), qui ne vaut que pour un étage sans fil de présentation, comme l'étage d'essai de P1 ; une
demande datée au repos y est servie par le minuteur en `dated`, à son heure (amendement 12, point 23).
Les marqueurs s'y écrivent de même (heure d'affichage : celle de la fin GPU,
dite estimée). C'est ainsi que `examples/p2-fenetre` se lance sans fenêtre (§12).

### 3.20 L'interface qu'une console remplit (DEC-148 point 4)

winit est **une** réalisation, pas le contrat. La boucle, les fenêtres, les écrans et les
producteurs d'entrées passent par quatre traits objets, appelés à des frontières froides (D14 :
aucun générique public entre crates), comme `gpu.md` §3.23 le fait pour la carte graphique :

| Trait | Appelé | Ce qu'il fait | Réalisé par |
|-------|--------|---------------|-------------|
| `WindowBackend` | une fois, au démarrage, sur le fil principal ; puis par la boucle qu'il fait tourner | faire tourner la boucle du système jusqu'à l'arrêt ; créer, régler, détruire une fenêtre native à la demande ; donner ses poignées (`raw-window-handle`) ; réveiller la boucle | winit (toutes les plateformes de bureau et mobiles) ; le kit d'une console, dans le dépôt du constructeur |
| `DisplaySource` | à chaque relecture (§3.8) | écrire la liste des écrans dans un tableau réservé ; dire s'il donne un avis de changement | winit, complété par la frontière de Windows et `NSScreen` ; le kit |
| `InputProducer` | une fois, à l'allumage d'`input`, puis sur son fil | écrire des enregistrements de 64 octets dans **son** anneau et avancer la case de ses appareils (§3.9), jusqu'à son jeton d'arrêt | winit (dans `WindowBackend`), gilrs, les entrées brutes avec GameInput (et XInput en repli) sous Windows, GameController ; le kit (GameInput sous Xbox, l'interface d'entrée du kit ailleurs) |
| `TimingSource` | sur le fil de présentation (§4) | le signal de l'écran, borné ; la pause | chaque chemin de la ligne `[clock]` ; le kit |

Tout le reste (la table des fenêtres et son cycle de vie, les anneaux, la frontière, la carte
d'entrées, le rythme, les marqueurs, les commandes, les réglages) est **commun** et n'est jamais
réécrit par une réalisation. Un dépôt de console fournit ses quatre réalisations, sous sa
licence, et se branche sans changer le moteur. Pour le prouver juste, `t3dd_platform::conformance`
et `t3dd_input::conformance` sont des jeux d'essais que toute réalisation joue (derrière une
option que seuls les essais activent, absente d'un jeu livré, DEC-101) : une boucle d'essai qui
crée, règle et détruit des fenêtres dans l'ordre des surfaces, des écrans qui changent, un
producteur qui remplit et déborde son anneau. winit et la source de rythme d'essai les jouent en
CI.

